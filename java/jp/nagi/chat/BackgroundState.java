package jp.nagi.chat;

import android.app.ActivityManager;
import android.content.ComponentName;
import android.content.Context;
import android.content.Intent;
import android.content.ServiceConnection;
import android.os.Handler;
import android.os.IBinder;
import android.os.Looper;
import android.os.Message;
import android.os.Messenger;
import java.io.ByteArrayOutputStream;
import java.io.File;
import java.io.FileInputStream;
import java.io.FileOutputStream;
import java.io.IOException;
import java.lang.ref.WeakReference;
import java.nio.charset.StandardCharsets;
import java.util.concurrent.ExecutorService;
import java.util.concurrent.Executors;
import java.util.concurrent.atomic.AtomicBoolean;
import java.util.concurrent.atomic.AtomicReference;
import org.json.JSONException;
import org.json.JSONObject;

// Process-scoped state so ongoing inference and transfers survive Activity
// backgrounding, rotation, or recreation, while keeping nagi.json single-writer.
final class BackgroundState {
    static final ExecutorService disk = Executors.newSingleThreadExecutor();
    private static final ExecutorService transferExecutor = Executors.newSingleThreadExecutor();
    private static final Object CORE_LOCK = new Object();
    private static final Object SESSION_LOCK = new Object();
    private static final Object TRANSFER_LOCK = new Object();
    private static final Handler main = new Handler(Looper.getMainLooper());
    private static final AtomicBoolean recovered = new AtomicBoolean(false);
    private static final String ACTIVE_INFERENCE_FILE = "active-inference.json";

    interface TransferRunner {
        String run(Transfer task) throws Exception;
        String formatError(Transfer task, Exception e);
        String doneMessage(String resultJson);
    }

    interface TransferNotif {
        void update(long done, long total, boolean verifying, boolean download, String text);
    }

    private static WeakReference<Main> attached = new WeakReference<>(null);
    private static volatile boolean uiVisible;
    private static volatile Session session;
    private static volatile boolean starting;
    private static volatile boolean transferActive;
    private static volatile Transfer transfer;
    private static final AtomicReference<PendingTransfer> pendingTransfer = new AtomicReference<>();
    private static volatile boolean transferDownload;
    private static volatile String transferTitle = "";
    private static volatile long transferDone;
    private static volatile long transferTotal;
    private static volatile boolean transferVerifying;
    private static long lastTransferSeq;
    private static String lastTransferOutcome = "";
    private static String lastTransferMessage = "";

    private static final class PendingTransfer {
        final Context app;
        final Transfer task;
        final TransferRunner runner;
        final long requestSeq;
        final WeakReference<Main> origin;
        final boolean download;
        final String title;

        PendingTransfer(Context app, Transfer task, TransferRunner runner,
                long requestSeq, Main origin, boolean download, String title) {
            this.app = app;
            this.task = task;
            this.runner = runner;
            this.requestSeq = requestSeq;
            this.origin = new WeakReference<>(origin);
            this.download = download;
            this.title = title;
        }
    }

    private BackgroundState() {}

    static void attach(Main activity) {
        attached = new WeakReference<>(activity);
    }

    static void detach(Main activity) {
        Main cur = attached.get();
        if (cur == activity) attached = new WeakReference<>(null);
    }

    static void setVisible(Main activity, boolean visible) {
        if (visible) {
            attached = new WeakReference<>(activity);
            uiVisible = true;
        } else if (attached.get() == activity) {
            uiVisible = false;
        }
    }

    static boolean isUiVisible() { return uiVisible; }
    static boolean isBusy() {
        synchronized (SESSION_LOCK) {
            return session != null || starting;
        }
    }
    static boolean isTransferActive() { return transferActive; }
    static boolean isTransferDownload() { return transferDownload; }
    static String transferLabel() {
        return transferDownload
            ? (transferTitle.isEmpty() ? "ダウンロード中…" : transferTitle + "をダウンロード中…")
            : "ファイルをコピー中…";
    }
    static void setStarting(boolean v) {
        synchronized (SESSION_LOCK) {
            starting = v;
        }
    }

    static Main currentUi() { return attached.get(); }

