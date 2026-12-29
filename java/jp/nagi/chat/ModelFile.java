package jp.nagi.chat;

import java.io.*;
import java.nio.charset.StandardCharsets;
import java.util.Locale;

// Inspect a bounded header. The inference process does the definitive tensor
// and base-model compatibility checks, away from the UI.
final class ModelFile {
    private static final String BAD = "モデルの形式またはファイルサイズが正しくありません。";

    // Returns true only for a Qwen3.5 4B base model.
    static boolean inspect(File file, boolean image, boolean lora) throws IOException {
        long size = file.length();
        if (!image) return GgufHeader.inspect(file, lora);
        if (size < 32) throw new Transfer.Problem(BAD);
        try (DataInputStream in = new DataInputStream(new FileInputStream(file))) {
            long len = Long.reverseBytes(in.readLong());
            if (len < 3 || len >= size - 8 || len > 16L * 1024 * 1024) throw new Transfer.Problem(BAD);
            byte[] bytes = new byte[(int) len];
            in.readFully(bytes);
            String text = new String(bytes, StandardCharsets.UTF_8);
            HeaderParser parser = new HeaderParser(text);
            parser.parse();
            if (parser.tensorCount == 0) throw new Transfer.Problem(BAD);
            if (parser.maxOffset != size - len - 8)
                throw new Transfer.Problem("画像モデルのファイルが不完全です。");
            boolean hasLokr1 = parser.lokr1 || (parser.lokr1a && parser.lokr1b);
            boolean hasLokr2 = parser.lokr2 || (parser.lokr2a && parser.lokr2b);
            if (parser.a != parser.b || parser.hadaA != parser.hadaB
                    || parser.lokr1a != parser.lokr1b || parser.lokr2a != parser.lokr2b
                    || hasLokr1 != hasLokr2)
                throw new Transfer.Problem("LoRAの重みが不足しています。");
            boolean isLora = parser.a || parser.hadaA || hasLokr1 || parser.diff;
            if (isLora && !lora) throw new Transfer.Problem("LoRAファイルです。「LoRA」から追加してください。");
            if (!isLora && lora) throw new Transfer.Problem("画像用LoRAの .safetensors を選んでください。");
            if (!lora && (size < 1024 * 1024 || !parser.hasVae || !parser.hasCond || !parser.hasDiff))
                throw new Transfer.Problem("UNet・CLIP・VAEを含む画像モデルの単体ファイルを選んでください。");
        } catch (NumberFormatException e) {
            throw new Transfer.Problem(BAD);
        }
        return false;
    }

    // Minimal, zero-dependency JSON parser for Safetensors headers so __metadata__
    // can never spoof tensor keys or data_offsets.
    private static final class HeaderParser {
        private static final int MAX_DEPTH = 32;
        private final String s;
        private final int n;
        private int pos;
        long maxOffset;
        int tensorCount;
        boolean a, b;
        boolean hadaA, hadaB;
        boolean lokr1, lokr1a, lokr1b;
        boolean lokr2, lokr2a, lokr2b;
        boolean diff;
        boolean hasVae, hasCond, hasDiff;

        HeaderParser(String s) {
            this.s = s;
            this.n = s.length();
        }

        void parse() throws IOException {
            skipWs();
            expect('{');
            skipWs();
            if (!peek('}')) {
                while (true) {
                    skipWs();
                    String key = readString();
                    skipWs();
                    expect(':');
                    skipWs();
                    if ("__metadata__".equals(key)) {
                        skipValue(0);
                    } else {
                        parseTensorObject();
                        tensorCount++;
                        classifyKey(key.toLowerCase(Locale.ROOT));
                    }
                    skipWs();
                    if (consume(',')) continue;
                    break;
                }
            }
            expect('}');
            skipWs();
            if (pos != n) throw new Transfer.Problem(BAD);
        }

        private void parseTensorObject() throws IOException {
            expect('{');
            skipWs();
            boolean hasOffsets = false;
            if (!peek('}')) {
                while (true) {
                    skipWs();
                    String field = readString();
                    skipWs();
                    expect(':');
                    skipWs();
                    if ("data_offsets".equals(field)) {
                        expect('[');
                        skipWs();
                        long start = readNonNegLong();
                        skipWs();
                        expect(',');
                        skipWs();
                        long end = readNonNegLong();
                        skipWs();
                        expect(']');
                        if (end < start) throw new Transfer.Problem(BAD);
                        maxOffset = Math.max(maxOffset, end);
                        hasOffsets = true;
                    } else {
                        skipValue(0);
                    }
                    skipWs();
                    if (consume(',')) continue;
                    break;
                }
            }
            expect('}');
            if (!hasOffsets) throw new Transfer.Problem(BAD);
        }

        private void classifyKey(String k) {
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

            if (k.contains("first_stage_model.")) hasVae = true;
            if (k.contains("cond_stage_model.") || k.contains("conditioner.embedders.")
                    || k.contains("text_encoders.")) hasCond = true;
            if (k.contains("diffusion_model.")) hasDiff = true;
        }

        private void skipValue(int depth) throws IOException {
            if (depth > MAX_DEPTH) throw new Transfer.Problem(BAD);
            skipWs();
            if (pos >= n) throw new Transfer.Problem(BAD);
            char c = s.charAt(pos);
            if (c == '"') {
                skipString();
            } else if (c == '{') {
                pos++;
                skipWs();
                if (!peek('}')) {
                    while (true) {
                        skipWs();
                        skipString();
                        skipWs();
                        expect(':');
                        skipValue(depth + 1);
                        skipWs();
                        if (consume(',')) continue;
                        break;
                    }
                }
                expect('}');
            } else if (c == '[') {
                pos++;
                skipWs();
                if (!peek(']')) {
                    while (true) {
                        skipValue(depth + 1);
                        skipWs();
                        if (consume(',')) continue;
                        break;
                    }
                }
                expect(']');
            } else if (c == 't') {
                expectLiteral("true");
            } else if (c == 'f') {
                expectLiteral("false");
            } else if (c == 'n') {
                expectLiteral("null");
            } else if (c == '-' || (c >= '0' && c <= '9')) {
                skipNumber();
            } else {
                throw new Transfer.Problem(BAD);
            }
        }

