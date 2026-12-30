package jp.nagi.chat;

import android.app.ActivityManager;
import android.app.Notification;
import android.app.PendingIntent;
import android.app.Service;
import android.content.Intent;
import android.content.pm.ServiceInfo;
import android.graphics.Bitmap;
import android.os.*;
import java.io.*;
import java.nio.charset.StandardCharsets;
import java.util.concurrent.atomic.AtomicBoolean;
import org.json.*;

// A separate, non-exported foreground service process keeps native model
// failures away from the UI and prevents the OS from pausing or killing active
// generation while the app is in the background or the screen is off.
public final class Inference extends Service {
    static final String ACTION_START = "jp.nagi.chat.action.START_INFERENCE";
    static final String ACTION_STOP = "jp.nagi.chat.action.STOP_INFERENCE";
    static final String EXTRA_ID = "id";
    static final String EXTRA_CHAT_ID = "chatId";
    static final String EXTRA_IS_IMAGE = "isImage";

    static native String wifi(String command);
    private String wifiPeers = "";
    private native int chat(String path, byte[][] turns, int budget, boolean thinking,
        String[] paths, float[] weights, String peers);
    private native int[] image(String[] bindings, byte[] prompt, byte[] negative, int width,
        int height, int steps, int seed, int clipSkip, float cfg, byte[] sampler, byte[] schedule,
        byte[] prediction, byte[] rngType, byte[] samplerRngType, float flowShift, float eta,
        float distilledGuidance, float cfgRescale, byte[] ztsnr, byte[] detectedPrediction,
        byte[] cache, byte[] weightType,
        String[] paths, float[] weights, String peers);

    // Decode only new UTF-8 delta bytes for live UI updates so long replies
    // never exceed Android's Binder transaction buffer or re-decode O(N^2) bytes.
    private static final class Reply extends ByteArrayOutputStream {
        private static final int MAX_DELTA_BYTES = 24 * 1024;
        private int sentOffset;
        private boolean started;

        synchronized String text() {
            return new String(buf, 0, count, StandardCharsets.UTF_8).trim();
        }

        synchronized String drainDelta() {
            if (!started) {
                while (sentOffset < count && isAsciiSpace(buf[sentOffset])) sentOffset++;
                if (sentOffset >= count) return "";
                started = true;
            }
            if (sentOffset >= count) return "";
            int end = Math.min(count, sentOffset + MAX_DELTA_BYTES);
            end = utf8SafeEnd(buf, sentOffset, end);
            if (end <= sentOffset) return "";
            String delta = new String(buf, sentOffset, end - sentOffset, StandardCharsets.UTF_8);
            sentOffset = end;
            return delta;
        }

        private static boolean isAsciiSpace(byte b) {
            return b == ' ' || b == '\n' || b == '\r' || b == '\t';
        }

        private static int utf8SafeEnd(byte[] data, int start, int limit) {
            if (limit <= start) return start;
            int back = 0;
            while (limit - 1 - back >= start && back < 4 && (data[limit - 1 - back] & 0xC0) == 0x80) {
                back++;
            }
            int leadIdx = limit - 1 - back;
            if (leadIdx < start) return start;
            int lead = data[leadIdx] & 0xFF;
            int expected;
            if ((lead & 0x80) == 0) expected = 1;
            else if ((lead & 0xE0) == 0xC0) expected = 2;
            else if ((lead & 0xF0) == 0xE0) expected = 3;
            else if ((lead & 0xF8) == 0xF0) expected = 4;
            else return leadIdx;
            int have = limit - leadIdx;
            return have < expected ? leadIdx : limit;
        }
    }
    private final Reply answer = new Reply();
    private final AtomicBoolean finished = new AtomicBoolean(false);
    private final Handler mainHandler = new Handler(Looper.getMainLooper());
    private PowerManager.WakeLock wakeLock;
    private android.net.wifi.WifiManager.WifiLock wifiLock;
    private long lastStream;
    private long lastNotify;
    private long lastMarker;
    private volatile Messenger receiver;
    private volatile String id;
    private volatile String chatId = "";
    private volatile boolean isImage;
    private volatile int lastKind = 1;
    private volatile String lastText = "モデルを読み込み中";
    private volatile String imageError = "";
    private boolean running;

