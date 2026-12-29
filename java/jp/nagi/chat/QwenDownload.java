package jp.nagi.chat;

import java.io.*;
import java.net.URL;
import java.security.MessageDigest;
import java.util.Locale;
import javax.net.ssl.HttpsURLConnection;

// Only the pinned model is fetched. The UI cannot specify a URL or a target path.
final class QwenDownload {
    static final String SOURCE = "https://huggingface.co/unsloth/Qwen3.5-4B-GGUF/resolve/"
        + "e87f176479d0855a907a41277aca2f8ee7a09523/Qwen3.5-4B-Q4_K_M.gguf";
    static final long BYTES = 2_740_937_888L;
    static final String SHA256 = "00fe7986ff5f6b463e62455821146049db6f9313603938a70800d1fb69ef11a4";
    static File partial(File dir) {
        return new File(dir, "qwen35-" + SHA256.substring(0, 16) + ".part");
    }
    static void discard(File file) throws IOException {
        if (file.exists() && !file.delete())
            throw new Transfer.Problem("一時ファイルを削除できませんでした。");
    }
    interface Connection { HttpsURLConnection open(URL url) throws IOException; }

    static void fetch(File part, Transfer transfer) throws Exception {
        receive(part, transfer, BYTES, SHA256, url -> (HttpsURLConnection)url.openConnection());
    }

    static void receive(File part, Transfer transfer, long total, String expected, Connection source)
            throws Exception {
        receive(SOURCE, part, transfer, total, expected, source);
    }

    static void receive(String sourceUrl, File part, Transfer transfer, long total, String expected,
            Connection source) throws Exception {
        if (part.length() > total) discard(part);
        long offset = part.length();
        Transfer.checkSpace(part.getParentFile().getUsableSpace(), total - offset);
        // The digest also covers bytes saved before an interruption. A complete
        // file left by process death needs only verification, no network.
        if (offset < total) download(sourceUrl, part, transfer, offset, total, source);
        if (part.length() != total) throw new EOFException();
        if (!verifySha256(part, total, expected, transfer)) {
            discard(part);
            throw new Transfer.Problem("ファイルが破損していたため削除しました。もう一度取得してください。");
        }
    }

    static boolean verifySha256(File file, long total, String expected, Transfer transfer) throws Exception {
        MessageDigest digest = MessageDigest.getInstance("SHA-256");
        byte[] bytes = new byte[Transfer.BLOCK];
        long done = 0, next = 0;
        try (FileInputStream in = new FileInputStream(file)) {
            int count;
            while ((count = in.read(bytes)) != -1) {
                transfer.check();
                if (done >= next) {
                    transfer.update(done, total, true);
                    next = done + 16 * 1024 * 1024;
                }
                digest.update(bytes, 0, count);
                done += count;
            }
        }
        transfer.update(done, total, true);
        String hash = String.format(Locale.ROOT, "%064x", new java.math.BigInteger(1, digest.digest()));
        return expected.equals(hash);
    }

    private static void download(String sourceUrl, File part, Transfer transfer, long offset, long total,
            Connection source) throws IOException {
        URL url = new URL(sourceUrl);
        for (int hop = 0; hop < 6; hop++) {
            transfer.check();
            HttpsURLConnection conn = source.open(url);
            conn.setConnectTimeout(15000);
            conn.setReadTimeout(30000);
            conn.setInstanceFollowRedirects(false);
            conn.setRequestProperty("Accept-Encoding", "identity");
            if (offset > 0) conn.setRequestProperty("Range", "bytes=" + offset + "-");
            try {
                transfer.track(conn::disconnect);
                int code = conn.getResponseCode();
                if (code == 301 || code == 302 || code == 303 || code == 307 || code == 308) {
                    String location = conn.getHeaderField("Location");
                    if (location == null) throw new IOException();
                    url = new URL(url, location);
                    String host = url.getHost().toLowerCase(Locale.ROOT);
                    if (!url.getProtocol().equals("https") || url.getUserInfo() != null
                        || !(host.equals("huggingface.co") || host.endsWith(".huggingface.co")
                            || host.endsWith(".hf.co") || host.equals("hf.co")))
                        throw new Transfer.Problem("配布先を確認できませんでした。");
                    continue;
                }
                if (code == 206) {
                    String range = "bytes " + offset + "-" + (total - 1) + "/" + total;
                    if (!range.equals(conn.getHeaderField("Content-Range")))
                        throw new Transfer.Problem("再開位置が一致しません。取得済みのデータは保持しています。");
                } else if ((code == 200 || code == 416) && offset > 0) {
                    // Never append an entire file or silently re-download gigabytes.
                    throw new Transfer.Problem("配布元が再開に対応できません。一時データを削除すると最初から取得できます。");
                } else if (code != 200) {
                    throw new Transfer.Problem("配布元に接続できませんでした（HTTP " + code + "）。時間をおいて再試行してください。");
                }
                long length = conn.getContentLengthLong();
                if (length >= 0 && length != total - offset)
                    throw new Transfer.Problem("配布ファイルのサイズが一致しません。");
                try (InputStream in = conn.getInputStream()) {
                    transfer.copy(in, part, offset, total);
                }
                return;
            } finally {
                transfer.release();
                conn.disconnect();
            }
        }
        throw new IOException();
    }
}
