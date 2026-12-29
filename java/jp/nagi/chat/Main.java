package jp.nagi.chat;

import android.Manifest;
import android.app.Activity;
import android.content.*;
import android.content.pm.PackageManager;
import android.content.res.Configuration;
import android.database.Cursor;
import android.net.Uri;
import android.os.*;
import android.provider.OpenableColumns;
import android.view.*;
import android.webkit.*;
import android.widget.FrameLayout;
import java.io.*;
import java.util.*;
import org.json.*;

public final class Main extends Activity {
    static {
        System.loadLibrary("nagi");
    }
    static native String core(String path, String json);
    static native String probeImage(byte[] header, long length);
    static native String probeImageFor(byte[] header, long length, boolean flexible);
    private static final String HOME = "https://nagi.invalid/";
    private static final int REQ_NOTIF = 43;
    private WebView web;
    private Uri choice;
    private String fileName;
    private long fileSize = -1;
    private long pickSeq;
    private long exportSeq;
    private String imageSlot = "";
    private boolean imageFlexible;
    private ImageImport imageImport;
    private String exportId;
    private volatile boolean pageReady;
    private File partial() { return QwenDownload.partial(getFilesDir()); }

    @Override
    protected void onCreate(Bundle saved) {
        super.onCreate(saved);
        if (saved != null) {
            exportId = saved.getString("exportId");
        }
        Context app = getApplicationContext();
        imageImport = new ImageImport(getFilesDir(), getContentResolver(), obj -> BackgroundState.callCore(app, obj));
        BackgroundState.attach(this);
        BackgroundState.runStartupRecovery(app, imageImport);
        BackgroundState.tryReconnectInference(app);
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
        refreshKeepScreen();
    }

    @Override
    protected void onStart() {
        super.onStart();
        BackgroundState.setVisible(this, true);
        refreshKeepScreen();
        if (pageReady) {
            BackgroundState.disk.execute(() -> {
                BackgroundState.commitPendingResults(getApplicationContext());
                js("window.syncBackground && window.syncBackground()");
            });
        }
    }

    @Override
    protected void onStop() {
        BackgroundState.setVisible(this, false);
        super.onStop();
    }

    @Override
    protected void onSaveInstanceState(Bundle outState) {
        super.onSaveInstanceState(outState);
        if (exportId != null) outState.putString("exportId", exportId);
    }

    private void maybeRequestNotifications() {
        if (Build.VERSION.SDK_INT < 33) return;
        if (checkSelfPermission(Manifest.permission.POST_NOTIFICATIONS) == PackageManager.PERMISSION_GRANTED) return;
        SharedPreferences prefs = getSharedPreferences("nagi_prefs", MODE_PRIVATE);
        if (prefs.getBoolean("asked_notif", false)) return;
        prefs.edit().putBoolean("asked_notif", true).apply();
        requestPermissions(new String[] { Manifest.permission.POST_NOTIFICATIONS }, REQ_NOTIF);
    }