    private final Messenger channel = new Messenger(new Handler(Looper.getMainLooper(), msg -> {
        if (msg.what == 9) {
            String targetId = msg.getData().getString("id");
            stopActiveJob(targetId, true);
            return true;
        }
        if (msg.what == 2) {
            receiver = msg.replyTo;
            if (running && !finished.get()) {
                replayCurrentState();
            }
            return true;
        }
        if (running) {
            receiver = msg.replyTo;
            replayCurrentState();
            return true;
        }
        receiver = msg.replyTo;
        String jobId = msg.getData().getString("id");
        String payload = msg.getData().getString("job");
        if (jobId != null && jobId.matches("[a-f0-9-]{36}") && payload != null) {
            String peers = msg.getData().getString("wifiPeers");
            wifiPeers = peers == null ? "" : peers;
            boolean img = false;
            String cid = jobId;
            try {
                JSONObject jobObj = new JSONObject(payload);
                img = jobObj.optBoolean("image", false);
                cid = jobObj.optString("chatId", jobId);
            } catch (JSONException ignored) {}
            beginForeground(img, "モデルを読み込み中");
            startWorker(jobId, cid, img, payload);
        }
        return true;
    }));

    private void replayCurrentState() {
        if (lastKind == 2) {
            String full = answer.text();
            if (!full.isEmpty()) {
                sendTextChunks(2, full);
                return;
            }
        }
        sendMessenger(lastKind, lastText, false, false);
    }

    private void sendTextChunks(int code, String full) {
        final int step = 12 * 1024;
        int offset = 0;
        boolean first = true;
        while (offset < full.length()) {
            int end = Math.min(full.length(), offset + step);
            if (end < full.length() && Character.isHighSurrogate(full.charAt(end - 1))) {
                end--;
            }
            if (!sendMessenger(code, full.substring(offset, end), !first, false)) return;
            offset = end;
            first = false;
        }
    }

    @Override
    public int onStartCommand(Intent intent, int flags, int startId) {
        String action = intent == null ? null : intent.getAction();
        if (ACTION_STOP.equals(action)) {
            String targetId = intent.getStringExtra(EXTRA_ID);
            stopActiveJob(targetId, false);
            return START_NOT_STICKY;
        }
        if (!ACTION_START.equals(action)) {
            if (!running) stopSelf(startId);
            return START_NOT_STICKY;
        }
        if (running) {
            // Re-post current notification without mutating active job state.
            beginForeground(isImage, lastKind == 1 ? lastText : "返答を生成中…");
            return START_NOT_STICKY;
        }
        beginForeground(intent.getBooleanExtra(EXTRA_IS_IMAGE, false), "モデルを読み込み中");
        String jobId = intent.getStringExtra(EXTRA_ID);
        String cid = intent.getStringExtra(EXTRA_CHAT_ID);
        boolean img = intent.getBooleanExtra(EXTRA_IS_IMAGE, false);
        if (jobId == null || !jobId.matches("[a-f0-9-]{36}")) {
            finishAndExit(5, "生成を開始できませんでした。");
            return START_NOT_STICKY;
        }
        File jf = BackgroundState.jobFile(getFilesDir(), jobId);
        String payload;
        try {
            payload = BackgroundState.readUtf8(jf);
            jf.delete();
        } catch (IOException e) {
            id = jobId;
            chatId = cid == null ? jobId : cid;
            isImage = img;
            finishAndExit(5, "生成を開始できませんでした。");
            return START_NOT_STICKY;
        }
        String peers = intent.getStringExtra("wifiPeers");
        wifiPeers = peers == null ? "" : peers;
        startWorker(jobId, cid == null ? jobId : cid, img, payload);
        return START_NOT_STICKY;
    }