        private void skipString() throws IOException {
            expect('"');
            while (pos < n) {
                char c = s.charAt(pos++);
                if (c == '"') return;
                if (c == '\\') {
                    if (pos >= n) throw new Transfer.Problem(BAD);
                    char esc = s.charAt(pos++);
                    if (esc == 'u') {
                        if (pos + 4 > n) throw new Transfer.Problem(BAD);
                        for (int i = 0; i < 4; i++) {
                            if (hexVal(s.charAt(pos++)) < 0) throw new Transfer.Problem(BAD);
                        }
                    } else if (esc != '"' && esc != '\\' && esc != '/' && esc != 'b'
                            && esc != 'f' && esc != 'n' && esc != 'r' && esc != 't') {
                        throw new Transfer.Problem(BAD);
                    }
                } else if (c < 0x20) {
                    throw new Transfer.Problem(BAD);
                }
            }
            throw new Transfer.Problem(BAD);
        }

        private String readString() throws IOException {
            expect('"');
            int start = pos;
            while (pos < n) {
                char c = s.charAt(pos);
                if (c == '"') {
                    String out = s.substring(start, pos);
                    pos++;
                    return out;
                }
                if (c == '\\') break;
                if (c < 0x20) throw new Transfer.Problem(BAD);
                pos++;
            }
            StringBuilder sb = new StringBuilder();
            sb.append(s, start, pos);
            while (pos < n) {
                char c = s.charAt(pos++);
                if (c == '"') return sb.toString();
                if (c == '\\') {
                    if (pos >= n) throw new Transfer.Problem(BAD);
                    char esc = s.charAt(pos++);
                    switch (esc) {
                        case '"': sb.append('"'); break;
                        case '\\': sb.append('\\'); break;
                        case '/': sb.append('/'); break;
                        case 'b': sb.append('\b'); break;
                        case 'f': sb.append('\f'); break;
                        case 'n': sb.append('\n'); break;
                        case 'r': sb.append('\r'); break;
                        case 't': sb.append('\t'); break;
                        case 'u':
                            if (pos + 4 > n) throw new Transfer.Problem(BAD);
                            int code = 0;
                            for (int i = 0; i < 4; i++) {
                                int d = hexVal(s.charAt(pos++));
                                if (d < 0) throw new Transfer.Problem(BAD);
                                code = (code << 4) | d;
                            }
                            sb.append((char) code);
                            break;
                        default:
                            throw new Transfer.Problem(BAD);
                    }
                } else if (c < 0x20) {
                    throw new Transfer.Problem(BAD);
                } else {
                    sb.append(c);
                }
            }
            throw new Transfer.Problem(BAD);
        }

        private long readNonNegLong() throws IOException {
            int start = pos;
            while (pos < n) {
                char c = s.charAt(pos);
                if (c < '0' || c > '9') break;
                pos++;
            }
            if (pos == start) throw new Transfer.Problem(BAD);
            return Long.parseLong(s.substring(start, pos));
        }

        private void skipNumber() throws IOException {
            if (pos < n && s.charAt(pos) == '-') pos++;
            int digits = 0;
            while (pos < n && s.charAt(pos) >= '0' && s.charAt(pos) <= '9') { pos++; digits++; }
            if (digits == 0) throw new Transfer.Problem(BAD);
            if (pos < n && s.charAt(pos) == '.') {
                pos++;
                int frac = 0;
                while (pos < n && s.charAt(pos) >= '0' && s.charAt(pos) <= '9') { pos++; frac++; }
                if (frac == 0) throw new Transfer.Problem(BAD);
            }
            if (pos < n && (s.charAt(pos) == 'e' || s.charAt(pos) == 'E')) {
                pos++;
                if (pos < n && (s.charAt(pos) == '+' || s.charAt(pos) == '-')) pos++;
                int exp = 0;
                while (pos < n && s.charAt(pos) >= '0' && s.charAt(pos) <= '9') { pos++; exp++; }
                if (exp == 0) throw new Transfer.Problem(BAD);
            }
        }

        private void expectLiteral(String lit) throws IOException {
            if (!s.regionMatches(pos, lit, 0, lit.length())) throw new Transfer.Problem(BAD);
            pos += lit.length();
        }

        private void skipWs() {
            while (pos < n) {
                char c = s.charAt(pos);
                if (c == ' ' || c == '\t' || c == '\r' || c == '\n') pos++;
                else break;
            }
        }

        private boolean peek(char c) {
            return pos < n && s.charAt(pos) == c;
        }

        private boolean consume(char c) {
            if (pos < n && s.charAt(pos) == c) { pos++; return true; }
            return false;
        }

        private void expect(char c) throws IOException {
            if (pos >= n || s.charAt(pos) != c) throw new Transfer.Problem(BAD);
            pos++;
        }

        private static int hexVal(char c) {
            if (c >= '0' && c <= '9') return c - '0';
            if (c >= 'a' && c <= 'f') return c - 'a' + 10;
            if (c >= 'A' && c <= 'F') return c - 'A' + 10;
            return -1;
        }
    }
}
