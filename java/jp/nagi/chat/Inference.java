package jp.nagi.chat;

import android.app.Service;
import android.content.Intent;
import android.graphics.Bitmap;
import android.os.*;
import java.io.*;
import java.nio.charset.StandardCharsets;
import org.json.*;

// A separate, non-exported process keeps native model failures away from the UI.
public final class Inference extends Service {
    private native int chat(String path, byte[][] turns, int budget,
        String[] paths, float[] weights);
    private native byte[] image(String[] bindings, byte[] prompt, byte[] negative, int width,
        int height, int steps, int seed, int clipSkip, float cfg, byte[] sampler, byte[] schedule,
        String[] paths, float[] weights);
    private final ByteArrayOutputStream answer = new ByteArrayOutputStream();
    private long last;
    private Messenger receiver;
    private String id;
    private boolean running;
    private final Messenger channel = new Messenger(new Handler(Looper.getMainLooper(), msg -> {
        if (msg.what == 9) {
            android.os.Process.killProcess(android.os.Process.myPid());
            return true;
        }
        if (running)
            return true;
        running = true;
        receiver = msg.replyTo;
        id = msg.getData().getString("id");
        String payload = msg.getData().getString("job");
        // Tokenizer regexes and image graphs can require a deeper native stack.
        new Thread(null, () -> runJob(payload), "NagiInference", 16L * 1024 * 1024).start();
        return true;
    }));
    @Override
    public IBinder onBind(Intent intent) {
        return channel.getBinder();
    }
    @Override
    public boolean onUnbind(Intent i) {
        android.os.Process.killProcess(android.os.Process.myPid());
        return false;
    }
    private void notifyUi(int code, String text) {
        try {
            Message msg = Message.obtain(null, code);
            msg.getData().putString("text", text);
            msg.getData().putString("id", id);
            receiver.send(msg);
        } catch (RemoteException ignored) {
        }
    }
    private String reply() {
        return new String(answer.toByteArray(), StandardCharsets.UTF_8).trim();
    }
    private void piece(byte[] b) {
        answer.write(b, 0, b.length);
        long now = SystemClock.uptimeMillis();
        if (now - last >= 80) {
            String text = reply();
            if (!text.endsWith("\uFFFD")) {
                notifyUi(2, text);
                last = now;
            }
        }
    }
    private void prefill(int done, int total) {
        if (done == total)
            notifyUi(1, "返答を生成中");
        else
            notifyUi(1, total > 128 ? "入力を処理中　" + done + " / " + total : "入力を処理中");
    }
    private void progress(int done, int total) {
        if (total <= 0) return;
        // Sampling finishes before the VAE decodes and the PNG is saved.
        String stage = done >= total ? "画像を仕上げ中" : "画像を生成中";
        notifyUi(1, stage + "　" + done + " / " + total);
    }
    private File model(String modelId) throws IOException {
        File file = new File(getFilesDir(), modelId + ".model");
        if (modelId.equals("qwen") && file.length() != 396705472L) {
            notifyUi(1, "内蔵モデルを展開中");
            if (getFilesDir().getUsableSpace() + new File(getFilesDir(), "qwen.tmp").length()
                < 410000000L)
                throw new IOException();
            File tmp = new File(getFilesDir(), "qwen.tmp");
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
            }
            if (tmp.length() != 396705472L || !tmp.renameTo(file))
                throw new IOException();
        }
        return file;
    }
    private void runJob(String raw) {
        try {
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
            if (job.getBoolean("image")) {
                if (!"stable-diffusion.cpp".equals(job.optString("imageBackend"))) {
                    notifyUi(5, "この画像生成エンジンは利用できません。");
                    return;
                }
                System.loadLibrary("nagi_sd");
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
                    bindings[2*i] = part.getString("option");
                    bindings[2*i+1] = component.getPath();
                }
                byte[] pixels = image(bindings, messages[0],
                    options.getString("negative").getBytes(StandardCharsets.UTF_8), width, height,
                    options.getInt("steps"), options.getInt("seed"), options.getInt("clipSkip"),
                    (float) options.getDouble("cfg"),
                    options.getString("sampler").getBytes(StandardCharsets.UTF_8),
                    options.getString("schedule").getBytes(StandardCharsets.UTF_8), paths, weights);
                if (pixels == null || pixels.length != width * height * 3) {
                    notifyUi(
                        5, paths.length > 0 ? "LoRAと画像モデルの組み合わせを確認してください。LoRAをオフにして再試行できます。"
                        : job.optString("imageFormat") + "で画像を生成できません。ファイルの組み合わせと空きメモリをご確認ください。");
                    return;
                }
                int[] colors = new int[width * height];
                for (int i = 0, j = 0; i < colors.length; i++)
                    colors[i] = 0xff000000 | ((pixels[j++] & 255) << 16) | ((pixels[j++] & 255) << 8)
                        | (pixels[j++] & 255);
                Bitmap bitmap = Bitmap.createBitmap(colors, width, height, Bitmap.Config.ARGB_8888);
                try (FileOutputStream out = openFileOutput(id + ".img", MODE_PRIVATE)) {
                    if (!bitmap.compress(Bitmap.CompressFormat.PNG, 100, out))
                        throw new IOException();
                }
                notifyUi(3, "");
            } else {
                System.loadLibrary("nagi_llama");
                int code = chat(file.getPath(), messages, job.getInt("budget"), paths, weights);
                if (code == 1)
                    notifyUi(5, "このGGUFを開けません。対応形式やファイルの破損をご確認ください。");
                else if (code == 2)
                    notifyUi(5, "入力が長すぎます。メッセージを短くしてください。");
                else if (code == 5)
                    notifyUi(5, "LoRAを適用できません。ベースモデルに対応したGGUF形式のLoRAを選んでください。");
                else if (code == 3 || reply().isEmpty())
                    notifyUi(5, "返答を生成できません。軽いモデルや短い質問をお試しください。");
                else
                    notifyUi(code == 4 ? 4 : 3, reply());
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