    private void beginForeground(boolean img, String text) {
        isImage = img;
        Notification n = buildNotification(text, 0, 0, true);
        Notifications.startForegroundCompat(
            this, Notifications.ID_INFERENCE, n, ServiceInfo.FOREGROUND_SERVICE_TYPE_SPECIAL_USE);
    }

    private Notification buildNotification(String text, int progress, int max, boolean indeterminate) {
        PendingIntent stop = Notifications.stopServiceIntent(this, Inference.class, ACTION_STOP, 201);
        return Notifications.ongoing(this, text, progress, max, indeterminate, stop, "停止");
    }

    private void startWorker(String jobId, String cid, boolean img, String payload) {
        running = true;
        id = jobId;
        chatId = cid;
        isImage = img;
        lastKind = 1;
        lastText = "モデルを読み込み中";
        wakeLock = Notifications.acquireWakeLock(this, "Nagi:Inference");
        if (!wifiPeers.isEmpty()) {
            wifiLock = Notifications.acquireWifiLock(this, "Nagi:InferenceWifi");
        }
        // Tokenizer regexes and image graphs can require a deeper native stack.
        new Thread(null, () -> {
            writeActiveMarker(true);
            runJob(payload);
        }, "NagiInference", 16L * 1024 * 1024).start();
    }

    @Override
    public IBinder onBind(Intent intent) {
        return channel.getBinder();
    }

    @Override
    public boolean onUnbind(Intent i) {
        if (running && !finished.get()) {
            receiver = null;
            return true;
        }
        releaseAndStop();
        return false;
    }

    @Override
    public void onDestroy() {
        Notifications.releaseWifiLock(wifiLock);
        wifiLock = null;
        Notifications.releaseWakeLock(wakeLock);
        wakeLock = null;
        super.onDestroy();
    }

    private void writeActiveMarker(boolean force) {
        String jobId = id;
        if (jobId == null || finished.get()) return;
        long now = SystemClock.uptimeMillis();
        if (!force && now - lastMarker < 1000) return;
        lastMarker = now;
        try {
            // Persist only compact phase metadata (never the full growing reply).
            String phaseText = lastKind == 1 ? lastText : "返答を生成中…";
            JSONObject obj = new JSONObject()
                .put("pid", android.os.Process.myPid())
                .put("id", jobId)
                .put("chatId", chatId)
                .put("isImage", isImage)
                .put("code", 1)
                .put("text", phaseText);
            File target = BackgroundState.activeInferenceFile(getFilesDir());
            File tmp = new File(target.getParentFile(), target.getName() + ".tmp");
            try (FileOutputStream out = new FileOutputStream(tmp)) {
                out.write(obj.toString().getBytes(StandardCharsets.UTF_8));
            }
            if (!tmp.renameTo(target)) {
                if (target.exists() && target.delete()) tmp.renameTo(target);
                else tmp.delete();
            }
        } catch (Exception ignored) {
        }
    }

    private void writeResultFile(int code, String text) {
        String jobId = id;
        if (jobId == null || !jobId.matches("[a-f0-9-]{36}")) return;
        try {
            JSONObject a = new JSONObject().put("op", "finish").put("id", jobId);
            if (code == 5 || (code == 6 && text.isEmpty()))
                a.put("reason", code == 5 ? text : "生成を停止しました。");
            else
                a.put("reply", text)
                    .put("status", code == 4 ? "limit" : code == 6 ? "stopped" : "done");
            BackgroundState.writeAtomic(BackgroundState.resultFile(getFilesDir(), jobId), a.toString());
        } catch (Exception ignored) {
        }
    }