    static void writeAtomic(File target, String content) throws IOException {
        File tmp = new File(target.getParentFile(), target.getName() + ".tmp");
        try (FileOutputStream out = new FileOutputStream(tmp)) {
            out.write(content.getBytes(StandardCharsets.UTF_8));
            out.getFD().sync();
        }
        if (!tmp.renameTo(target)) {
            if (target.exists() && target.delete() && tmp.renameTo(target)) return;
            tmp.delete();
            throw new IOException("Atomic write failed: " + target.getName());
        }
    }

    static String readUtf8(File file) throws IOException {
        try (FileInputStream in = new FileInputStream(file);
             ByteArrayOutputStream out = new ByteArrayOutputStream()) {
            byte[] buf = new byte[8192];
            int n;
            while ((n = in.read(buf)) != -1) out.write(buf, 0, n);
            return new String(out.toByteArray(), StandardCharsets.UTF_8);
        }
    }

    static File activeInferenceFile(File filesDir) {
        return new File(filesDir, ACTIVE_INFERENCE_FILE);
    }

    static void deleteActiveMarkerIfMatches(File filesDir, String expectedId) {
        if (expectedId == null || expectedId.isEmpty()) return;
        File active = activeInferenceFile(filesDir);
        if (!active.isFile()) return;
        try {
            JSONObject info = new JSONObject(readUtf8(active));
            if (expectedId.equals(info.optString("id"))) {
                active.delete();
            }
        } catch (JSONException e) {
            active.delete();
        } catch (IOException ignored) {
        }
    }

    static File jobFile(File filesDir, String id) {
        return new File(filesDir, id + ".job.json");
    }

    static File resultFile(File filesDir, String id) {
        return new File(filesDir, id + ".result.json");
    }

    static String callCore(Context app, JSONObject obj) {
        File filesDir = app.getFilesDir();
        try {
            obj.put("fourB", BuildInfo.FOUR_B);
            String op = obj.optString("op");
            if (BuildInfo.FOUR_B && ("storage".equals(op) || "menu".equals(op))) {
                ActivityManager.MemoryInfo info = new ActivityManager.MemoryInfo();
                ActivityManager am = app.getSystemService(ActivityManager.class);
                if (am != null) am.getMemoryInfo(info);
                File part = QwenDownload.partial(filesDir);
                obj.put("setup", new JSONObject().put("total", QwenDownload.BYTES)
                    .put("bytes", part.length()).put("free", filesDir.getUsableSpace())
                    .put("reserve", Transfer.RESERVE).put("ram", info.totalMem));
            }
            obj.put("lite", app.getPackageName().endsWith(".lite"));
            if ("storage".equals(op)) {
                obj.put("free", filesDir.getUsableSpace());
            }
        } catch (JSONException impossible) {
            throw new IllegalArgumentException(impossible);
        }
        synchronized (CORE_LOCK) {
            return Main.core(filesDir.getPath(), obj.toString());
        }
    }

    // Delete a pending .result.json only when commit succeeded or the target entry no longer exists.
    // Retain it on transient storage/IO failures so it can be retried on next resume/launch.
    private static boolean shouldDeleteResultAfterCommit(String replyJson) {
        if (replyJson == null || replyJson.isEmpty()) return false;
        try {
            JSONObject out = new JSONObject(replyJson);
            if (!out.has("failure")) return true;
            String failure = out.optString("failure");
            return "履歴が変更されました。".equals(failure);
        } catch (JSONException e) {
            return false;
        }
    }

    static void runStartupRecovery(Context app, ImageImport imageImport) {
        disk.execute(() -> {
            File dir = app.getFilesDir();
            if (recovered.compareAndSet(false, true)) {
                imageImport.recover();
                File legacy = new File(dir, "qwen35.part");
                File part = QwenDownload.partial(dir);
                if (BuildInfo.FOUR_B && legacy.isFile() && !part.exists()) legacy.renameTo(part);
                if (!transferActive) {
                    File[] leftovers = dir.listFiles((d, name) -> name.matches("[a-f0-9-]{36}\\.importing"));
                    if (leftovers != null) for (File item : leftovers) item.delete();
                }
            }
            commitPendingResults(app);
        });
    }

