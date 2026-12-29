package jp.nagi.chat;

import java.io.*;
import java.nio.charset.StandardCharsets;

// Walk the metadata instead of searching the first megabyte. Token arrays can
// precede split.count or adapter.type and can contain metadata-looking text.
final class GgufHeader {
    private static final long MAX_HEADER = 128L << 20;
    private static final int[] WIDTHS = {1, 1, 2, 2, 4, 4, 4, 1, 0, 0, 8, 8, 8};
    // GGML type traits (0..=44), bytes per encoded block. 0 = obsolete.
    private static final int[] BLOCK_BYTES = {
        4,2,18,20,0,0,22,24,34,36,84,110,144,176,210,292,66,74,98,50,18,110,
        82,136,1,2,4,8,8,56,2,0,0,0,54,66,0,0,0,17,36,18,18,1,1
    };
    private static final int[] BLOCK_SIZES = {
        1,1,32,32,0,0,32,32,32,32,256,256,256,256,256,256,256,256,256,256,32,
        256,256,256,1,1,1,1,1,256,1,0,0,0,256,256,0,0,0,32,64,128,64,1,1
    };

    private final DataInputStream in;
    private final long length;
    private long position;
    private String arch = "", kind = "", adapter = "", label = "";
    private int width, layers, alignment = 32;
    private boolean split;

    private GgufHeader(DataInputStream in, long length) {
        this.in = in;
        this.length = length;
    }
    static boolean inspect(File file, boolean lora) throws IOException {
        try (DataInputStream in = new DataInputStream(
                new BufferedInputStream(new FileInputStream(file), 64 * 1024))) {
            return new GgufHeader(in, file.length()).read(lora);
        } catch (EOFException | ArithmeticException e) {
            throw new Transfer.Problem("GGUFのデータが不足しているか、形式が正しくありません。");
        }
    }
    private void advance(long bytes) throws EOFException {
        if (bytes < 0 || bytes > Math.min(length, MAX_HEADER) - position) throw new EOFException();
        position += bytes;
    }
    private int number() throws IOException {
        advance(4);
        return Integer.reverseBytes(in.readInt());
    }
    private long count() throws IOException {
        advance(8);
        long value = Long.reverseBytes(in.readLong());
        if (value < 0) throw new EOFException();
        return value;
    }
    private String text() throws IOException {
        long n = count();
        if (n > 65535) throw new EOFException();
        advance(n);
        byte[] bytes = new byte[(int)n];
        in.readFully(bytes);
        return new String(bytes, StandardCharsets.UTF_8);
    }
    private void skip(long n) throws IOException {
        advance(n);
        long rem = n;
        byte[] discard = null;
        while (rem > 0) {
            long skipped = in.skip(rem);
            if (skipped > 0) {
                rem -= skipped;
                continue;
            }
            if (discard == null) discard = new byte[4096];
            int got = in.read(discard, 0, (int) Math.min(rem, discard.length));
            if (got < 0) throw new EOFException();
            rem -= got;
        }
    }
    private void ignore(int type, long n, int depth) throws IOException {
        if (type < 0 || type >= WIDTHS.length || depth > 4) throw new EOFException();
        if (WIDTHS[type] > 0) {
            skip(Math.multiplyExact(n, WIDTHS[type]));
        } else {
            if (n > 4_000_000) throw new EOFException();
            for (long i = 0; i < n; i++) {
                if (type == 8) skip(count());
                else ignore(number(), count(), depth + 1);
            }
        }
    }
    private void metadata() throws IOException {
        String key = text();
        int type = number();
        if (type == 8) {
            switch (key) {
                case "general.architecture": arch = text(); return;
                case "general.type": kind = text(); return;
                case "general.size_label": label = text(); return;
                case "adapter.type": adapter = text(); return;
            }
        }
        if ("split.count".equals(key)) {
            long parts;
            if (type == 0) {
                advance(1);
                parts = in.readUnsignedByte();
            } else if (type == 2) {
                advance(2);
                parts = Short.reverseBytes(in.readShort()) & 65535;
            } else if (type == 4) {
                parts = Integer.toUnsignedLong(number());
            } else if (type == 5) {
                int v = number();
                if (v < 0) throw new EOFException();
                parts = v;
            } else if (type == 10) {
                parts = count();
            } else {
                throw new EOFException();
            }
            split |= parts > 1;
            return;
        }
        if (type == 4) {
            switch (key) {
                case "general.alignment": alignment = number(); return;
                case "qwen35.embedding_length": width = number(); return;
                case "qwen35.block_count": layers = number(); return;
            }
        }
        ignore(type, 1, 0);
    }
    private long tensorEnd(long previous) throws IOException {
        long nameSize = count();
        if (nameSize == 0 || nameSize >= 64) throw new EOFException();
        skip(nameSize);
        int dims = number();
        if (dims < 1 || dims > 4) throw new EOFException();
        long row = count(), elements = row;
        for (int i = 1; i < dims; i++) elements = Math.multiplyExact(elements, count());
        int type = number();
        long offset = count();
        if (type < 0 || (type != 143 && (type >= BLOCK_BYTES.length || BLOCK_BYTES[type] == 0)))
            throw new Transfer.Problem("この量子化形式には対応していません。別のGGUFを選んでください。");
        int block = type == 143 ? 128 : BLOCK_SIZES[type];
        int bytes = type == 143 ? 28 : BLOCK_BYTES[type];
        // gguf.cpp expects tensors in file order, each padded to the next
        // alignment boundary. An individually in-bounds overlap is invalid.
        long expected = Math.addExact(previous, alignment - 1) / alignment * alignment;
        if (row % block != 0 || elements == 0 || offset != expected) throw new EOFException();
        return Math.addExact(offset, Math.multiplyExact(elements / block, bytes));
    }
    private boolean read(boolean lora) throws IOException {
        if (number() != 0x46554747) throw new EOFException();
        int version = number();
        if (version != 2 && version != 3) throw new Transfer.Problem("GGUF v2 または v3 を選んでください。");
        long tensors = count(), fields = count();
        if (tensors > 1_000_000 || fields > 100_000) throw new EOFException();
        for (long i = 0; i < fields; i++) metadata();
        if (split) throw new Transfer.Problem("分割GGUFです。結合済みの単体ファイルを選んでください。");
        if (arch.equals("clip") || kind.equals("projector") || kind.equals("mmproj"))
            throw new Transfer.Problem("画像認識用の補助ファイルです。会話モデル本体を選んでください。");
        boolean isAdapter = kind.equals("adapter") && adapter.equals("lora");
        if (isAdapter && !lora) throw new Transfer.Problem("LoRAファイルです。「LoRA」から追加してください。");
        if (lora && !isAdapter) throw new Transfer.Problem("チャット用のLoRAアダプター（.gguf）を選んでください。");
        if (kind.equals("adapter") && !isAdapter) throw new Transfer.Problem("未対応のアダプターです。");
        if (arch.isEmpty() || tensors == 0 || alignment < 1 || alignment > 65536
                || (alignment & (alignment - 1)) != 0) throw new EOFException();
        long end = 0;
        for (long i = 0; i < tensors; i++) end = tensorEnd(end);
        long start = ((position + alignment - 1) / alignment) * alignment;
        if (end > length - start) throw new EOFException();
        return !lora && arch.equals("qwen35") && (label.equals("4B") || (width == 2560 && layers == 32));
    }
}