    private boolean sendMessenger(int code, String text, boolean append, boolean fromFile) {
        Messenger target = receiver;
        if (target == null) return false;
        try {
            Message msg = Message.obtain(null, code);
            Bundle data = msg.getData();
            data.putString("text", text);
            data.putString("id", id);
            if (append) data.putBoolean("append", true);
            if (fromFile) data.putBoolean("fromFile", true);
            target.send(msg);
            return true;
        } catch (RemoteException ignored) {
            receiver = null;
            return false;
        }
    }

    private void updateNotification(String text, boolean force) {
        long now = SystemClock.uptimeMillis();
        if (!force && now - lastNotify < 500) return;
        lastNotify = now;
        int prog = 0;
        int max = 0;
        boolean indet = true;
        // Parse "画像を生成中　3 / 16" or "入力を処理中　128 / 256" for progress bar.
        int slash = text.indexOf(" / ");
        if (slash > 0) {
            int start = slash;
            while (start > 0 && Character.isDigit(text.charAt(start - 1))) start--;
            int end = slash + 3;
            while (end < text.length() && Character.isDigit(text.charAt(end))) end++;
            try {
                int d = Integer.parseInt(text.substring(start, slash));
                int t = Integer.parseInt(text.substring(slash + 3, end));
                if (t > 0) {
                    prog = d;
                    max = t;
                    indet = false;
                }
            } catch (NumberFormatException ignored) {
            }
        }
        Notifications.update(this, Notifications.ID_INFERENCE, buildNotification(text, prog, max, indet));
    }

    private void notifyUi(int code, String text) {
        if (code == 1) {
            lastKind = 1;
            lastText = text;
            writeActiveMarker(false);
            updateNotification(text, false);
            sendMessenger(1, text, false, false);
            return;
        }
        if (code == 2) {
            lastKind = 2;
            updateNotification("返答を生成中…", false);
            sendMessenger(2, text, true, false);
            return;
        }
        finishAndExit(code, text);
    }

    private void stopActiveJob(String targetId, boolean fromClient) {
        String currentId = id;
        if (targetId != null && !targetId.isEmpty() && currentId != null && !targetId.equals(currentId)) {
            return;
        }
        if (!finished.compareAndSet(false, true)) return;
        BackgroundState.deleteActiveMarkerIfMatches(getFilesDir(), currentId);
        if (!fromClient) {
            String partial = answer.text();
            writeResultFile(6, partial);
            sendMessenger(6, "", false, true);
        }
        releaseAndStop();
        android.os.Process.killProcess(android.os.Process.myPid());
    }

    private void finishAndExit(int code, String text) {
        if (!finished.compareAndSet(false, true)) return;
        final String jobId = id;
        writeResultFile(code, text);
        BackgroundState.deleteActiveMarkerIfMatches(getFilesDir(), jobId);
        String inlineText = text.length() <= 4096 ? text : "";
        boolean delivered = sendMessenger(code, inlineText, false, true);
        if (!delivered && code != 6) {
            String summary = code == 5 ? text
                : isImage ? "画像の生成が完了しました。" : "返答の生成が完了しました。";
            Notifications.postDone(this, Notifications.ID_DONE_INFERENCE, summary);
        }
        Notifications.releaseWifiLock(wifiLock);
        wifiLock = null;
        Notifications.releaseWakeLock(wakeLock);
        wakeLock = null;
        Notifications.stopForegroundCompat(this);
        stopSelf();
        mainHandler.postDelayed(() -> {
            if (jobId == null || jobId.equals(id)) {
                android.os.Process.killProcess(android.os.Process.myPid());
            }
        }, 200);
    }

    private void releaseAndStop() {
        Notifications.releaseWifiLock(wifiLock);
        wifiLock = null;
        Notifications.releaseWakeLock(wakeLock);
        wakeLock = null;
        Notifications.stopForegroundCompat(this);
        stopSelf();
    }