    // Commits any result files left behind by :inference after main process death.
    static void commitPendingResults(Context app) {
        File dir = app.getFilesDir();
        File[] results = dir.listFiles((d, name) -> name.matches("[a-f0-9-]{36}\\.result\\.json"));
        if (results == null) return;
        for (File file : results) {
            try {
                String raw = readUtf8(file);
                JSONObject obj = new JSONObject(raw);
                if (!obj.has("op")) obj.put("op", "finish");
                String id = obj.optString("id");
                Session cur = session;
                if (cur != null && cur.id.equals(id)) continue;
                String res = callCore(app, obj);
                if (shouldDeleteResultAfterCommit(res)) {
                    file.delete();
                }
            } catch (JSONException corrupt) {
                file.delete();
            } catch (IOException transientIo) {
                // Keep .result.json so the next recovery pass can retry.
            } catch (RuntimeException ignored) {
                // Keep .result.json on unexpected transient failure.
            }
        }
    }

    static JSONObject activeJobJson() {
        Session s = session;
        if (s == null) return null;
        return s.snapshotJson();
    }

    static JSONObject activeTransferJson() {
        if (!transferActive) return null;
        try {
            return new JSONObject()
                .put("download", transferDownload)
                .put("title", transferTitle)
                .put("done", transferDone)
                .put("total", transferTotal)
                .put("verifying", transferVerifying);
        } catch (JSONException e) {
            return null;
        }
    }

    static void attachBackgroundFields(JSONObject out) {
        try {
            JSONObject job = activeJobJson();
            if (job != null) out.put("activeJob", job);
            JSONObject tr = activeTransferJson();
            if (tr != null) {
                out.put("activeTransfer", tr);
            } else {
                JSONObject last = lastTransferJson();
                if (last != null) out.put("lastTransfer", last);
            }
        } catch (JSONException ignored) {}
    }

    private static JSONObject lastTransferJson() {
        long seq;
        String outcome;
        String message;
        synchronized (TRANSFER_LOCK) {
            if (lastTransferSeq == 0 || transferActive) return null;
            seq = lastTransferSeq;
            outcome = lastTransferOutcome;
            message = lastTransferMessage;
        }
        try {
            JSONObject obj = new JSONObject()
                .put("seq", seq)
                .put("outcome", outcome);
            if (message != null && !message.isEmpty()) obj.put("message", message);
            return obj;
        } catch (JSONException e) {
            return null;
        }
    }

    static void startInference(Context app, String id, String chatId, boolean isImage, JSONObject job) {
        Session s = new Session(app.getApplicationContext(), id, chatId, isImage, job, false);
        synchronized (SESSION_LOCK) {
            if (session != null) return;
            session = s;
        }
        s.start();
    }

    static void tryReconnectInference(Context app) {
        synchronized (SESSION_LOCK) {
            if (session != null || starting) return;
        }
        Context ctx = app.getApplicationContext();
        File active = activeInferenceFile(ctx.getFilesDir());
        if (!active.isFile()) return;
        try {
            JSONObject info = new JSONObject(readUtf8(active));
            int pid = info.optInt("pid", -1);
            String id = info.optString("id");
            String chatId = info.optString("chatId", id);
            boolean isImage = info.optBoolean("isImage", false);
            if (!id.matches("[a-f0-9-]{36}") || !TransferService.isInferenceProcessAlive(ctx, pid)) {
                active.delete();
                return;
            }
            Session s = new Session(ctx, id, chatId, isImage, null, true);
            s.setPhase(info.optInt("code", 1), info.optString("text", "処理中"));
            synchronized (SESSION_LOCK) {
                if (session != null || starting) return;
                session = s;
            }
            s.bindExisting();
        } catch (Exception e) {
            active.delete();
        }
    }

    static void cancelInference() {
        Session s;
        synchronized (SESSION_LOCK) {
            s = session;
        }
        if (s != null) s.cancel();
    }

    static void cancelTransfer() {
        Transfer t;
        synchronized (TRANSFER_LOCK) {
            t = transfer;
        }
        if (t != null) t.cancel();
    }

