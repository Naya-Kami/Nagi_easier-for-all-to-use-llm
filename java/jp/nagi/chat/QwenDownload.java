package jp.nagi.chat;

import java.io.*;
import java.net.URL;
import java.security.MessageDigest;
import java.util.function.BooleanSupplier;
import javax.net.ssl.HttpsURLConnection;

final class QwenDownload {
    static final String SOURCE = "https://huggingface.co/unsloth/Qwen3.5-4B-GGUF/resolve/main/Qwen3.5-4B-Q4_K_M.gguf";
    static final long LIMIT = 4000000000L;
    interface Progress { void update(long bytes, long total); }
    static final class Problem extends IOException {
        Problem(String msg) { super(msg); }
    }
    static void fetch(File part, BooleanSupplier stopped, Progress progress) throws Exception {
        URL url = new URL(SOURCE);
        String hash = null;
        for (int hop=0; hop<6; hop++) {
            if (stopped.getAsBoolean()) throw new InterruptedIOException();
            HttpsURLConnection conn = (HttpsURLConnection)url.openConnection();
            conn.setConnectTimeout(15000);
            conn.setReadTimeout(30000);
            conn.setInstanceFollowRedirects(false);
            conn.setRequestProperty("Accept-Encoding","identity");
            try {
                int code = conn.getResponseCode();
                if (hop == 0) {
                    String tag = conn.getHeaderField("X-Linked-Etag");
                    if (tag != null) hash = tag.replace("\"","");
                }
                if (code == 301 || code == 302 || code == 303 || code == 307 || code == 308) {
                    url = new URL(url,conn.getHeaderField("Location"));
                    if (!url.getProtocol().equals("https")) throw new IOException();
                    continue;
                }
                if (code != 200) throw new IOException();
                try (InputStream in = conn.getInputStream()) {
                    save(in, part, conn.getContentLengthLong(), hash, stopped, progress);
                }
                if (ModelFile.validate(part,false,false) != null || !ModelFile.isFourB(part))
                    throw new Problem("Qwen3.5 4B のファイルを確認できませんでした。");
                return;
            } finally { conn.disconnect(); }
        }
        throw new IOException();
    }
    static void save(InputStream in, File part, long total, String hash,
                     BooleanSupplier stopped, Progress progress) throws Exception {
        boolean check = hash != null && hash.matches("[a-fA-F0-9]{64}");
        if (total > LIMIT || (total <= 0 && !check)) throw new IOException();
        MessageDigest digest = MessageDigest.getInstance("SHA-256");
        long done = 0, next = 0;
        byte[] buffer = new byte[262144];
        try (FileOutputStream out = new FileOutputStream(part)) {
            for (int n; (n=in.read(buffer)) != -1;) {
                if (stopped.getAsBoolean()) throw new InterruptedIOException();
                if (done >= next) {
                    if (part.getParentFile().getUsableSpace() < Math.max(0,total-done)+64000000L)
                        throw new Problem("空き容量が不足しています。約3 GBを確保してください。");
                    progress.update(done,total);
                    next = done + 8388608;
                }
                done += n;
                if (done > LIMIT || (total > 0 && done > total)) throw new IOException();
                digest.update(buffer,0,n);
                out.write(buffer,0,n);
            }
        }
        if (total > 0 && done != total) throw new EOFException();
        if (check && !hash.equalsIgnoreCase(String.format("%064x",new java.math.BigInteger(1,digest.digest()))))
            throw new Problem("ファイルの検証に失敗しました。もう一度取得してください。");
    }
}