    private void piece(byte[] b, int length) {
        synchronized (answer) {
            answer.write(b, 0, length);
        }
        long now = SystemClock.uptimeMillis();
        if (now - lastStream >= 80) {
            String delta;
            boolean sentAny = false;
            while (!(delta = answer.drainDelta()).isEmpty()) {
                notifyUi(2, delta);
                sentAny = true;
            }
            if (sentAny) lastStream = now;
        }
    }

    private static String wifiProgress(int done, int mib, int peers, int gpu) {
        if (mib < 0) return "";
        String status = mib > 0
            ? " · 分散 " + peers + "台 " + mib + " MiB"
            : (done == 0 ? " · 分散を準備中" : " · この端末");
        return gpu > 0 ? status + " · 自端末GPU " + gpu + " MiB" : status;
    }

    private void prefill(int done, int total, int mib, int peers, int gpu) {
        if (done == total)
            notifyUi(1, "返答を生成中" + wifiProgress(done, mib, peers, gpu));
        else
            notifyUi(1, (total > 128 ? "入力を処理中　" + done + " / " + total : "入力を処理中") + wifiProgress(done, mib, peers, gpu));
    }

    private void progress(int done, int total, int mib, int peers, int gpu) {
        if (total <= 0) return;
        // Sampling finishes before the VAE decodes and the PNG is saved.
        String stage = done >= total ? "画像を仕上げ中" : "画像を生成中";
        notifyUi(1, stage + "　" + done + " / " + total + wifiProgress(done, mib, peers, gpu));
    }

    private File model(String modelId) throws IOException {
        File file = new File(getFilesDir(), modelId + ".model");
        if (modelId.equals("qwen") && file.length() != 396705472L) {
            notifyUi(1, "内蔵モデルを展開中");
            if (getFilesDir().getUsableSpace() + new File(getFilesDir(), "qwen.tmp").length()
                < 410000000L)
                throw new IOException();
            File tmp = new File(getFilesDir(), "qwen.tmp");
            boolean ok = false;
            try {
                try (InputStream input = getAssets().open("qwen.gguf");
                     FileOutputStream out = new FileOutputStream(tmp)) {
                    byte[] b = new byte[262144];
                    int read;
                    long written = 0;
                    int next = 5;
                    while ((read = input.read(b)) != -1) {
                        out.write(b, 0, read);
                        written += read;
                        if (100 * written / 396705472L >= next) {
                            notifyUi(1, "内蔵モデルを展開中　" + next + "%");
                            next += 5;
                        }
                    }
                    out.getFD().sync();
                }
                if (tmp.length() != 396705472L || !tmp.renameTo(file))
                    throw new IOException();
                ok = true;
            } finally {
                if (!ok && tmp.exists()) tmp.delete();
            }
        }
        return file;
    }

    private void configurePerformance(JSONObject job) throws android.system.ErrnoException {
        int threads = Runtime.getRuntime().availableProcessors();
        int boost = 0;
        String available = "";
        try {
            ActivityManager.MemoryInfo info = new ActivityManager.MemoryInfo();
            getSystemService(ActivityManager.class).getMemoryInfo(info);
            // Keep Android's low-memory reserve free when sizing optional buffers.
            long safeMiB = info.lowMemory ? 0L : Math.max(0L, info.availMem - info.threshold) >> 20;
            available = Long.toString(safeMiB);
            if (job.optBoolean("highPerformance", false) && !info.lowMemory) {
                boolean hot = Build.VERSION.SDK_INT >= 29 &&
                    getSystemService(PowerManager.class).getCurrentThermalStatus() >=
                        PowerManager.THERMAL_STATUS_SEVERE;
                if (!hot) boost = threads;
            }
        } catch (RuntimeException ignored) {
            // Use normal limits if this device cannot report its status.
        }
        android.system.Os.setenv("NAGI_CPU_THREADS", Integer.toString(threads), true);
        android.system.Os.setenv("NAGI_PERFORMANCE_THREADS", Integer.toString(boost), true);
        android.system.Os.setenv("NAGI_AVAILABLE_MIB", available, true);
    }

