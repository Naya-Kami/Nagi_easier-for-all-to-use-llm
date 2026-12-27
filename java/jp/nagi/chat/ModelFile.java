package jp.nagi.chat;

import java.io.*;
import java.nio.charset.StandardCharsets;
import java.util.Locale;
import java.util.regex.Matcher;
import java.util.regex.Pattern;

// Inspect a bounded header. The inference process does the definitive tensor
// and base-model compatibility checks, away from the UI.
final class ModelFile {
    private static final Pattern OFFSETS = Pattern.compile(
        "\"data_offsets\"\\s*:\\s*\\[\\s*(\\d+)\\s*,\\s*(\\d+)\\s*\\]");
    private static final Pattern TENSOR_KEY = Pattern.compile("\"([^\"]+)\"\\s*:\\s*\\{");
    private static final String BAD = "モデルの形式またはファイルサイズが正しくありません。";

    // Returns true only for a Qwen3.5 4B base model.
    static boolean inspect(File file, boolean image, boolean lora) throws IOException {
        long size = file.length();
        if (!image) return GgufHeader.inspect(file, lora);
        if (size < 32) throw new Transfer.Problem(BAD);
        try (DataInputStream in = new DataInputStream(new FileInputStream(file))) {
            long len = Long.reverseBytes(in.readLong());
            if (len < 3 || len >= size - 8 || len > 16L*1024*1024) throw new Transfer.Problem(BAD);
            byte[] bytes = new byte[(int)len];
            in.readFully(bytes);
            String text = new String(bytes, StandardCharsets.UTF_8).toLowerCase(Locale.ROOT);
            if (!text.startsWith("{") || !text.trim().endsWith("}")) throw new Transfer.Problem(BAD);
            long max = 0;
            Matcher offsets = OFFSETS.matcher(text);
            while (offsets.find()) {
                long start = Long.parseLong(offsets.group(1)), end = Long.parseLong(offsets.group(2));
                if (end < start) throw new Transfer.Problem(BAD);
                max = Math.max(max, end);
            }
            if (max != size - len - 8) throw new Transfer.Problem("画像モデルのファイルが不完全です。");
            boolean a = false, b = false;
            boolean hadaA = false, hadaB = false;
            boolean lokr1 = false, lokr1a = false, lokr1b = false;
            boolean lokr2 = false, lokr2a = false, lokr2b = false;
            boolean diff = false;
            Matcher keys = TENSOR_KEY.matcher(text);
            while (keys.find()) {
                String k = keys.group(1);
                if ("__metadata__".equals(k)) continue;
                if (k.endsWith(".lora_down.weight") || k.endsWith(".lora_a.weight")
                        || k.endsWith(".lora_a.default.weight") || k.endsWith(".lora_a")
                        || k.endsWith(".lora.down.weight") || k.endsWith("_lora.down.weight")
                        || k.endsWith(".lora_linear_layer.down.weight")) a = true;
                else if (k.endsWith(".lora_up.weight") || k.endsWith(".lora_b.weight")
                        || k.endsWith(".lora_b.default.weight") || k.endsWith(".lora_b")
                        || k.endsWith(".lora.up.weight") || k.endsWith("_lora.up.weight")
                        || k.endsWith(".lora_linear_layer.up.weight")) b = true;
                else if (k.endsWith(".hada_w1_a") || k.endsWith(".hada_w2_a")) hadaA = true;
                else if (k.endsWith(".hada_w1_b") || k.endsWith(".hada_w2_b")) hadaB = true;
                else if (k.endsWith(".lokr_w1")) lokr1 = true;
                else if (k.endsWith(".lokr_w1_a")) lokr1a = true;
                else if (k.endsWith(".lokr_w1_b")) lokr1b = true;
                else if (k.endsWith(".lokr_w2")) lokr2 = true;
                else if (k.endsWith(".lokr_w2_a")) lokr2a = true;
                else if (k.endsWith(".lokr_w2_b")) lokr2b = true;
                else if (k.endsWith(".diff")) diff = true;
            }
            boolean hasLokr1 = lokr1 || (lokr1a && lokr1b);
            boolean hasLokr2 = lokr2 || (lokr2a && lokr2b);
            if (a != b || hadaA != hadaB || lokr1a != lokr1b || lokr2a != lokr2b || hasLokr1 != hasLokr2)
                throw new Transfer.Problem("LoRAの重みが不足しています。");
            boolean isLora = a || hadaA || hasLokr1 || diff;
            if (isLora && !lora) throw new Transfer.Problem("LoRAファイルです。「LoRA」から追加してください。");
            if (!isLora && lora) throw new Transfer.Problem("画像用LoRAの .safetensors を選んでください。");
            if (!lora && (size < 1024*1024 || !text.contains("first_stage_model.")
                    || !(text.contains("cond_stage_model.") || text.contains("conditioner.embedders.")
                        || text.contains("text_encoders."))
                    || !text.contains("diffusion_model.")))
                throw new Transfer.Problem("UNet・CLIP・VAEを含む画像モデルの単体ファイルを選んでください。");
        } catch (NumberFormatException e) {
            throw new Transfer.Problem(BAD);
        }
        return false;
    }
}
