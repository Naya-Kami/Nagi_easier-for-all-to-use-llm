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
            boolean a = text.contains(".lora_down.weight\"") || text.contains(".lora_a.weight\"")
                || text.contains(".lora.down.weight\"") || text.contains(".lora_linear_layer.down.weight\"");
            boolean b = text.contains(".lora_up.weight\"") || text.contains(".lora_b.weight\"")
                || text.contains(".lora.up.weight\"") || text.contains(".lora_linear_layer.up.weight\"");
            if (a != b) throw new Transfer.Problem("LoRAの重みが不足しています。");
            if (a && !lora) throw new Transfer.Problem("LoRAファイルです。「LoRA」から追加してください。");
            if (!a && lora) throw new Transfer.Problem("SD 1.5用LoRAの .safetensors を選んでください。");
            if (text.contains("\"lora_te2_") || text.contains("\"lora_te1_")
                || text.contains("\"sdxl_") || text.contains("\"sdxl-")
                || text.contains("\"stable-diffusion-xl-") || text.contains("\"conditioner.embedders.1.")
                || text.contains("\"model.diffusion_model.double_blocks.") || text.contains("\"lora_unet_double_blocks_"))
                throw new Transfer.Problem("SDXL・FLUXには未対応です。SD 1.5用を選んでください。");
            if (!lora && (size < 1024*1024 || !text.contains("first_stage_model.")
                    || !text.contains("cond_stage_model.") || !text.contains("diffusion_model.")))
                throw new Transfer.Problem("UNet・CLIP・VAEを含むSD 1.5の単体モデルを選んでください。");
        } catch (NumberFormatException e) {
            throw new Transfer.Problem(BAD);
        }
        return false;
    }
}
