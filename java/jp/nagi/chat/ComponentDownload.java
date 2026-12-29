package jp.nagi.chat;

import java.io.*;
import java.net.URL;
import javax.net.ssl.HttpsURLConnection;
import org.json.*;

// Fetches only presets defined in Rust's image_formats catalog.
// The UI supplies a preset id, never a URL, path, or expected hash.
final class ComponentDownload {
    private ComponentDownload() {}

    static File dir(File filesDir) {
        return new File(filesDir, "components");
    }

    private static String safeId(String id) throws IOException {
        if (id == null || !id.matches("[a-z0-9_]{1,40}"))
            throw new Transfer.Problem("この共有部品には対応していません。");
        return id;
    }

    static File file(File filesDir, String id) throws IOException {
        return new File(dir(filesDir), safeId(id) + ".safetensors");
    }

    static File partial(File filesDir, String id) throws IOException {
        return new File(dir(filesDir), safeId(id) + ".part");
    }

    static JSONObject findPreset(String catalogJson, String id) throws Exception {
        safeId(id);
        JSONArray list = new JSONArray(catalogJson);
        for (int i = 0; i < list.length(); i++) {
            JSONObject item = list.getJSONObject(i);
            if (id.equals(item.getString("id"))) return item;
        }
        throw new Transfer.Problem("この共有部品には対応していません。");
    }

    static void fetch(File filesDir, JSONObject preset, Transfer transfer) throws Exception {
        fetch(filesDir, preset, transfer, url -> (HttpsURLConnection) url.openConnection());
    }

    static void fetch(File filesDir, JSONObject preset, Transfer transfer,
            QwenDownload.Connection source) throws Exception {
        String id = safeId(preset.getString("id"));
        String url = preset.getString("url");
        long bytes = preset.getLong("bytes");
        String sha256 = preset.getString("sha256");
        if (!url.startsWith("https://huggingface.co/") || bytes <= 0 || !sha256.matches("[0-9a-f]{64}"))
            throw new Transfer.Problem("配布元を確認できませんでした。");
        File folder = dir(filesDir);
        if (!folder.isDirectory() && !folder.mkdirs())
            throw new Transfer.Problem("保存フォルダを作成できませんでした。");
        File target = file(filesDir, id);
        if (target.isFile() && target.length() == bytes) {
            if (QwenDownload.verifySha256(target, bytes, sha256, transfer)) {
                return;
            }
            if (!target.delete())
                throw new Transfer.Problem("破損した共有部品を削除できませんでした。");
        }
        File part = partial(filesDir, id);
        QwenDownload.receive(url, part, transfer, bytes, sha256, source);
        transfer.check();
        if (target.exists() && !target.delete())
            throw new Transfer.Problem("共有部品を保存できませんでした。");
        if (!part.renameTo(target))
            throw new Transfer.Problem("共有部品を保存できませんでした。");
    }
}
