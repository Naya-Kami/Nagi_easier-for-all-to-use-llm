package jp.nagi.chat;

import java.io.*;

// One transfer at a time, on Main's serial disk executor. Cancellation must not
// queue behind a blocked read or run network operations on the UI thread.
final class Transfer {
    static final long RESERVE = 64_000_000L;
    static final int BLOCK = 262144;
    interface Progress {
        void update(long done, long total, boolean verifying);
    }
    static class Problem extends IOException {
        Problem(String message) { super(message); }
    }

    private volatile boolean stopped;
    private volatile Closeable current;
    private final Progress progress;
    private long batchOffset, batchSize;

    Transfer(Progress progress) { this.progress = progress; }

    void cancel() {
        stopped = true;
        Closeable item = current;
        if (item != null) {
            new Thread(() -> {
                try { item.close(); } catch (Exception ignored) {}
            }, "NagiCancel").start();
        }
    }
    boolean stopped() { return stopped; }
    void check() throws InterruptedIOException {
        if (stopped) throw new InterruptedIOException();
    }
    void track(Closeable stream) throws InterruptedIOException {
        current = stream;
        check();
    }
    void release() { current = null; }

    static void checkSpace(long available, long remaining) throws Problem {
        if (available < RESERVE || remaining > available - RESERVE)
            throw new Problem("空き容量が不足しています。モデル管理で使用容量を確認してください。");
    }
    void update(long done, long total, boolean verifying) throws IOException {
        check();
        progress.update(batchOffset + done, batchSize > 0 ? batchSize : total, verifying);
    }
    void batch(long offset, long total) {
        batchOffset = offset;
        batchSize = total;
    }
    long copy(InputStream in, File dest, long offset, long total) throws IOException {
        if (in == null || offset < 0 || (offset > 0 && dest.length() != offset)
                || (total >= 0 && offset > total)) throw new IOException();
        track(in);
        File dir = dest.getParentFile();
        checkSpace(dir.getUsableSpace(), total - offset);
        long done = offset, next = offset;
        byte[] buffer = new byte[BLOCK];
        try (FileOutputStream out = new FileOutputStream(dest, offset != 0)) {
            while (true) {
                check();
                if (done >= next) {
                    checkSpace(dir.getUsableSpace(), total - done);
                    update(done, total, false);
                    next = done + 8*1024*1024;
                }
                int n = in.read(buffer);
                if (n < 0) break;
                check();
                if (total >= 0 && n > total - done) throw new Problem("ファイルのサイズが一致しません。");
                out.write(buffer, 0, n);
                done += n;
            }
            if (total >= 0 && done != total) throw new EOFException();
            out.getFD().sync();
            update(done, total, false);
            return done;
        } finally {
            release();
        }
    }

    // Stream-copy a Safetensors file while padding its JSON header with trailing
    // spaces so (8 + headerLen) is 16-byte aligned for mmap in stable-diffusion.cpp.
    long copySafetensors(InputStream in, File dest, long rawTotal, int expectedPad) throws IOException {
        if (in == null || expectedPad < 0 || expectedPad >= 16) throw new IOException();
        if (rawTotal < 10) throw new EOFException();
        long expectedTotal;
        try {
            expectedTotal = Math.addExact(rawTotal, expectedPad);
        } catch (ArithmeticException e) {
            throw new Problem("ファイルのサイズが大きすぎます。");
        }
        track(in);
        try {
            File dir = dest.getParentFile();
            checkSpace(dir.getUsableSpace(), expectedTotal);
            byte[] lenBuf = new byte[8];
            int lenRead = 0;
            while (lenRead < 8) {
                check();
                int n = in.read(lenBuf, lenRead, 8 - lenRead);
                if (n < 0) throw new EOFException();
                lenRead += n;
            }
            long hlen = 0;
            for (int i = 7; i >= 0; i--) hlen = (hlen << 8) | (lenBuf[i] & 0xFFL);
            if ((int) hlen == 0x46554747)
                throw new Problem("GGUFは会話用です。画像用の .safetensors を選んでください。");
            if (hlen < 2 || hlen > ImageHeader.MAX_HEADER || hlen >= rawTotal - 8)
                throw new Problem("Safetensorsのヘッダーが不正か、ファイルが不完全です。");
            int pad = ImageHeader.pad(hlen);
            if (pad != expectedPad)
                throw new Problem("ファイルが変更されています。選び直してください。");
            long newHlen = hlen + pad;
            byte[] outLenBuf = new byte[8];
            for (int i = 0; i < 8; i++) outLenBuf[i] = (byte) ((newHlen >>> (i * 8)) & 0xFFL);
            long done = 0, next = 0;
            long hdrRemaining = hlen;
            boolean padded = pad == 0;
            byte[] buffer = new byte[BLOCK];
            try (FileOutputStream out = new FileOutputStream(dest, false)) {
                out.write(outLenBuf);
                done = 8;
                while (true) {
                    check();
                    if (done >= next) {
                        checkSpace(dir.getUsableSpace(), expectedTotal - done);
                        update(done, expectedTotal, false);
                        next = done + 8 * 1024 * 1024;
                    }
                    int ask = hdrRemaining > 0 ? (int) Math.min(buffer.length, hdrRemaining) : buffer.length;
                    int n = in.read(buffer, 0, ask);
                    if (n < 0) break;
                    check();
                    if (n > expectedTotal - done - (padded ? 0 : pad))
                        throw new Problem("ファイルのサイズが一致しません。");
                    out.write(buffer, 0, n);
                    done += n;
                    if (hdrRemaining > 0) {
                        hdrRemaining -= n;
                        if (hdrRemaining == 0 && !padded) {
                            byte[] spaces = new byte[pad];
                            java.util.Arrays.fill(spaces, (byte) ' ');
                            out.write(spaces);
                            done += pad;
                            padded = true;
                        }
                    }
                }
                if (!padded || done != expectedTotal) throw new EOFException();
                out.getFD().sync();
                update(done, expectedTotal, false);
                return done;
            }
        } finally {
            release();
        }
    }
}
