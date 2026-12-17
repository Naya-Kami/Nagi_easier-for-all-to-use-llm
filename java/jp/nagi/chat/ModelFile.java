package jp.nagi.chat;

import java.io.*;
import java.nio.ByteBuffer;
import java.nio.ByteOrder;
import java.nio.charset.StandardCharsets;
import java.util.Locale;

// Inspect a bounded header. The inference process does the definitive tensor
// and base-model compatibility checks, away from the UI.
final class ModelFile {
    static String validate(File file, boolean image, boolean lora) throws IOException {
        final String bad = "モデルの形式またはファイルサイズが正しくありません。";
        long size = file.length();
        if (size < (lora ? 32 : 1024*1024)) return bad;
        boolean adapter;
        try (RandomAccessFile in = new RandomAccessFile(file, "r")) {
            byte[] first = new byte[9];
            in.readFully(first);
            ByteBuffer header = ByteBuffer.wrap(first).order(ByteOrder.LITTLE_ENDIAN);
            if (image) {
                long len = header.getLong(0);
                if (len < 3 || len >= size - 8 || len > 16L*1024*1024 || first[8] != '{')
                    return bad;
                in.seek(8);
                byte[] bytes = new byte[(int) len];
                in.readFully(bytes);
                String text = new String(bytes, StandardCharsets.UTF_8).toLowerCase(Locale.ROOT);
                if (!text.trim().endsWith("}") || !text.contains("\"data_offsets\"")) return bad;
                boolean a = text.contains(".lora_down.weight\"") || text.contains(".lora_a.weight\"")
                    || text.contains(".lora.down.weight\"") || text.contains(".lora_linear_layer.down.weight\"");
                boolean b = text.contains(".lora_up.weight\"") || text.contains(".lora_b.weight\"")
                    || text.contains(".lora.up.weight\"") || text.contains(".lora_linear_layer.up.weight\"");
                if (a != b) return "LoRAの重みが不足しています。";
                adapter = a && b;
                if (adapter && (text.contains("\"lora_te2_") || text.contains("\"lora_te1_")
                    || text.contains("\"sdxl_") || text.contains("\"sdxl-") || text.contains("\"stable-diffusion-xl-")))
                    return "SDXL用のLoRAです。SD 1.5用を選んでください。";
            } else {
                int version = header.getInt(4);
                if (header.getInt(0) != 0x46554747 || (version != 2 && version != 3)) return bad;
                in.seek(0);
                byte[] bytes = new byte[(int) Math.min(1024*1024, size)];
                in.readFully(bytes);
                // GGUF string metadata is little-endian and length-prefixed.
                String data = new String(bytes, StandardCharsets.ISO_8859_1);
                if (!lora && (data.contains(field("general.architecture","clip"))
                    || data.contains(field("general.type","projector"))))
                    return "画像認識用の補助ファイルです。会話モデル本体を選んでください。";
                if (!lora && data.contains("split.count\u0002\u0000\u0000\u0000")
                    && !data.contains("split.count\u0002\u0000\u0000\u0000\u0001\u0000"))
                    return "分割GGUFです。結合済みの単体ファイルを選んでください。";
                adapter = data.contains(field("general.type","adapter"))
                    && data.contains(field("adapter.type","lora"));
            }
        }
        if (adapter == lora) return null;
        if (adapter) return "LoRAファイルです。「LoRA」から追加してください。";
        return image ? "SD 1.5用LoRAの .safetensors を選んでください。"
                     : "チャット用のLoRAアダプター（.gguf）を選んでください。";
    }
    static boolean isFourB(File file) throws IOException {
        try (RandomAccessFile input = new RandomAccessFile(file, "r")) {
            byte[] bytes = new byte[(int)Math.min(input.length(), 1024*1024)];
            input.readFully(bytes);
            String data = new String(bytes, StandardCharsets.ISO_8859_1);
            return data.contains(field("general.architecture","qwen35"))
                && (data.contains(field("general.size_label","4B"))
                    || data.contains("qwen35.embedding_length\004\000\000\000\000\012\000\000"));
        }
    }
    private static String field(String name, String value) {
        byte[] bytes = ByteBuffer.allocate(20+name.length()+value.length()).order(ByteOrder.LITTLE_ENDIAN)
            .putLong(name.length()).put(name.getBytes(StandardCharsets.US_ASCII)).putInt(8)
            .putLong(value.length()).put(value.getBytes(StandardCharsets.US_ASCII)).array();
        return new String(bytes, StandardCharsets.ISO_8859_1);
    }
}