    // The service process exits after one job, so both native engines can read
    // the same preference without keeping state in the activity.
    private void loadEngine(String library, JSONObject job) throws android.system.ErrnoException {
        String mode = job.optString("compute", "auto");
        android.system.Os.setenv("NAGI_COMPUTE", mode, true);
        if (!"cpu".equals(mode) && HardwareInfo.supportsVulkan(this)) {
            try {
                System.loadLibrary(library + "_vk");
                return;
            } catch (UnsatisfiedLinkError unavailable) {
                // CPU-only packages and devices without a working Vulkan loader.
            }
        }
        System.loadLibrary(library);
    }

    // Called from JNI after the engine enumerates supported devices or enters a fallback stage.
    private void device(String kind) {
        if ("cpu-compact".equals(kind)) {
            notifyUi(1, "省メモリモードで再試行中（CPU・量子化）");
            return;
        }
        if ("cpu-disk".equals(kind)) {
            notifyUi(1, "省メモリモードで再試行中（CPU・ディスク併用）");
            return;
        }
        if ("loading".equals(kind)) {
            notifyUi(1, "モデルを読み込み中");
            return;
        }
        if ("preparing".equals(kind)) {
            notifyUi(1, "プロンプト・条件を準備中");
            return;
        }
        if ("vae_encode".equals(kind)) {
            notifyUi(1, "画像をエンコード中");
            return;
        }
        if ("vae_decode".equals(kind)) {
            notifyUi(1, "画像をデコード中（仕上げ）");
            return;
        }
        String label = "wifi".equals(kind) ? "端末間の分散" : "integrated".equals(kind) ? "内蔵GPU" :
                       "discrete".equals(kind) ? "専用GPU" : "CPU";
        notifyUi(1, "モデルを読み込み中（" + label + "）");
    }

    private void imageError(String detail) {
        if (detail == null) return;
        String clean = detail.trim();
        if (!clean.isEmpty()) imageError = clean.length() > 200 ? clean.substring(0, 200) : clean;
    }

