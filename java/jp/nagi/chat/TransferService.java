package jp.nagi.chat;

import android.app.ActivityManager;
import android.app.PendingIntent;
import android.app.Service;
import android.content.Intent;
import android.content.pm.ServiceInfo;
import android.os.IBinder;
import android.os.PowerManager;
import android.os.SystemClock;

public final class TransferService extends Service {
    static final String ACTION_START = "jp.nagi.chat.action.START_TRANSFER";
    static final String ACTION_STOP = "jp.nagi.chat.action.STOP_TRANSFER";
    private PowerManager.WakeLock wakeLock;
    private long lastNotify;
    private boolean started;
    private volatile int latestStartId;

    @Override
    public IBinder onBind(Intent intent) {
        return null;
    }

    @Override
    public int onStartCommand(Intent intent, int flags, int startId) {
        latestStartId = startId;
        String action = intent == null ? null : intent.getAction();
        if (ACTION_STOP.equals(action)) {
            BackgroundState.cancelTransfer();
            if (!started) finishService();
            return START_NOT_STICKY;
        }
        String label = BackgroundState.transferLabel();
        boolean download = BackgroundState.isTransferDownload();
        Notifications.startForegroundCompat(
            this,
            Notifications.ID_TRANSFER,
            buildNotification(label, 0, 100, true, download),
            ServiceInfo.FOREGROUND_SERVICE_TYPE_DATA_SYNC);
        if (started) return START_NOT_STICKY;
        started = true;
        wakeLock = Notifications.acquireWakeLock(this, "Nagi:Transfer");
        boolean dispatched = BackgroundState.runPendingTransfer(this, (done, total, verifying, isDownload, text) -> {
            long now = SystemClock.uptimeMillis();
            boolean force = verifying || (total > 0 && done >= total);
            if (!force && now - lastNotify < 500) return;
            lastNotify = now;
            int max = total > 0 ? 1000 : 0;
            int prog = total > 0 ? (int) Math.min(1000L, Math.max(0L, done * 1000L / total)) : 0;
            Notifications.update(
                this,
                Notifications.ID_TRANSFER,
                buildNotification(text, prog, max, total <= 0 || verifying, isDownload));
        }, this::finishService);
        if (!dispatched) {
            finishService();
        }
        return START_NOT_STICKY;
    }

    @Override
    public void onTimeout(int startId, int fgsType) {
        latestStartId = startId;
        BackgroundState.cancelTransfer();
        if (!BackgroundState.isUiVisible()) {
            Notifications.postDone(this, Notifications.ID_DONE_TRANSFER, "処理を一時停止しました。アプリを開いて再開できます。");
        }
        finishService();
    }

    private PendingIntent stopIntent() {
        return Notifications.stopServiceIntent(this, TransferService.class, ACTION_STOP, 202);
    }

    private android.app.Notification buildNotification(String text, int progress, int max,
            boolean indeterminate, boolean download) {
        return Notifications.ongoing(
            this, text, progress, max, indeterminate, stopIntent(), download ? "一時停止" : "中止");
    }

    private void finishService() {
        Notifications.releaseWakeLock(wakeLock);
        wakeLock = null;
        Notifications.stopForegroundCompat(this);
        started = false;
        stopSelf(latestStartId);
    }

    @Override
    public void onDestroy() {
        Notifications.releaseWakeLock(wakeLock);
        wakeLock = null;
        super.onDestroy();
    }

    static boolean isInferenceProcessAlive(android.content.Context ctx, int pid) {
        ActivityManager am = ctx.getSystemService(ActivityManager.class);
        if (am == null) return false;
        String target = ctx.getPackageName() + ":inference";
        java.util.List<ActivityManager.RunningAppProcessInfo> list = am.getRunningAppProcesses();
        if (list == null) return false;
        for (ActivityManager.RunningAppProcessInfo info : list) {
            if ((pid > 0 && info.pid == pid) || target.equals(info.processName)) {
                return true;
            }
        }
        return false;
    }
}