    static void startTransfer(Main origin, boolean download, String title, long requestSeq,
            TransferRunner runner) {
        Context app = origin.getApplicationContext();
        final String label = title == null ? "" : title;
        Transfer task = new Transfer((done, total, verifying) -> {
            transferDone = done;
            transferTotal = total;
            transferVerifying = verifying;
            Main ui = currentUi();
            if (ui != null) ui.sendTransferProgress(done, total, verifying);
            TransferNotif notif = activeNotif;
            if (notif != null) {
                String stage = formatTransferNotif(download, label, done, total, verifying);
                notif.update(done, total, verifying, download, stage);
            }
        });
        synchronized (TRANSFER_LOCK) {
            if (transferActive) {
                String msg = "{\"failure\":" + Main.quote("ファイルの保存が終わるまでお待ちください。") + "}";
                origin.deliverTransferResult(requestSeq, msg, false);
                return;
            }
            transferActive = true;
            transferDownload = download;
            transferTitle = label;
            transferDone = 0;
            transferTotal = 0;
            transferVerifying = false;
            transfer = task;
            pendingTransfer.set(new PendingTransfer(app, task, runner, requestSeq, origin, download, label));
        }
        Notifications.cancel(app, Notifications.ID_DONE_TRANSFER);
        try {
            app.startForegroundService(new Intent(app, TransferService.class).setAction(TransferService.ACTION_START));
        } catch (RuntimeException e) {
            synchronized (TRANSFER_LOCK) {
                pendingTransfer.set(null);
                transfer = null;
                transferActive = false;
                transferTitle = "";
                lastTransferSeq++;
                lastTransferOutcome = "failure";
                lastTransferMessage = "処理を開始できませんでした。";
            }
            String msg = "{\"failure\":" + Main.quote("処理を開始できませんでした。") + "}";
            origin.deliverTransferResult(requestSeq, msg, false);
        }
    }

    private static volatile TransferNotif activeNotif;

    static boolean runPendingTransfer(TransferService service, TransferNotif notif, Runnable onDone) {
        PendingTransfer pt = pendingTransfer.getAndSet(null);
        if (pt == null) return false;
        activeNotif = notif;
        transferExecutor.execute(() -> {
            String result;
            try {
                result = pt.runner.run(pt.task);
            } catch (Exception e) {
                String message = pt.runner.formatError(pt.task, e);
                result = "{\"failure\":" + Main.quote(message) + "}";
            }
            final String data = result;
            final boolean cancelled = pt.task.stopped();
            String failureMsg = null;
            try {
                JSONObject parsed = new JSONObject(data);
                if (parsed.has("failure")) failureMsg = parsed.optString("failure");
            } catch (JSONException ignored) {}
            final String finalFailure = failureMsg;
            String doneMsg = pt.runner.doneMessage(data);
            main.post(() -> {
                synchronized (TRANSFER_LOCK) {
                    activeNotif = null;
                    transfer = null;
                    transferActive = false;
                    transferTitle = "";
                    lastTransferSeq++;
                    if (cancelled) {
                        lastTransferOutcome = "cancelled";
                        lastTransferMessage = finalFailure != null ? finalFailure : "";
                    } else if (finalFailure != null) {
                        lastTransferOutcome = "failure";
                        lastTransferMessage = finalFailure;
                    } else {
                        lastTransferOutcome = "ok";
                        lastTransferMessage = doneMsg != null ? doneMsg : "";
                    }
                }
                onDone.run();
                Main ui = currentUi();
                Main origin = pt.origin.get();
                if (ui != null) {
                    boolean sameOrigin = origin != null && origin == ui;
                    ui.deliverTransferResult(pt.requestSeq, data, !sameOrigin);
                }
                if (!uiVisible && !cancelled && doneMsg != null && !doneMsg.isEmpty()) {
                    Notifications.postDone(pt.app, Notifications.ID_DONE_TRANSFER, doneMsg);
                }
            });
        });
        return true;
    }

    private static String formatTransferNotif(boolean download, String title, long done, long total, boolean verifying) {
        String action = download ? "ダウンロード中" : "コピー中";
        if (verifying) {
            if (total > 0 && done >= total) return "登録中…";
            return "ファイルを検証中";
        }
        String prefix = title.isEmpty() ? action : title + " · " + action;
        if (total > 0) {
            int pct = (int) Math.floor(100.0 * done / total);
            return prefix + "　" + pct + "%";
        }
        return prefix;
    }

