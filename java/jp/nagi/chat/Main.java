package jp.nagi.chat;

import android.app.Activity;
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
    private static final ExecutorService disk = Executors.newSingleThreadExecutor();
    private static final String HOME = "https://nagi.invalid/";
    private WebView web;
    private Uri choice;
    private String fileName;
    private long pickId;
    private String exportId;
    private Session session;

    @Override
    protected void onCreate(Bundle saved) {
        super.onCreate(saved);
        disk.execute(() -> new File(getFilesDir(), "qwen35.part").delete());
        FrameLayout root = new FrameLayout(this);
        web = new WebView(this);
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
            obj.put("fourB", fourB());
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
        web.evaluateJavascript("window.back ? window.back() : false", value -> {
            if (!"true".equals(value))
                moveTaskToBack(true);
        });
    }
    @Override
    protected void onDestroy() {
        if (session != null)
            session.cancel();
        stopped = true;
        web.removeJavascriptInterface("Native");
        web.destroy();
        super.onDestroy();
    }
    private boolean fourB() {
        return checkSelfPermission("android.permission.INTERNET") == android.content.pm.PackageManager.PERMISSION_GRANTED;
    }
    private volatile boolean stopped;
    public final class Bridge {
        @JavascriptInterface public boolean setup4B() { return fourB(); }
        @JavascriptInterface public void cancelDownload() { stopped = true; }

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
            switch (op) {
                case "download4B":
                    if (!fourB() || session != null) { error(n, "現在は取得できません。"); return; }
                    stopped = false;
                    disk.execute(() -> download4B(n));
                    return;
                case "copy":
                    ((ClipboardManager) getSystemService(CLIPBOARD_SERVICE))
                        .setPrimaryClip(ClipData.newPlainText("Nagi", a.getString("text")));
                    respond(n, "{}");
                    return;
                case "pick":
                    pickId = n;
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
                    if (session != null) {
                        error(n, "生成中です。");
                        return;
                    }
                    a.put("id", UUID.randomUUID().toString()).put("time", System.currentTimeMillis());
                    break;
                case "register":
                case "registerLora":
                    if (session != null) {
                        error(n, "生成を停止してから追加してください。");
                        return;
                    }
                    Uri src = choice;
                    String name = fileName;
                    disk.execute(() -> importModel(n, a, src, name));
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
                        respond(n, data);
                        return;
                    }
                    JSONObject job = out.getJSONObject("job");
                    runOnUiThread(() -> {
                        if (isDestroyed())
                            return;
                        session = new Session(a.optString("id"), job);
                        respond(n, data);
                        session.start();
                    });
                } catch (Exception e) {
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
            choice = uri;
            try (Cursor c = getContentResolver().query(uri,
                     new String[] {OpenableColumns.DISPLAY_NAME, OpenableColumns.SIZE}, null, null,
                     null)) {
                if (c == null || !c.moveToFirst())
                    throw new IOException();
                fileName = c.getString(0);
                if (fileName == null)
                    throw new IOException();
                respond(n, new JSONObject().put("file", fileName).put("size", c.getLong(1)).toString());
            } catch (Exception e) {
                choice = null;
                fileName = null;
                error(n, "ファイル情報が取得できません。");
            }
        } else if (code == 42) {
            String id = exportId;
            disk.execute(() -> {
                try (InputStream in = openFileInput(id + ".img");
                     OutputStream out = getContentResolver().openOutputStream(uri)) {
                    copy(in, out);
                    respond(n, "{}");
                } catch (Exception e) {
                    error(n, "画像を保存できませんでした。");
                }
            });
        }
    }
    private static long copy(InputStream in, OutputStream out) throws IOException {
        int r;
        long size = 0;
        byte[] buf = new byte[262144];
        while ((r = in.read(buf)) != -1) {
            out.write(buf, 0, r);
            size += r;
        }
        return size;
    }
    private void download4B(long n) {
        String id = UUID.randomUUID().toString();
        File target = new File(getFilesDir(), id + ".model");
        File part = new File(getFilesDir(), "qwen35.part");
        boolean keep = false;
        try {
            QwenDownload.fetch(part, () -> stopped, (done,total) ->
                js("window.downloadProgress(" + done + "," + total + ")"));
            if (stopped || !part.renameTo(target)) throw new IOException();
            String state = call(new JSONObject().put("op","register").put("id",id)
                .put("name","Qwen3.5 4B").put("type","chat").put("size",target.length())
                .put("preferred",true).put("newChat",true));
            keep = !new JSONObject(state).has("failure");
            respond(n,state);
        } catch (Exception e) {
            error(n, stopped ? "取得を中止しました" : e instanceof QwenDownload.Problem ?
                e.getMessage() : "取得できませんでした。通信環境を確認するか、GGUFを登録してください。");
        } finally {
            if (!keep) target.delete();
            part.delete();
        }
    }
    private void importModel(long n, JSONObject a, Uri uri, String name) {
        boolean image = "image".equals(a.optString("type"));
        boolean lora = "registerLora".equals(a.optString("op"));
        if (image && !android.os.Process.is64Bit()) {
            error(n, "画像生成には64ビット端末が必要です。");
            return;
        }
        String ext = image ? ".safetensors" : ".gguf";
        if (uri == null || name == null || !name.toLowerCase(Locale.ROOT).endsWith(ext)) {
            error(n, ext + " ファイルを選んでください。");
            return;
        }
        String id = UUID.randomUUID().toString();
        File f = new File(getFilesDir(), id + (lora ? ".lora" : ".model"));
        boolean keep = false;
        try {
            long size;
            try (InputStream in = getContentResolver().openInputStream(uri);
                 FileOutputStream out = new FileOutputStream(f)) {
                byte[] buffer = new byte[262144];
                size = 0;
                long next = 16 * 1024 * 1024;
                int count;
                while ((count = in.read(buffer)) != -1) {
                    out.write(buffer, 0, count);
                    size += count;
                    if (size >= next) {
                        js("window.importProgress(" + size + ")");
                        next = size + 16 * 1024 * 1024;
                        if (f.getParentFile().getUsableSpace() < 32000000L)
                            throw new IOException();
                    }
                }
            }
            String reason = ModelFile.validate(f, image, lora);
            if (reason != null) {
                error(n, reason);
                return;
            }
            a.put("preferred", !image && !lora && ModelFile.isFourB(f));
            String state = call(a.put("id", id).put("size", size));
            keep = !new JSONObject(state).has("failure");
            respond(n, state);
        } catch (Exception e) {
            error(n, "読み込めませんでした。ファイルと空き容量をご確認ください。");
        } finally {
            if (!keep)
                f.delete();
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