    void refreshKeepScreen() {
        runOnUiThread(() -> {
            if (isDestroyed() || isFinishing()) return;
            if (Wifi.sharing || BackgroundState.isBusy() || BackgroundState.isTransferActive()) {
                getWindow().addFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON);
            } else {
                getWindow().clearFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON);
            }
        });
    }

    private void js(String code) {
        runOnUiThread(() -> {
            if (!isDestroyed() && !isFinishing())
                web.evaluateJavascript(code, null);
        });
    }

    static String quote(String text) {
        return JSONObject.quote(text).replace("\u2028", "\\u2028").replace("\u2029", "\\u2029");
    }

    private void respond(long n, String data) {
        js("window.receive(" + n + "," + quote(data) + ")");
    }

    private void error(long n, String message) {
        respond(n, "{\"failure\":" + quote(message) + "}");
    }

    void sendStream(String id, int kind, String text) {
        sendStream(id, kind, text, false);
    }

    void sendStream(String id, int kind, String text, boolean append) {
        js("window.stream && window.stream(" + quote(id) + "," + kind + "," + quote(text) + "," + append + ")");
    }

    void sendDone(String rawJson) {
        refreshKeepScreen();
        js("window.done && window.done(" + quote(rawJson) + ")");
    }

    void sendTransferProgress(long done, long total, boolean verifying) {
        js("window.transferProgress && window.transferProgress(" + done + "," + total + "," + verifying + ")");
    }

    void deliverTransferResult(long n, String data, boolean resumed) {
        refreshKeepScreen();
        if (resumed) {
            js("window.transferFinished && window.transferFinished(" + quote(data) + ")");
        } else {
            respond(n, data);
        }
    }

    private String call(JSONObject obj) {
        return BackgroundState.callCore(getApplicationContext(), obj);
    }

    @Override
    public void onBackPressed() {
        handleBack();
    }

    private void handleBack() {
        if (isDestroyed() || isFinishing() || web == null) return;
        web.evaluateJavascript("window.back ? window.back() : false", value -> {
            if (!isDestroyed() && !isFinishing() && !"true".equals(value))
                moveTaskToBack(true);
        });
    }

    @Override
    protected void onDestroy() {
        // Do NOT cancel active inference, transfers, or background Wi-Fi provider/sessions
        // across Activity recreation or backgrounding.
        if (isFinishing() && !Wifi.sharing && Wifi.peers.isEmpty()) {
            Wifi.close(getApplicationContext());
        }
        BackgroundState.detach(this);
        if (web != null) {
            web.stopLoading();
            web.removeJavascriptInterface("Native");
            android.view.ViewParent parent = web.getParent();
            if (parent instanceof android.view.ViewGroup) {
                ((android.view.ViewGroup) parent).removeView(web);
            }
            web.destroy();
            web = null;
        }
        super.onDestroy();
    }

    void refreshWifiUi() {
        refreshKeepScreen();
        js("window.syncWifiBackground && window.syncWifiBackground()");
    }

    @Override
    public void onConfigurationChanged(Configuration config) {
        super.onConfigurationChanged(config);
        if (pageReady) js("window.paintAppearance && window.paintAppearance()");
    }

    private void paintSystemBars(boolean dark) {
        if (isFinishing() || isDestroyed()) return;
        Window window = getWindow();
        int color = dark ? 0xff0d181e : 0xfff5f8f8;
        window.setStatusBarColor(color);
        window.setNavigationBarColor(color);
        web.setBackgroundColor(color);
        if (Build.VERSION.SDK_INT >= 35) {
            // Edge-to-edge windows draw the root view underneath system bars.
            android.view.ViewParent parent = web != null ? web.getParent() : null;
            if (parent instanceof View) {
                ((View) parent).setBackgroundColor(color);
            }
        }
        if (Build.VERSION.SDK_INT >= 30) {
            WindowInsetsController controller = window.getInsetsController();
            int mask = WindowInsetsController.APPEARANCE_LIGHT_STATUS_BARS
                | WindowInsetsController.APPEARANCE_LIGHT_NAVIGATION_BARS;
            if (controller != null) controller.setSystemBarsAppearance(dark ? 0 : mask, mask);
        } else {
            View decor = window.getDecorView();
            int flags = decor.getSystemUiVisibility();
            int mask = View.SYSTEM_UI_FLAG_LIGHT_STATUS_BAR | View.SYSTEM_UI_FLAG_LIGHT_NAVIGATION_BAR;
            decor.setSystemUiVisibility(dark ? (flags & ~mask) : (flags | mask));
        }
    }

    private static boolean isAllowedDuringTransfer(String op) {
        switch (op) {
            case "haptic":
            case "copy":
            case "menu":
            case "load":
            case "open":
            case "history":
            case "storage":
            case "prompts":
            case "componentStatus":
            case "select":
                return true;
            default:
                return false;
        }
    }

    public final class Bridge {
        @JavascriptInterface public boolean systemDark() {
            return (getResources().getConfiguration().uiMode & Configuration.UI_MODE_NIGHT_MASK)
                == Configuration.UI_MODE_NIGHT_YES;
        }
        @JavascriptInterface public void paintBars(boolean dark) {
            runOnUiThread(() -> paintSystemBars(dark));
        }
        @JavascriptInterface public boolean setup4B() { return BuildInfo.FOUR_B; }
        @JavascriptInterface public int buildNumber() { return BuildInfo.CODE; }
        @JavascriptInterface public String version() { return BuildInfo.VERSION; }
        @JavascriptInterface public void cancelTransfer() {
            runOnUiThread(BackgroundState::cancelTransfer);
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
        boolean startingSet = false;
        try {
            JSONObject a = new JSONObject(raw);
            String op = a.getString("op");
            if ("wifi".equals(op)) {
                String command = a.getString("command");
                if (command.startsWith("start ")) maybeRequestNotifications();
                Wifi.queue.execute(() -> {
                    String value = Wifi.handle(getApplicationContext(), command);
                    refreshKeepScreen();
                    respond(n, "{\"value\":" + quote(value) + "}");
                });
                return;
            }
            if ("hardware".equals(op)) {
                final Context appCtx = getApplicationContext();
                final java.lang.ref.WeakReference<Main> selfRef = new java.lang.ref.WeakReference<>(this);
                new Thread(() -> {
                    String models = HardwareInfo.models(appCtx);
                    Main target = selfRef.get();
                    if (target != null) target.respond(n, models);
                }, "NagiHardware").start();
                return;
            }
            if ("memory".equals(op)) {
                respond(n, HardwareInfo.memory(this));
                return;
            }
            if ("bgStatus".equals(op)) {
                BackgroundState.disk.execute(() -> {
                    BackgroundState.commitPendingResults(getApplicationContext());
                    BackgroundState.tryReconnectInference(getApplicationContext());
                    JSONObject out = new JSONObject();
                    BackgroundState.attachBackgroundFields(out);
                    respond(n, out.toString());
                });
                return;
            }
            if (BackgroundState.isTransferActive() && !isAllowedDuringTransfer(op)) {
                error(n, "ファイルの保存が終わるまでお待ちください。");
                return;
            }
            switch (op) {
                case "download4B":
                case "downloadComponent":
                    if (!BuildInfo.FOUR_B || BackgroundState.isBusy()) {
                        error(n, "現在は取得できません。");
                        return;
                    }
                    maybeRequestNotifications();
                    beginTransfer(true, n, a, null, null, -1);
                    return;
                case "discard4B":
                    if (!BuildInfo.FOUR_B) throw new IllegalArgumentException();
                    BackgroundState.disk.execute(() -> {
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
                    BackgroundState.disk.execute(() -> respond(n, call(a)));
                    return;
                case "useComponent":
                    if (!BuildInfo.FOUR_B) throw new IllegalArgumentException();
                    BackgroundState.disk.execute(() -> {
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
                    ClipData clip = ClipData.newPlainText("Nagi", a.getString("text"));
                    if (a.optBoolean("sensitive", false)) {
                        android.os.PersistableBundle extras = new android.os.PersistableBundle();
                        extras.putBoolean("android.content.extra.IS_SENSITIVE", true);
                        clip.getDescription().setExtras(extras);
                    }
                    ((ClipboardManager) getSystemService(CLIPBOARD_SERVICE))
                        .setPrimaryClip(clip);
                    respond(n, "{}");
                    return;
                case "pick":
                    if (pickSeq != 0) {
                        respond(n, "{\"cancelled\":true}");
                        return;
                    }
                    pickSeq = n;
                    imageSlot = a.optString("slot");
                    imageFlexible = a.optBoolean("flexible", false);
                    try {
                        startActivityForResult(new Intent(Intent.ACTION_OPEN_DOCUMENT)
                                                   .addCategory(Intent.CATEGORY_OPENABLE)
                                                   .setType("*/*"),
                            41);
                    } catch (RuntimeException e) {
                        pickSeq = 0;
                        throw e;
                    }
                    return;
                case "export":
                    if (exportSeq != 0) {
                        respond(n, "{\"cancelled\":true}");
                        return;
                    }
                    String targetExportId = a.getString("id");
                    if (!targetExportId.matches("[0-9a-f-]{36}"))
                        throw new IOException();
                    exportId = targetExportId;
                    exportSeq = n;
                    try {
                        startActivityForResult(
                            new Intent(Intent.ACTION_CREATE_DOCUMENT)
                                .addCategory(Intent.CATEGORY_OPENABLE)
                                .setType("image/png")
                                .putExtra(Intent.EXTRA_TITLE, "Nagi-" + exportId.substring(0, 8) + ".png"),
                            42);
                    } catch (RuntimeException e) {
                        exportSeq = 0;
                        exportId = null;
                        throw e;
                    }
                    return;
                case "stop":
                    BackgroundState.cancelInference();
                    respond(n, "{}");
                    return;
                case "send":
                    if (BackgroundState.isBusy()) {
                        error(n, "生成中です。");
                        return;
                    }
                    maybeRequestNotifications();
                    a.put("id", UUID.randomUUID().toString()).put("time", System.currentTimeMillis());
                    BackgroundState.setStarting(true);
                    startingSet = true;
                    break;
                case "register":
                case "registerLora":
                    if (BackgroundState.isBusy()) {
                        error(n, "生成を停止してから追加してください。");
                        return;
                    }
                    maybeRequestNotifications();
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
                case "appearance":
                case "prompts":
                case "savePrompt":
                case "deletePrompt":
                case "storage":
                case "componentStatus":
                case "select":
                    break;
                case "forget":
                case "renameModel":
                case "setLoras":
                case "forgetLora":
                case "disableBuiltin":
                case "restoreBuiltin":
                    if (BackgroundState.isBusy()) {
                        error(n, "生成を停止してからモデルを管理してください。");
                        return;
                    }
                    break;
                default:
                    throw new IllegalArgumentException();
            }
            BackgroundState.disk.execute(() -> {
                try {
                    if ("menu".equals(op) || "load".equals(op) || "open".equals(op) || "history".equals(op)) {
                        BackgroundState.commitPendingResults(getApplicationContext());
                        BackgroundState.tryReconnectInference(getApplicationContext());
                    }
                    String data = call(a);
                    if ("menu".equals(op) || "load".equals(op)) {
                        try {
                            JSONObject out = new JSONObject(data);
                            BackgroundState.attachBackgroundFields(out);
                            data = out.toString();
                        } catch (JSONException ignored) {}
                        pageReady = true;
                    }
                    if (!op.equals("send")) {
                        respond(n, data);
                        return;
                    }
                    JSONObject out = new JSONObject(data);
                    if (!out.has("job")) {
                        BackgroundState.setStarting(false);
                        respond(n, data);
                        return;
                    }
                    JSONObject job = out.getJSONObject("job");
                    String chatId = out.optJSONObject("view") != null
                        && out.optJSONObject("view").optJSONObject("chat") != null
                        ? out.optJSONObject("view").optJSONObject("chat").optString("id", a.optString("id"))
                        : a.optString("id");
                    String jobId = a.optString("id");
                    boolean isImage = job.optBoolean("image", false);
                    final String sendData = data;
                    runOnUiThread(() -> {
                        try {
                            BackgroundState.startInference(getApplicationContext(), jobId, chatId, isImage, job);
                        } finally {
                            BackgroundState.setStarting(false);
                        }
                        refreshKeepScreen();
                        respond(n, sendData);
                    });
                } catch (Throwable e) {
                    if ("send".equals(op)) {
                        BackgroundState.setStarting(false);
                        error(n, "生成を開始できませんでした。");
                    } else {
                        error(n, "操作を完了できませんでした。");
                    }
                }
            });
            startingSet = false;
        } catch (Throwable e) {
            if (startingSet) BackgroundState.setStarting(false);
            error(n, "操作を完了できませんでした。");
        }
    }

    @Override
    protected void onActivityResult(int code, int status, Intent result) {
        super.onActivityResult(code, status, result);
        if (code == 41) {
            long n = pickSeq;
            pickSeq = 0;
            String slot = imageSlot;
            boolean flexible = imageFlexible;
            if (n == 0) return;
            if (status != RESULT_OK || result == null || result.getData() == null) {
                respond(n, "{\"cancelled\":true}");
                return;
            }
            Uri uri = result.getData();
            if (!"content".equals(uri.getScheme())) {
                error(n, "ファイルを選択してください。");
                return;
            }
            choice = null;
            BackgroundState.disk.execute(() -> {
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
                    if (!slot.isEmpty()) imageImport.select(slot, uri, name, size, flexible, item);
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
            long n = exportSeq;
            String id = exportId;
            exportSeq = 0;
            exportId = null;
            if (n == 0) return;
            if (status != RESULT_OK || result == null || result.getData() == null) {
                respond(n, "{\"cancelled\":true}");
                return;
            }
            Uri uri = result.getData();
            if (!"content".equals(uri.getScheme())) {
                error(n, "ファイルを選択してください。");
                return;
            }
            if (id == null || !id.matches("[0-9a-f-]{36}")) {
                error(n, "画像を保存できませんでした。");
                return;
            }
            BackgroundState.disk.execute(() -> {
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
        final Context app = getApplicationContext();
        final ImageImport importer = this.imageImport;
        final String opName = a.optString("op");
        final String title = "download4B".equals(opName) ? "Qwen3.5 4B"
            : "downloadComponent".equals(opName) ? "共有部品"
            : a.optString("name");
        refreshKeepScreen();
        BackgroundState.startTransfer(this, download, title, n, new BackgroundState.TransferRunner() {
            @Override
            public String run(Transfer task) throws Exception {
                return install(app, importer, task, download, a, uri, name, size);
            }

            @Override
            public String formatError(Transfer task, Exception e) {
                return task.stopped() ? (download ? "取得を一時停止しました" : "コピーを中止しました")
                    : e instanceof Transfer.Problem ? e.getMessage()
                    : download ? "通信が中断されました。接続を確認して再試行してください。"
                    : "読み込めませんでした。ファイルと空き容量をご確認ください。";
            }

            @Override
            public String doneMessage(String resultJson) {
                try {
                    JSONObject obj = new JSONObject(resultJson);
                    if (obj.has("failure")) return obj.optString("failure");
                    if (obj.has("componentId")) return "共有部品の取得が完了しました。";
                    return download ? "モデルのダウンロードが完了しました。" : "モデルの登録が完了しました。";
                } catch (JSONException e) {
                    return null;
                }
            }
        });
    }

    private static String install(Context app, ImageImport imageImport, Transfer task,
            boolean download, JSONObject a, Uri uri, String name, long size) throws Exception {
        File filesDir = app.getFilesDir();
        if (download && "downloadComponent".equals(a.optString("op"))) {
            String cid = a.getString("id");
            String catalogJson = BackgroundState.callCore(app, new JSONObject().put("op", "imageComponents"));
            JSONObject preset = ComponentDownload.findPreset(catalogJson, cid);
            ComponentDownload.fetch(filesDir, preset, task);
            JSONObject status = new JSONObject(BackgroundState.callCore(app, new JSONObject().put("op", "componentStatus")));
            return new JSONObject().put("componentId", cid).put("componentState", status).toString();
        }
        boolean image = "image".equals(a.optString("type"));
        boolean lora = "registerLora".equals(a.optString("op"));
        if (image && !android.os.Process.is64Bit())
            throw new Transfer.Problem("画像生成には64ビット端末が必要です。");
        String ext = image ? ".safetensors" : ".gguf";
        String id = UUID.randomUUID().toString();
        if (image && !lora && !download) return imageImport.install(task, a, id);
        File stage = download ? QwenDownload.partial(filesDir) : new File(filesDir, id + ".importing");
        File target = new File(filesDir, id + (lora ? ".lora" : ".model"));
        boolean keep = false;
        try {
            if (download) {
                QwenDownload.fetch(stage, task);
                a = new JSONObject().put("op", "register").put("name", "Qwen3.5 4B")
                    .put("type", "chat").put("newChat", a.optBoolean("newChat", true)).put("downloaded", true);
            } else {
                if (uri == null || name == null || !name.toLowerCase(Locale.ROOT).endsWith(ext))
                    throw new Transfer.Problem(ext + " ファイルを選んでください。");
                int pad = 0;
                if (image) {
                    try (InputStream hin = app.getContentResolver().openInputStream(uri)) {
                        if (hin == null) throw new Transfer.Problem("ファイルを開けません。");
                        pad = ImageHeader.pad(ImageHeader.read(hin, size > 0 ? size : -1).length);
                    }
                }
                Transfer.checkSpace(filesDir.getUsableSpace(),
                    size > 0 ? Math.addExact(size, pad) : Transfer.UNKNOWN_CHUNK);
                try (InputStream in = app.getContentResolver().openInputStream(uri)) {
                    if (in == null) throw new Transfer.Problem("ファイルを開けません。");
                    if (image) task.copySafetensors(in, stage, size > 0 ? size : -1, pad);
                    else task.copy(in, stage, 0, size > 0 ? size : -1);
                }
            }
            task.check();
            boolean preferred = ModelFile.inspect(stage, image, lora);
            a.put("fileName", download ? "Qwen3.5-4B-Q4_K_M.gguf" : name);
            if (download && !preferred) throw new Transfer.Problem("Qwen3.5 4B を確認できませんでした。");
            task.check();
            if (!stage.renameTo(target)) throw new IOException();
            String state = BackgroundState.callCore(app, a.put("id", id).put("size", target.length()).put("preferred", preferred));
            keep = !new JSONObject(state).has("failure");
            return state;
        } finally {
            if (!keep && target.exists()) {
                if (!download || !target.renameTo(stage)) target.delete();
            }
            if (!download) stage.delete();
        }
    }
}