    private static final class Session implements ServiceConnection {
        final Context app;
        final String id;
        final String chatId;
        final boolean isImage;
        final JSONObject job;
        final boolean attachOnly;
        Messenger worker;
        boolean bound;
        boolean finished;
        private int lastKind = 1;
        private String lastText = "モデルを読み込み中";
        private final StringBuilder partialBuf = new StringBuilder();

        Session(Context app, String id, String chatId, boolean isImage, JSONObject job, boolean attachOnly) {
            this.app = app;
            this.id = id;
            this.chatId = chatId;
            this.isImage = isImage;
            this.job = job;
            this.attachOnly = attachOnly;
        }

        synchronized void setPhase(int kind, String text) {
            lastKind = kind;
            lastText = text == null ? "" : text;
        }

        synchronized String currentPartial() {
            return partialBuf.toString();
        }

        synchronized JSONObject snapshotJson() {
            try {
                return new JSONObject()
                    .put("id", id)
                    .put("chatId", chatId)
                    .put("code", lastKind)
                    .put("text", lastKind == 2 ? partialBuf.toString() : lastText);
            } catch (JSONException e) {
                return null;
            }
        }

        synchronized void applyStream(int kind, String text, boolean append) {
            lastKind = kind;
            if (kind == 2) {
                if (append) {
                    partialBuf.append(text);
                } else {
                    partialBuf.setLength(0);
                    partialBuf.append(text);
                }
                lastText = partialBuf.toString();
            } else {
                lastText = text;
            }
        }

        void start() {
            Notifications.cancel(app, Notifications.ID_DONE_INFERENCE);
            File jf = jobFile(app.getFilesDir(), id);
            try {
                writeAtomic(jf, job.toString());
            } catch (IOException e) {
                finishJob(5, "生成を開始できませんでした。");
                return;
            }
            Intent svc = new Intent(app, Inference.class)
                .setAction(Inference.ACTION_START)
                // Keep session keys out of the on-disk job and history.
                .putExtra("wifiPeers", Wifi.currentPeers())
                .putExtra(Inference.EXTRA_ID, id)
                .putExtra(Inference.EXTRA_CHAT_ID, chatId)
                .putExtra(Inference.EXTRA_IS_IMAGE, isImage);
            try {
                app.startForegroundService(svc);
                bound = app.bindService(new Intent(app, Inference.class), this, Context.BIND_AUTO_CREATE);
            } catch (Exception ignored) {
                bound = false;
            }
            if (!bound) {
                jf.delete();
                finishJob(5, "推論を開始できませんでした。");
            }
        }

        void bindExisting() {
            try {
                bound = app.bindService(new Intent(app, Inference.class), this, 0);
            } catch (Exception ignored) {
                bound = false;
            }
            if (!bound) {
                deleteActiveMarkerIfMatches(app.getFilesDir(), id);
                synchronized (SESSION_LOCK) {
                    if (session == this) session = null;
                }
                disk.execute(() -> commitPendingResults(app));
            }
        }

        @Override
        public void onServiceConnected(ComponentName component, IBinder binder) {
            synchronized (SESSION_LOCK) {
                if (session != this || finished) return;
            }
            worker = new Messenger(binder);
            Message m = Message.obtain(null, 2);
            m.getData().putString("id", id);
            m.replyTo = new Messenger(new Handler(Looper.getMainLooper(), reply -> {
                synchronized (SESSION_LOCK) {
                    if (session != this || finished) return true;
                }
                String replyId = reply.getData().getString("id");
                if (replyId != null && !replyId.isEmpty() && !id.equals(replyId)) return true;
                String text = reply.getData().getString("text", "");
                boolean append = reply.getData().getBoolean("append", false);
                boolean fromFile = reply.getData().getBoolean("fromFile", false);
                if (reply.what <= 2) {
                    applyStream(reply.what, text, append);
                    Main ui = currentUi();
                    if (ui != null) ui.sendStream(id, reply.what, text, append);
                } else if (fromFile && resultFile(app.getFilesDir(), id).isFile()) {
                    finishFromResultFile();
                } else {
                    finishJob(reply.what, text);
                }
                return true;
            }));
            try {
                worker.send(m);
            } catch (Exception e) {
                onServiceDisconnected(component);
            }
        }