    private void runJob(String raw) {
        try {
            imageError = "";
            JSONObject job = new JSONObject(raw);
            File file = model(job.getString("model"));
            if (!file.isFile()) {
                notifyUi(5, "モデルが見つかりません。もう一度登録してください。");
                return;
            }
            JSONArray input = job.getJSONArray("turns");
            byte[][] messages = new byte[input.length()][];
            for (int i = 0; i < input.length(); i++)
                messages[i] = input.getString(i).getBytes(StandardCharsets.UTF_8);
            JSONArray refs = job.getJSONArray("loras");
            String[] paths = new String[refs.length()];
            float[] weights = new float[refs.length()];
            for (int i = 0; i < refs.length(); i++) {
                JSONObject ref = refs.getJSONObject(i);
                String key = ref.getString("id");
                File adapter = new File(getFilesDir(), key + ".lora");
                if (!key.matches("[a-f0-9-]{36}") || !adapter.isFile()) {
                    notifyUi(5, "LoRAが見つかりません。オフにするか、再登録してください。");
                    return;
                }
                paths[i] = adapter.getPath();
                weights[i] = (float) ref.getDouble("weight");
            }
            notifyUi(1, refs.length() > 0 ? "モデルとLoRAを読み込み中" : "モデルを読み込み中");
            configurePerformance(job);
            if (job.getBoolean("image")) {
                if (!"stable-diffusion.cpp".equals(job.optString("imageBackend"))) {
                    notifyUi(5, "この画像生成エンジンは利用できません。");
                    return;
                }
                loadEngine("nagi_sd", job);
                JSONObject options = job.getJSONObject("imageSettings");
                int width = options.getInt("width"), height = options.getInt("height");
                JSONArray parts = job.getJSONArray("imageInputs");
                String[] bindings = new String[parts.length() * 2];
                for (int i = 0; i < parts.length(); i++) {
                    JSONObject part = parts.getJSONObject(i);
                    String suffix = part.getString("suffix");
                    if (!suffix.matches("\\.model(\\.[a-z]+)?")) throw new IOException();
                    File component = new File(getFilesDir(), job.getString("model") + suffix);
                    if (!component.isFile()) {
                        notifyUi(5, part.getString("title") + "が見つかりません。モデルを再登録してください。");
                        return;
                    }
                    bindings[2 * i] = part.getString("option");
                    bindings[2 * i + 1] = component.getPath();
                }
                int[] colors = image(bindings, messages[0],
                    options.getString("negative").getBytes(StandardCharsets.UTF_8), width, height,
                    options.getInt("steps"), options.getInt("seed"), options.getInt("clipSkip"),
                    (float) options.getDouble("cfg"),
                    options.getString("sampler").getBytes(StandardCharsets.UTF_8),
                    options.getString("schedule").getBytes(StandardCharsets.UTF_8),
                    options.optString("prediction", "auto").getBytes(StandardCharsets.UTF_8),
                    options.optString("rngType", "auto").getBytes(StandardCharsets.UTF_8),
                    options.optString("samplerRngType", "auto").getBytes(StandardCharsets.UTF_8),
                    (float) options.optDouble("flowShift", 0.0),
                    (float) options.optDouble("eta", 0.0),
                    (float) options.optDouble("distilledGuidance", 0.0),
                    (float) options.optDouble("cfgRescale", 0.0),
                    options.optString("ztsnr", "auto").getBytes(StandardCharsets.UTF_8),
                    job.optString("detectedPrediction", "").getBytes(StandardCharsets.UTF_8),
                    options.optString("cache", "off").getBytes(StandardCharsets.UTF_8),
                    options.optString("weightType", "auto").getBytes(StandardCharsets.UTF_8),
                    paths, weights, wifiPeers);
                if (colors == null || colors.length != width * height) {
                    String base = paths.length > 0
                        ? "LoRAと画像モデルの組み合わせを確認してください。LoRAをオフにして再試行できます。"
                        : job.optString("imageFormat") + "で画像を生成できません。ファイルの組み合わせと空きメモリをご確認ください。";
                    notifyUi(5, imageError.isEmpty() ? base : base + "（詳細: " + imageError + "）");
                    return;
                }
                Bitmap bitmap = Bitmap.createBitmap(colors, width, height, Bitmap.Config.ARGB_8888);
                try (FileOutputStream out = openFileOutput(id + ".img", MODE_PRIVATE)) {
                    if (!bitmap.compress(Bitmap.CompressFormat.PNG, 100, out))
                        throw new IOException();
                } finally {
                    bitmap.recycle();
                }
                notifyUi(3, "");
            } else {
                loadEngine("nagi_llama", job);
                int code = chat(file.getPath(), messages, job.getInt("budget"),
                    job.optBoolean("thinking", false), paths, weights, wifiPeers);
                String reply = answer.text();
                if (code == 1)
                    notifyUi(5, "このGGUFを開けません。対応形式やファイルの破損をご確認ください。");
                else if (code == 2)
                    notifyUi(5, "入力が長すぎます。メッセージを短くしてください。");
                else if (code == 5)
                    notifyUi(5, "LoRAを適用できません。ベースモデルに対応したGGUF形式のLoRAを選んでください。");
                else if (code == 3 || reply.isEmpty())
                    notifyUi(5, "返答を生成できません。軽いモデルや短い質問をお試しください。");
                else
                    notifyUi(code == 4 ? 4 : 3, reply);
            }
        } catch (IOException e) {
            notifyUi(5, "ファイルを保存できません。空き容量をご確認ください。");
        } catch (UnsatisfiedLinkError e) {
            notifyUi(5, "この端末では推論ライブラリを利用できません。");
        } catch (Throwable e) {
            notifyUi(5, "生成に失敗しました。小さいモデルでお試しください。");
        }
    }
}
