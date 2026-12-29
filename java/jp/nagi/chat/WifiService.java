package jp.nagi.chat;

import android.app.Notification;
import android.app.PendingIntent;
import android.app.Service;
import android.content.Context;
import android.content.Intent;
import android.content.pm.ServiceInfo;
import android.net.wifi.WifiManager;
import android.os.IBinder;
import android.os.PowerManager;

// Keeps the provider socket, CPU, and low-latency Wi-Fi radio awake while the
// user shares compute with another device in the background or with screen off.
public final class WifiService extends Service {
    static final String ACTION_SYNC = "jp.nagi.chat.action.SYNC_WIFI";
    static final String ACTION_STOP = "jp.nagi.chat.action.STOP_WIFI";

    private PowerManager.WakeLock wakeLock;
    private WifiManager.WifiLock wifiLock;

    static void sync(Context ctx, boolean active, String statusText) {
        if (ctx == null) return;
        Context app = ctx.getApplicationContext();
        try {
            if (active) {
                Intent intent = new Intent(app, WifiService.class)
                    .setAction(ACTION_SYNC)
                    .putExtra("status", statusText);
                app.startForegroundService(intent);
            } else {
                app.stopService(new Intent(app, WifiService.class));
            }
        } catch (RuntimeException ignored) {}
    }

    @Override
    public IBinder onBind(Intent intent) {
        return null;
    }

    @Override
    public int onStartCommand(Intent intent, int flags, int startId) {
        String action = intent == null ? null : intent.getAction();
        if (ACTION_STOP.equals(action)) {
            Context app = getApplicationContext();
            Wifi.queue.execute(() -> {
                try {
                    Wifi.handle(app, "stop");
                    Main ui = BackgroundState.currentUi();
                    if (ui != null) ui.refreshWifiUi();
                } finally {
                    new android.os.Handler(android.os.Looper.getMainLooper()).post(() -> {
                        if (!Wifi.sharing) {
                            releaseLocks();
                            Notifications.stopForegroundCompat(WifiService.this);
                            stopSelf(startId);
                        }
                    });
                }
            });
            return START_NOT_STICKY;
        }
        String text = intent == null ? null : intent.getStringExtra("status");
        if (text == null || text.isEmpty()) {
            text = "Wi-Fi分散のリソースを提供中";
        }
        PendingIntent stop = Notifications.stopServiceIntent(this, WifiService.class, ACTION_STOP, 203);
        Notification n = Notifications.ongoing(this, text, 0, 0, false, stop, "停止");
        Notifications.startForegroundCompat(
            this, Notifications.ID_WIFI, n, ServiceInfo.FOREGROUND_SERVICE_TYPE_SPECIAL_USE);
        if (!Wifi.sharing) {
            releaseLocks();
            Notifications.stopForegroundCompat(this);
            stopSelf(startId);
            return START_NOT_STICKY;
        }
        if (wakeLock == null || !wakeLock.isHeld()) {
            wakeLock = Notifications.acquireWakeLock(this, "Nagi:WifiProvider");
        }
        if (wifiLock == null || !wifiLock.isHeld()) {
            wifiLock = Notifications.acquireWifiLock(this, "Nagi:WifiProviderRadio");
        }
        return START_NOT_STICKY;
    }

    @Override
    public void onTimeout(int startId, int fgsType) {
        Context app = getApplicationContext();
        Wifi.queue.execute(() -> {
            Wifi.handle(app, "stop");
            Main ui = BackgroundState.currentUi();
            if (ui != null) ui.refreshWifiUi();
        });
        releaseLocks();
        Notifications.stopForegroundCompat(this);
        stopSelf(startId);
    }

    private void releaseLocks() {
        Notifications.releaseWifiLock(wifiLock);
        wifiLock = null;
        Notifications.releaseWakeLock(wakeLock);
        wakeLock = null;
    }

    @Override
    public void onDestroy() {
        releaseLocks();
        super.onDestroy();
    }
}