        @Override
        public void onServiceDisconnected(ComponentName component) {
            synchronized (SESSION_LOCK) {
                if (finished) return;
            }
            // If :inference already wrote a result file before exiting, commit it instead of reporting an error.
            File rf = resultFile(app.getFilesDir(), id);
            if (rf.isFile()) {
                finishFromResultFile();
            } else {
                finishJob(5, "処理が中断されました。メモリ不足やモデルの形式をご確認ください。");
            }
        }

        void cancel() {
            synchronized (SESSION_LOCK) {
                if (finished) return;
            }
            String partial = currentPartial();
            try {
                if (worker != null) {
                    Message stopMsg = Message.obtain(null, 9);
                    stopMsg.getData().putString("id", id);
                    worker.send(stopMsg);
                } else {
                    app.startService(new Intent(app, Inference.class)
                        .setAction(Inference.ACTION_STOP)
                        .putExtra(Inference.EXTRA_ID, id));
                }
            } catch (Exception ignored) {
            }
            finishJob(6, partial);
        }

        private void finishFromResultFile() {
            synchronized (SESSION_LOCK) {
                if (session != this || finished) return;
                finished = true;
                session = null;
            }
            if (bound) {
                try { app.unbindService(this); } catch (IllegalArgumentException ignored) {}
                bound = false;
            }
            Main ui0 = currentUi();
            if (ui0 != null) ui0.refreshKeepScreen();
            disk.execute(() -> {
                File rf = resultFile(app.getFilesDir(), id);
                String outJson = "{}";
                String notifyText = null;
                try {
                    JSONObject obj = new JSONObject(readUtf8(rf));
                    if (!obj.has("op")) obj.put("op", "finish");
                    outJson = callCore(app, obj);
                    if (shouldDeleteResultAfterCommit(outJson)) {
                        rf.delete();
                    }
                    if (obj.has("reason")) {
                        notifyText = obj.optString("reason");
                    } else if (!"stopped".equals(obj.optString("status"))) {
                        notifyText = isImage ? "画像の生成が完了しました。" : "返答の生成が完了しました。";
                    }
                } catch (JSONException corrupt) {
                    rf.delete();
                } catch (IOException transientIo) {
                    // Retain .result.json so recovery can retry saving the result.
                } catch (RuntimeException ignored) {
                    // Retain .result.json on unexpected transient error.
                }
                final String doneData = outJson;
                final String summary = notifyText;
                main.post(() -> {
                    Main ui = currentUi();
                    if (ui != null) ui.sendDone(doneData);
                    if (!uiVisible && summary != null && !summary.isEmpty()) {
                        Notifications.postDone(app, Notifications.ID_DONE_INFERENCE, summary);
                    }
                });
            });
        }

        void finishJob(int code, String text) {
            synchronized (SESSION_LOCK) {
                if (session != this || finished) return;
                finished = true;
                session = null;
            }
            if (bound) {
                try { app.unbindService(this); } catch (IllegalArgumentException ignored) {}
                bound = false;
            }
            Main ui0 = currentUi();
            if (ui0 != null) ui0.refreshKeepScreen();
            disk.execute(() -> {
                String outJson = "{}";
                try {
                    JSONObject a = new JSONObject().put("op", "finish").put("id", id);
                    if (code == 5 || (code == 6 && text.isEmpty()))
                        a.put("reason", code == 5 ? text : "生成を停止しました。");
                    else
                        a.put("reply", text)
                            .put("status", code == 4 ? "limit" : code == 6 ? "stopped" : "done");
                    outJson = callCore(app, a);
                    if (shouldDeleteResultAfterCommit(outJson)) {
                        resultFile(app.getFilesDir(), id).delete();
                    }
                    jobFile(app.getFilesDir(), id).delete();
                    deleteActiveMarkerIfMatches(app.getFilesDir(), id);
                } catch (Exception ignored) {
                }
                final String doneData = outJson;
                final String summary = code == 6 ? null
                    : code == 5 ? text
                    : isImage ? "画像の生成が完了しました。" : "返答の生成が完了しました。";
                main.post(() -> {
                    Main ui = currentUi();
                    if (ui != null) ui.sendDone(doneData);
                    if (!uiVisible && summary != null && !summary.isEmpty()) {
                        Notifications.postDone(app, Notifications.ID_DONE_INFERENCE, summary);
                    }
                });
            });
        }
    }
}
