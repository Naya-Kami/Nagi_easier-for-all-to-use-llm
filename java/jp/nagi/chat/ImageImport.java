package jp.nagi.chat;

import android.content.ContentResolver;
import android.net.Uri;
import java.io.*;
import java.util.*;
import org.json.*;

// All operations run on the same disk executor as the index. Only short-lived
// selection tokens cross the WebView bridge, never arbitrary filesystem paths.
final class ImageImport {
    interface Core { String call(JSONObject request); }
    private final File dir;
    private final ContentResolver resolver;
    private final Core core;
    private final Map<String, Selection> chosen = Collections.synchronizedMap(new HashMap<>());

    private static final class Selection {
        final Uri uri;
        final File localFile;
        final String token = UUID.randomUUID().toString();
        final String name;
        final Set<String> matches = new HashSet<>();
        final String variant;
        final String prediction;
        final JSONObject issues;
        final long size;
        final int pad;
        final boolean gguf;
        final boolean knownSize;

        Selection(Uri uri, File localFile, String name, JSONObject probe, int pad, boolean gguf, boolean knownSize) throws JSONException {
            this.uri = uri;
            this.localFile = localFile;
            this.name = name;
            size = probe.getLong("size");
            this.pad = pad;
            this.gguf = gguf;
            this.knownSize = knownSize;
            variant = probe.optString("variant");
            prediction = probe.optString("prediction");
            JSONArray list = probe.optJSONArray("matches");
            if (list != null) {
                for (int i = 0; i < list.length(); i++) {
                    JSONObject entry = list.getJSONObject(i);
                    String f = entry.optString("format");
                    String r = entry.optString("role");
                    if (!f.isEmpty() && !r.isEmpty()) matches.add(f + ":" + r);
                }
            }
            String format = probe.optString("format");
            String role = probe.optString("role");
            if (matches.isEmpty() && !format.isEmpty() && !role.isEmpty())
                matches.add(format + ":" + role);
            issues = probe.optJSONObject("issues");
        }
    }

    ImageImport(File dir, ContentResolver resolver, Core core) {
        this.dir = dir;
        this.resolver = resolver;
        this.core = core;
    }

    void select(String slot, Uri uri, String name, long length, boolean flexible, JSONObject result) throws Exception {
        if (!slot.matches("[a-z]{1,16}")) throw new IOException();
        byte[] header;
        try (InputStream raw = resolver.openInputStream(uri)) {
            if (raw == null) throw new Transfer.Problem("ファイルを開けません。");
            header = ImageHeader.read(new BufferedInputStream(raw, 65536), length);
        }
        JSONObject probe = new JSONObject(Main.probeImageFor(header, length, flexible));
        if (probe.has("failure")) throw new Transfer.Problem(probe.getString("failure"));
        boolean gguf = ImageHeader.isGguf(header);
        Selection item = new Selection(uri, null, name, probe, ImageHeader.pad(header), gguf, !gguf || length >= 0);
        result.put("size", item.size).put("pad", item.pad).put("probe", probe).put("token", item.token);
        chosen.put(slot, item);
    }

    void selectLocal(String slot, File file, String name, String componentId, JSONObject result)
            throws Exception {
        if (!slot.matches("[a-z]{1,16}")) throw new IOException();
        if (!file.isFile()) throw new Transfer.Problem("共有部品がまだダウンロードされていません。");
        long length = file.length();
        byte[] header;
        try (InputStream raw = new FileInputStream(file)) {
            header = ImageHeader.read(new BufferedInputStream(raw, 65536), length);
        }
        JSONObject probe = new JSONObject(Main.probeImageFor(header, length, false));
        if (probe.has("failure")) throw new Transfer.Problem(probe.getString("failure"));
        boolean gguf = ImageHeader.isGguf(header);
        Selection item = new Selection(null, file, name, probe, ImageHeader.pad(header), gguf, true);
        result.put("file", name).put("size", item.size).put("pad", item.pad).put("probe", probe)
            .put("token", item.token).put("componentId", componentId);
        chosen.put(slot, item);
    }

