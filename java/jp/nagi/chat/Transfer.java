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
}
