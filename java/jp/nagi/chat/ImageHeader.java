package jp.nagi.chat;

import java.io.*;

// Read no more than the Safetensors or GGUF header, even for a cloud document
// with unknown length. Multi-GB weight payloads are never read during probing.
final class ImageHeader {
    static final long MAX_HEADER = 16L * 1024 * 1024;
    private static final int[] GGUF_WIDTHS = {1, 1, 2, 2, 4, 4, 4, 1, 0, 0, 8, 8, 8};

    static boolean isGguf(byte[] header) {
        return header != null && header.length >= 4
            && header[0] == 'G' && header[1] == 'G' && header[2] == 'U' && header[3] == 'F';
    }

    static int pad(long headerLen) {
        if (headerLen < 2 || headerLen > MAX_HEADER) return 0;
        int p = (int) ((16L - ((8L + headerLen) % 16L)) % 16L);
        return headerLen + p <= MAX_HEADER ? p : 0;
    }

    static int pad(byte[] header) {
        return isGguf(header) ? 0 : pad(header == null ? 0L : header.length);
    }

    private static final class GgufRecorder {
        private final DataInputStream in;
        private final ByteArrayOutputStream out = new ByteArrayOutputStream(64 * 1024);
        private final byte[] tmp = new byte[8192];
        private long pos;

        GgufRecorder(DataInputStream in, byte[] first8) {
            this.in = in;
            out.write(first8, 0, 8);
            pos = 8;
        }

        private void readBytes(int n) throws IOException {
            if (n < 0 || pos + n > MAX_HEADER)
                throw new Transfer.Problem("GGUFのヘッダーが不正か、ファイルが不完全です。");
            int rem = n;
            while (rem > 0) {
                int chunk = Math.min(rem, tmp.length);
                in.readFully(tmp, 0, chunk);
                out.write(tmp, 0, chunk);
                pos += chunk;
                rem -= chunk;
            }
        }

        private int readU32() throws IOException {
            if (pos + 4 > MAX_HEADER)
                throw new Transfer.Problem("GGUFのヘッダーが不正か、ファイルが不完全です。");
            in.readFully(tmp, 0, 4);
            out.write(tmp, 0, 4);
            pos += 4;
            return (tmp[0] & 0xFF) | ((tmp[1] & 0xFF) << 8) | ((tmp[2] & 0xFF) << 16) | ((tmp[3] & 0xFF) << 24);
        }

        private long readU64() throws IOException {
            if (pos + 8 > MAX_HEADER)
                throw new Transfer.Problem("GGUFのヘッダーが不正か、ファイルが不完全です。");
            in.readFully(tmp, 0, 8);
            out.write(tmp, 0, 8);
            pos += 8;
            long v = 0;
            for (int i = 7; i >= 0; i--) v = (v << 8) | (tmp[i] & 0xFFL);
            return v;
        }

        private void skipValue(int type, long count, int depth) throws IOException {
            if (type < 0 || type >= GGUF_WIDTHS.length || depth > 4 || count < 0)
                throw new Transfer.Problem("GGUFのヘッダーが不正か、ファイルが不完全です。");
            int w = GGUF_WIDTHS[type];
            if (w > 0) {
                if (count > MAX_HEADER / w)
                    throw new Transfer.Problem("GGUFのヘッダーが不正か、ファイルが不完全です。");
                readBytes((int) (count * w));
            } else {
                if (count > 4_000_000L)
                    throw new Transfer.Problem("GGUFのヘッダーが不正か、ファイルが不完全です。");
                for (long i = 0; i < count; i++) {
                    if (type == 8) {
                        long s = readU64();
                        if (s < 0 || s > MAX_HEADER)
                            throw new Transfer.Problem("GGUFのヘッダーが不正か、ファイルが不完全です。");
                        readBytes((int) s);
                    } else {
                        int innerType = readU32();
                        long innerCount = readU64();
                        skipValue(innerType, innerCount, depth + 1);
                    }
                }
            }
        }

        byte[] readRest(int version) throws IOException {
            if (version != 2 && version != 3)
                throw new Transfer.Problem("GGUF v2 または v3 を選んでください。");
            long nTensors = readU64();
            long nKv = readU64();
            if (nTensors <= 0 || nTensors > 1_000_000L || nKv < 0 || nKv > 100_000L)
                throw new Transfer.Problem("GGUFのヘッダーが不正か、ファイルが不完全です。");
            for (long i = 0; i < nKv; i++) {
                long klen = readU64();
                if (klen < 0 || klen > 65535)
                    throw new Transfer.Problem("GGUFのヘッダーが不正か、ファイルが不完全です。");
                readBytes((int) klen);
                int type = readU32();
                skipValue(type, 1, 0);
            }
            for (long i = 0; i < nTensors; i++) {
                long nlen = readU64();
                if (nlen <= 0 || nlen > 4096)
                    throw new Transfer.Problem("GGUFのヘッダーが不正か、ファイルが不完全です。");
                readBytes((int) nlen);
                int nDims = readU32();
                if (nDims < 0 || nDims > 5)
                    throw new Transfer.Problem("GGUFのヘッダーが不正か、ファイルが不完全です。");
                readBytes(nDims * 8 + 4 + 8);
            }
            return out.toByteArray();
        }
    }

    static byte[] read(InputStream stream, long size) throws IOException {
        if (stream == null) throw new Transfer.Problem("ファイルを開けません。");
        try {
            DataInputStream in = new DataInputStream(stream);
            byte[] head = new byte[8];
            in.readFully(head);
            long n = 0;
            for (int i = 7; i >= 0; i--) n = (n << 8) | (head[i] & 0xFFL);
            if ((int) n == 0x46554747) {
                int version = (int) (n >>> 32);
                return new GgufRecorder(in, head).readRest(version);
            }
            if (n < 2 || n > MAX_HEADER || size >= 0 && n >= size - 8)
                throw new Transfer.Problem("Safetensorsのヘッダーが不正か、ファイルが不完全です。");
            byte[] header = new byte[(int) n];
            in.readFully(header);
            return header;
        } catch (EOFException e) {
            throw new Transfer.Problem("ファイルが途中で切れています。再取得してください。");
        }
    }
}