    String install(Transfer task, JSONObject request, String id) throws Exception {
        JSONArray catalog = new JSONArray(core.call(new JSONObject().put("op", "imageCatalog")));
        String kind = request.getString("imageFormat");
        JSONObject formatObj = null;
        for (int i = 0; i < catalog.length(); i++) {
            JSONObject f = catalog.getJSONObject(i);
            if (kind.equals(f.getString("id"))) formatObj = f;
        }
        if (formatObj == null) throw new Transfer.Problem("画像の方式を選んでください。");
        boolean flexible = formatObj.optBoolean("flexible", false);
        JSONArray parts = formatObj.getJSONArray("parts");
        JSONObject meta = new JSONObject();
        JSONObject tokens = request.optJSONObject("tokens");
        long total = 0;
        long copyBytes = 0;
        List<JSONObject> activeParts = new ArrayList<>();
        List<File> targets = new ArrayList<>();
        for (int i = 0; i < parts.length(); i++) {
            JSONObject part = parts.getJSONObject(i);
            String slot = part.getString("role");
            boolean optional = part.optBoolean("optional", false);
            String tok = tokens == null ? "" : tokens.optString(slot);
            if (optional && tok.isEmpty()) continue;
            Selection item = chosen.get(slot);
            if (item == null || !item.token.equals(tok))
                throw new Transfer.Problem(part.getString("title") + "を選択してください。");
            if (!flexible) {
                if (!item.matches.isEmpty() && !item.matches.contains(kind + ":" + slot))
                    throw new Transfer.Problem(part.getString("title") + "のファイルが一致しません。");
                if (item.issues != null && item.issues.has(kind))
                    throw new Transfer.Problem(item.issues.getString(kind));
                if (item.matches.isEmpty() && !"base".equals(slot))
                    throw new Transfer.Problem(part.getString("title") + "の構成を確認できません。");
            } else if (item.issues != null && item.issues.has(kind)) {
                throw new Transfer.Problem(item.issues.getString(kind));
            }
            long alignedSize = Math.addExact(item.size, item.pad);
            meta.put(slot, new JSONObject().put("fileName", item.name).put("size", alignedSize));
            total = Math.addExact(total, alignedSize);
            if (item.localFile == null || item.pad > 0) copyBytes = Math.addExact(copyBytes, alignedSize);
            activeParts.add(part);
            targets.add(new File(dir, id + part.getString("suffix")));
        }
        if ("flux2klein".equals(kind)) {
            Selection base = chosen.get("base");
            Selection enc = chosen.get("encoder");
            if (base != null && enc != null && !base.variant.isEmpty() && !enc.variant.isEmpty()
                    && !base.variant.equals(enc.variant)) {
                throw new Transfer.Problem("9b".equals(base.variant)
                    ? "FLUX.2 Klein 9B本体にはQwen3 8Bエンコーダが必要です。qwen_3_8b.safetensors 等を選んでください。"
                    : "FLUX.2 Klein 4B本体にはQwen3 4Bエンコーダが必要です。qwen_3_4b.safetensors を選んでください。");
            }
        }
        Transfer.checkSpace(dir.getUsableSpace(), copyBytes);
        long copied = 0;
        long actualTotal = 0;
        // The index is committed only after every role has been copied and the
        // on-disk headers have passed Rust validation. A marker lets us recover
        // from process death even between the final rename and index commit.
        File marker = new File(dir, id + ".adding");
        if (!marker.createNewFile()) throw new IOException();
        boolean keep = false;
        try {
            for (int i = 0; i < activeParts.size(); i++) {
                task.check();
                JSONObject part = activeParts.get(i);
                String slot = part.getString("role");
                Selection item = chosen.get(slot);
                long alignedSize = Math.addExact(item.size, item.pad);
                task.batch(copied, total);
                if (item.localFile != null && item.pad == 0) {
                    boolean linked = false;
                    try {
                        android.system.Os.link(item.localFile.getPath(), targets.get(i).getPath());
                        linked = true;
                        copied += alignedSize;
                        actualTotal = Math.addExact(actualTotal, alignedSize);
                        task.update(alignedSize, total, false);
                    } catch (Throwable ignored) {
                        if (targets.get(i).exists()) targets.get(i).delete();
                    }
                    if (linked) continue;
                    Transfer.checkSpace(dir.getUsableSpace(), alignedSize);
                }
                try (InputStream in = item.localFile != null
                        ? new FileInputStream(item.localFile)
                        : resolver.openInputStream(item.uri)) {
                    long written = item.gguf
                        ? task.copy(in, targets.get(i), 0, item.knownSize ? item.size : -1)
                        : task.copySafetensors(in, targets.get(i), item.size, item.pad);
                    if (!item.knownSize && written < item.size) throw new EOFException();
                    copied += written;
                    actualTotal = Math.addExact(actualTotal, written);
                    if (!item.knownSize) {
                        meta.put(slot, new JSONObject().put("fileName", item.name).put("size", written));
                    }
                } catch (Transfer.Problem e) {
                    throw e;
                } catch (IOException e) {
                    String title = part.getString("title") + "（" + item.name + "）";
                    if (e instanceof EOFException)
                        throw new Transfer.Problem(title + "が途中で切れています。ファイルを再取得してください。");
                    throw new Transfer.Problem(title + "のコピーに失敗しました。端末内のファイルと空き容量をご確認ください。");
                }
            }
            task.check();
            JSONObject data = new JSONObject().put("op","register").put("id",id).put("type","image")
                .put("imageFormat",kind).put("files",meta).put("fileName",chosen.get("base").name)
                .put("name",request.getString("name")).put("size",actualTotal)
                .put("newChat",request.optBoolean("newChat"));
            String prediction = chosen.get("base").prediction;
            if ("v".equals(prediction) || "edm_v".equals(prediction))
                data.put("prediction", prediction);
            String state = core.call(data);
            keep = !new JSONObject(state).has("failure");
            if (keep) chosen.clear();
            return state;
        } finally {
            boolean cleaned = true;
            if (!keep) for (File f : targets) {
                if (f.exists() && !f.delete()) cleaned = false;
            }
            if (cleaned) marker.delete();
        }
    }

    void recover() {
        File[] markers = dir.listFiles((d,name) -> name.matches("[a-f0-9-]{36}\\.adding"));
        if (markers == null || markers.length == 0) return;
        try {
            JSONArray models = new JSONObject(core.call(new JSONObject().put("op","storage")))
                .getJSONArray("models");
            Set<String> saved = new HashSet<>();
            for (int i=0; i<models.length(); i++) saved.add(models.getJSONObject(i).getString("id"));
            for (File marker : markers) {
                String id = marker.getName().substring(0,36);
                if (!saved.contains(id)) {
                    File[] files = dir.listFiles((d,name) -> name.matches(id + "\\.model(\\.[a-z]+)?"));
                    if (files == null) continue;
                    boolean ok = true;
                    for (File f : files) if (!f.delete()) ok = false;
                    if (!ok) continue;
                }
                marker.delete();
            }
        } catch (JSONException ignored) {
            // Never remove files if the registration index itself is unreadable.
        }
    }
}
