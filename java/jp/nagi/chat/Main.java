package jp.nagi.chat;

import android.app.Activity;
import android.app.ActivityManager;
import android.content.*;
import android.database.Cursor;
import android.net.Uri;
import android.os.*;
import android.provider.OpenableColumns;
import android.view.*;
import android.webkit.*;
import android.widget.FrameLayout;
import java.io.*;
import java.util.*;
import java.util.concurrent.*;
import org.json.*;

public final class Main extends Activity {
    static {
        System.loadLibrary("nagi");
    }
    private static native String core(String path, String json);
    static native String probeImage(byte[] header, long length);
    private static final ExecutorService disk = Executors.newSingleThreadExecutor();
    private static final String HOME = "https://nagi.invalid/";
    private WebView web;
    private Uri choice;
    private String fileName;
    private long fileSize = -1;
    private long pickId;
    private String imageSlot = "";
    private ImageImport imageImport;
    private String exportId;
    private Session session;
    private volatile Transfer transfer;
    private boolean starting;
    private File partial() { return QwenDownload.partial(getFilesDir()); }


    @Override
    protected void onCreate(Bundle saved) {
        super.onCreate(saved);
        imageImport = new ImageImport(getFilesDir(), getContentResolver(), this::call);
        disk.execute(() -> {
            imageImport.recover();
            File legacy = new File(getFilesDir(), "qwen35.part");
            if (BuildInfo.FOUR_B && legacy.isFile() && !partial().exists()) legacy.renameTo(partial());
            // Process death during a manual import must not strand a large model.
            File[] leftovers = getFilesDir().listFiles((dir, name) -> name.matches("[a-f0-9-]{36}\\.importing"));
            if (leftovers != null) for (File item : leftovers) item.delete();
        });
        FrameLayout root = new FrameLayout(this);
        web = new WebView(this);
        // Keep the launch mark visible until WebView paints its first page.
        web.setBackgroundColor(android.graphics.Color.TRANSPARENT);
        root.addView(web);
        if (Build.VERSION.SDK_INT >= 35) {
            root.setOnApplyWindowInsetsListener((v, insets) -> {
                android.graphics.Insets i = insets.getInsets(WindowInsets.Type.systemBars()
                    | WindowInsets.Type.displayCutout() | WindowInsets.Type.ime());
                v.setPadding(i.left, i.top, i.right, i.bottom);
                return WindowInsets.CONSUMED;
            });
        }
        setContentView(root);
        if (Build.VERSION.SDK_INT >= 33) {
            getOnBackInvokedDispatcher().registerOnBackInvokedCallback(
                android.window.OnBackInvokedDispatcher.PRIORITY_DEFAULT, this::handleBack);
        }
        WebSettings ws = web.getSettings();
        ws.setAllowFileAccess(false);
        ws.setAllowContentAccess(false);
        ws.setBlockNetworkLoads(true);
        ws.setJavaScriptEnabled(true);
        ws.setSaveFormData(false);
        ws.setCacheMode(WebSettings.LOAD_NO_CACHE);
        web.setOverScrollMode(View.OVER_SCROLL_NEVER);
        web.setWebViewClient(new WebViewClient() {
            @Override
            public boolean shouldOverrideUrlLoading(WebView view, WebResourceRequest req) {
                return true;
            }
            @Override
            public WebResourceResponse shouldInterceptRequest(WebView v, WebResourceRequest req) {
                String url = req.getUrl().toString();
                if (url.startsWith(HOME)) {
                    String f = url.substring(HOME.length());
                    try {
                        if (f.matches("[a-f0-9-]{36}\\.img"))
                            return new WebResourceResponse("image/png", null, openFileInput(f));
                        if (f.matches("[a-z]+\\.(html|js|css|webp|txt)")) {
                            String type = f.endsWith("js") ? "application/javascript"
                                : f.endsWith("css")        ? "text/css"
                                : f.endsWith("webp")       ? "image/webp"
                                : f.endsWith("txt")        ? "text/plain"
                                                           : "text/html";
                            return new WebResourceResponse(type, "UTF-8", getAssets().open(f));
                        }
                    } catch (IOException ignored) {
                    }
                }
                return new WebResourceResponse("text/plain", "UTF-8", null);
            }
        });
        web.addJavascriptInterface(new Bridge(), "Native");
        web.loadUrl(HOME + "index.html");
    }
    private void js(String code) {
        runOnUiThread(() -> {
            if (!isDestroyed() && !isFinishing())
                web.evaluateJavascript(code, null);
        });
    }
    private static String quote(String text) {
        return JSONObject.quote(text).replace("\u2028", "\\u2028").replace("\u2029", "\\u2029");
    }
    private void respond(long n, String data) {
        js("window.receive(" + n + "," + quote(data) + ")");
    }
    private void error(long n, String message) {
        respond(n, "{\"failure\":" + quote(message) + "}");
    }
    private String call(JSONObject obj) {
        try {
            obj.put("fourB", BuildInfo.FOUR_B);
            String op = obj.optString("op");
            if (BuildInfo.FOUR_B && ("storage".equals(op) || "menu".equals(op))) {
                ActivityManager.MemoryInfo info = new ActivityManager.MemoryInfo();
                getSystemService(ActivityManager.class).getMemoryInfo(info);
                obj.put("setup", new JSONObject().put("total", QwenDownload.BYTES)
                    .put("bytes", partial().length()).put("free", getFilesDir().getUsableSpace())
                    .put("reserve", Transfer.RESERVE).put("ram", info.totalMem));
            }
            obj.put("lite", getPackageName().endsWith(".lite"));
            if ("storage".equals(obj.optString("op")))
                obj.put("free", getFilesDir().getUsableSpace());
        } catch (JSONException impossible) {
            throw new IllegalArgumentException(impossible);
        }
        return core(getFilesDir().getPath(), obj.toString());
    }
    @Override
    public void onBackPressed() {
        handleBack();
    }
    private void handleBack() {
        web.evaluateJavascript("window.back ? window.back() : false", value -> {
            if (!"true".equals(value))
                moveTaskToBack(true);
        });
    }
    @Override
    protected void onDestroy() {
        if (session != null)
            session.cancel();
        if (transfer != null) transfer.cancel();
        web.removeJavascriptInterface("Native");
        web.destroy();
        super.onDestroy();
    }
    public final class Bridge {
        @JavascriptInterface public boolean setup4B() { return BuildInfo.FOUR_B; }
        @JavascriptInterface public String version() { return BuildInfo.VERSION; }
        @JavascriptInterface public void cancelTransfer() {
            runOnUiThread(() -> {
                if (transfer != null) transfer.cancel();
            });
        }
        @JavascriptInterface
        public boolean images() {
            return android.os.Process.is64Bit();
        }
        @JavascriptInterface
        public void perform(long n, String raw) {
            runOnUiThread(() -> handle(n, raw));
        }
    }
    private void handle(long n, String raw) {
        try {
            JSONObject a = new JSONObject(raw);
            String op = a.getString("op");
            if (transfer != null && !op.equals("haptic")) {
                error(n, "ファイルの保存が終わるまでお待ちください。");
                return;
            }
            switch (op) {
                case "download4B":
                case "downloadComponent":
                    if (!BuildInfo.FOUR_B || session != null || starting) {
                        error(n, "現在は取得できません。");
                        return;
                    }
                    beginTransfer(true, n, a, null, null, -1);
                    return;
                case "discard4B":
                    if (!BuildInfo.FOUR_B) throw new IllegalArgumentException();
                    disk.execute(() -> {
                        try {
                            QwenDownload.discard(partial());
                            respond(n, "{}");
                        } catch (IOException e) {
                            error(n, "一時データを削除できませんでした。");
                        }
                    });
                    return;
                case "discardComponent":
                    if (!BuildInfo.FOUR_B) throw new IllegalArgumentException();
                    disk.execute(() -> respond(n, call(a)));
                    return;
                case "useComponent":
                    if (!BuildInfo.FOUR_B) throw new IllegalArgumentException();
                    disk.execute(() -> {
                        try {
                            String cid = a.getString("id");
                            String slot = a.getString("slot");
                            String catalogJson = call(new JSONObject().put("op", "imageComponents"));
                            JSONObject preset = ComponentDownload.findPreset(catalogJson, cid);
                            File compFile = ComponentDownload.file(getFilesDir(), cid);
                            if (!compFile.isFile() || compFile.length() != preset.getLong("bytes"))
                                throw new Transfer.Problem("共有部品が見つかりません。ダウンロードしてください。");
                            JSONObject item = new JSONObject()
                                .put("free", getFilesDir().getUsableSpace())
                                .put("reserve", Transfer.RESERVE);
                            imageImport.selectLocal(slot, compFile, preset.getString("fileName"), cid, item);
                            respond(n, item.toString());
                        } catch (Transfer.Problem e) {
                            error(n, e.getMessage());
                        } catch (Exception e) {
                            error(n, "共有部品を確認できませんでした。");
                        }
                    });
                    return;
                case "copy":
                    ((ClipboardManager) getSystemService(CLIPBOARD_SERVICE))
                        .setPrimaryClip(ClipData.newPlainText("Nagi", a.getString("text")));
                    respond(n, "{}");
                    return;
                case "pick":
                    pickId = n;
                    imageSlot = a.optString("slot");
                    startActivityForResult(new Intent(Intent.ACTION_OPEN_DOCUMENT)
                                               .addCategory(Intent.CATEGORY_OPENABLE)
                                               .setType("*/*"),
                        41);
                    return;
                case "export":
                    exportId = a.getString("id");
                    if (!exportId.matches("[0-9a-f-]{36}"))
                        throw new IOException();
                    pickId = n;
                    startActivityForResult(
                        new Intent(Intent.ACTION_CREATE_DOCUMENT)
                            .addCategory(Intent.CATEGORY_OPENABLE)
                            .setType("image/png")
                            .putExtra(Intent.EXTRA_TITLE, "Nagi-" + exportId.substring(0, 8) + ".png"),
                        42);
                    return;
                case "stop":
                    if (session != null)
                        session.cancel();
                    respond(n, "{}");
                    return;
                case "send":
                    if (session != null || starting) {
                        error(n, "生成中です。");
                        return;
                    }
                    a.put("id", UUID.randomUUID().toString()).put("time", System.currentTimeMillis());
                    starting = true;
                    break;
                case "register":
                case "registerLora":
                    if (session != null) {
                        error(n, "生成を停止してから追加してください。");
                        return;
                    }
                    beginTransfer(false, n, a, choice, fileName, fileSize);
                    return;
                case "haptic":
                    web.performHapticFeedback(HapticFeedbackConstants.LONG_PRESS);
                    respond(n, "{}");
                    return;
                case "menu":
                case "favorite":
                case "load":
                case "history":
                case "rename":
                case "open":
                case "new":
                case "remove":
                case "settings":
                case "storage":
                case "select":
                    break;
                case "forget":
                case "renameModel":
                case "setLoras":
                case "forgetLora":
                case "disableBuiltin":
                case "restoreBuiltin":
                    if (session != null) {
                        error(n, "生成を停止してからモデルを管理してください。");
                        return;
                    }
                    break;
                default:
                    throw new IllegalArgumentException();
            }
            disk.execute(() -> {
                String data = call(a);
                if (!op.equals("send")) {
                    respond(n, data);
                    return;
                }
                try {
                    JSONObject out = new JSONObject(data);
                    if (!out.has("job")) {
                        runOnUiThread(() -> starting = false);
                        respond(n, data);
                        return;
                    }
                    JSONObject job = out.getJSONObject("job");
                    runOnUiThread(() -> {
                        starting = false;
                        if (isDestroyed() || isFinishing()) return;
                        session = new Session(a.optString("id"), job);
                        respond(n, data);
                        session.start();
                    });
                } catch (Exception e) {
                    runOnUiThread(() -> starting = false);
                    error(n, "生成を開始できませんでした。");
                }
            });
        } catch (Exception e) {
            error(n, "操作を完了できませんでした。");
        }
    }
    @Override
    protected void onActivityResult(int code, int status, Intent result) {
        super.onActivityResult(code, status, result);
        long n = pickId;
        if (status != RESULT_OK || result == null || result.getData() == null) {
            respond(n, "{\"cancelled\":true}");
            return;
        }
        Uri uri = result.getData();
        if (!"content".equals(uri.getScheme())) {
            error(n, "ファイルを選択してください。");
            return;
        }
        if (code == 41) {
            choice = null;
            String slot = imageSlot;
            disk.execute(() -> {
                try (Cursor c = getContentResolver().query(uri,
                        new String[] {OpenableColumns.DISPLAY_NAME, OpenableColumns.SIZE},
                        null, null, null)) {
                    if (c == null || !c.moveToFirst()) throw new IOException();
                    int nameIndex = c.getColumnIndexOrThrow(OpenableColumns.DISPLAY_NAME);
                    int sizeIndex = c.getColumnIndex(OpenableColumns.SIZE);
                    String name = c.getString(nameIndex);
                    if (name == null) throw new IOException();
                    long size = sizeIndex < 0 || c.isNull(sizeIndex) ? -1 : c.getLong(sizeIndex);
                    JSONObject item = new JSONObject().put("file", name).put("size", size)
                        .put("free", getFilesDir().getUsableSpace()).put("reserve", Transfer.RESERVE);
                    if (!slot.isEmpty()) imageImport.select(slot, uri, name, size, item);
                    String resultData = item.toString();
                    runOnUiThread(() -> {
                        choice = slot.isEmpty() ? uri : null;
                        fileName = name;
                        fileSize = size;
                        respond(n, resultData);
                    });
                } catch (Transfer.Problem e) {
                    error(n, e.getMessage());
                } catch (Exception e) {
                    error(n, "ファイル情報が取得できません。端末内のファイルを確認してください。");
                }
            });
        } else if (code == 42) {
            String id = exportId;
            disk.execute(() -> {
                try {
                    try (InputStream in = openFileInput(id + ".img");
                            OutputStream out = getContentResolver().openOutputStream(uri, "wt")) {
                        if (out == null) throw new IOException();
                        byte[] buf = new byte[Transfer.BLOCK];
                        int count;
                        while ((count = in.read(buf)) != -1) out.write(buf, 0, count);
                    }
                    respond(n, "{}");
                } catch (Exception e) {
                    error(n, "画像を保存できませんでした。");
                }
            });
        }
    }
    private void beginTransfer(boolean download, long n, JSONObject a, Uri uri,
            String name, long size) {
        Transfer task = new Transfer((done, total, verifying) ->
            js("window.transferProgress(" + done + "," + total + "," + verifying + ")"));
        transfer = task;
        getWindow().addFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON);
        disk.execute(() -> {
            String result;
            try {
                result = install(task, download, a, uri, name, size);
            } catch (Exception e) {
                String message = task.stopped() ? (download ? "取得を一時停止しました" : "コピーを中止しました")
                    : e instanceof Transfer.Problem ? e.getMessage()
                    : download ? "通信が中断されました。接続を確認して再試行してください。"
                    : "読み込めませんでした。ファイルと空き容量をご確認ください。";
                result = "{\"failure\":" + quote(message) + "}";
            }
            final String data = result;
            runOnUiThread(() -> {
                transfer = null;
                getWindow().clearFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON);
                respond(n, data);
            });
        });
    }
    private String install(Transfer task, boolean download, JSONObject a, Uri uri,
            String name, long size) throws Exception {
        if (download && "downloadComponent".equals(a.optString("op"))) {
            String cid = a.getString("id");
            String catalogJson = call(new JSONObject().put("op", "imageComponents"));
            JSONObject preset = ComponentDownload.findPreset(catalogJson, cid);
            ComponentDownload.fetch(getFilesDir(), preset, task);
            JSONObject status = new JSONObject(call(new JSONObject().put("op", "componentStatus")));
            return new JSONObject().put("componentId", cid).put("componentState", status).toString();
        }
        boolean image = "image".equals(a.optString("type"));
        boolean lora = "registerLora".equals(a.optString("op"));
        if (image && !android.os.Process.is64Bit())
            throw new Transfer.Problem("画像生成には64ビット端末が必要です。");
        String ext = image ? ".safetensors" : ".gguf";
        String id = UUID.randomUUID().toString();
        if (image && !lora && !download) return imageImport.install(task, a, id);
        File stage = download ? partial() : new File(getFilesDir(), id + ".importing");
        File target = new File(getFilesDir(), id + (lora ? ".lora" : ".model"));
        boolean keep = false;
        try {
            if (download) {
                QwenDownload.fetch(stage, task);
                a = new JSONObject().put("op", "register").put("name", "Qwen3.5 4B")
                    .put("type", "chat").put("newChat", a.optBoolean("newChat", true)).put("downloaded", true);
            } else {
                if (uri == null || name == null || !name.toLowerCase(Locale.ROOT).endsWith(ext))
                    throw new Transfer.Problem(ext + " ファイルを選んでください。");
                Transfer.checkSpace(getFilesDir().getUsableSpace(), size);
                try (InputStream in = getContentResolver().openInputStream(uri)) {
                    task.copy(in, stage, 0, size > 0 ? size : -1);
                }
            }
            task.check();
            boolean preferred = ModelFile.inspect(stage, image, lora);
            a.put("fileName", download ? "Qwen3.5-4B-Q4_K_M.gguf" : name);
            if (download && !preferred) throw new Transfer.Problem("Qwen3.5 4B を確認できませんでした。");
            task.check();
            if (!stage.renameTo(target)) throw new IOException();
            String state = call(a.put("id", id).put("size", target.length()).put("preferred", preferred));
            keep = !new JSONObject(state).has("failure");
            return state;
        } finally {
            if (!keep && target.exists()) {
                if (!download || !target.renameTo(stage)) target.delete();
            }
            if (!download) stage.delete();
        }
    }
    private final class Session implements ServiceConnection {
        final String id;
        final JSONObject job;
        Messenger worker;
        boolean bound;
        String partial = "";
        Session(String id, JSONObject job) {
            this.id = id;
            this.job = job;
        }
        void start() {
            getWindow().addFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON);
            try {
                bound = bindService(new Intent(Main.this, Inference.class), this, BIND_AUTO_CREATE);
            } catch (Exception ignored) {
            }
            if (!bound)
                finishJob(5, "推論を開始できませんでした。");
        }
        public void onServiceConnected(ComponentName component, IBinder binder) {
            if (session != this)
                return;
            worker = new Messenger(binder);
            Message m = Message.obtain(null, 1);
            m.getData().putString("id", id);
            m.getData().putString("job", job.toString());
            m.replyTo = new Messenger(new Handler(Looper.getMainLooper(), reply -> {
                if (session != this)
                    return true;
                String text = reply.getData().getString("text", "");
                if (reply.what <= 2) {
                    if (reply.what == 2)
                        partial = text;
                    js("window.stream(" + quote(id) + "," + reply.what + "," + quote(text) + ")");
                } else
                    finishJob(reply.what, text);
                return true;
            }));
            try {
                worker.send(m);
            } catch (Exception e) {
                onServiceDisconnected(component);
            }
        }
        public void onServiceDisconnected(ComponentName component) {
            finishJob(5, "処理が中断されました。メモリ不足やモデルの形式をご確認ください。");
        }
        void cancel() {
            try {
                if (worker != null)
                    worker.send(Message.obtain(null, 9));
            } catch (Exception ignored) {
            }
            finishJob(6, partial);
        }
        void finishJob(int code, String text) {
            if (session != this)
                return;
            session = null;
            if (bound)
                unbindService(this);
            getWindow().clearFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON);
            disk.execute(() -> {
                try {
                    JSONObject a = new JSONObject().put("op", "finish").put("id", id);
                    if (code == 5 || code == 6 && text.isEmpty())
                        a.put("reason", code == 5 ? text : "生成を停止しました。");
                    else
                        a.put("reply", text)
                            .put("status",
                                code == 4       ? "limit"
                                    : code == 6 ? "stopped"
                                                : "done");
                    js("window.done(" + quote(call(a)) + ")");
                } catch (Exception ignored) {
                    js("window.done('{}')");
                }
            });
        }
    }
}
