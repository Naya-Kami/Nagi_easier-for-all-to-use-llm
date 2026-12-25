package jp.nagi.chat;

import android.Manifest;
import android.app.Notification;
import android.app.NotificationChannel;
import android.app.NotificationManager;
import android.app.PendingIntent;
import android.app.Service;
import android.content.Context;
import android.content.Intent;
import android.content.pm.PackageManager;
import android.content.pm.ServiceInfo;
import android.net.wifi.WifiManager;
import android.os.Build;
import android.os.PowerManager;

final class Notifications {
    static final String CHANNEL_WORK = "nagi_work";
    static final String CHANNEL_DONE = "nagi_done";
    static final int ID_INFERENCE = 1001;
    static final int ID_TRANSFER = 1002;
    static final int ID_DONE_INFERENCE = 1003;
    static final int ID_DONE_TRANSFER = 1004;
    static final int ID_WIFI = 1005;
    private static final long WAKE_TIMEOUT_MS = 2L * 60L * 60L * 1000L;

    private Notifications() {}

    static void ensureChannels(Context ctx) {
        NotificationManager nm = ctx.getSystemService(NotificationManager.class);
        if (nm == null) return;
        if (nm.getNotificationChannel(CHANNEL_WORK) == null) {
            NotificationChannel work = new NotificationChannel(
                CHANNEL_WORK, "バックグラウンド処理", NotificationManager.IMPORTANCE_LOW);
            work.setShowBadge(false);
            work.enableLights(false);
            work.enableVibration(false);
            work.setSound(null, null);
            nm.createNotificationChannel(work);
        }
        if (nm.getNotificationChannel(CHANNEL_DONE) == null) {
            NotificationChannel done = new NotificationChannel(
                CHANNEL_DONE, "処理完了の通知", NotificationManager.IMPORTANCE_DEFAULT);
            nm.createNotificationChannel(done);
        }
    }

    static boolean canPost(Context ctx) {
        if (Build.VERSION.SDK_INT >= 33) {
            return ctx.checkSelfPermission(Manifest.permission.POST_NOTIFICATIONS)
                == PackageManager.PERMISSION_GRANTED;
        }
        NotificationManager nm = ctx.getSystemService(NotificationManager.class);
        return nm != null && nm.areNotificationsEnabled();
    }

    static String appLabel(Context ctx) {
        CharSequence label = ctx.getApplicationInfo().loadLabel(ctx.getPackageManager());
        return label != null && label.length() > 0 ? label.toString() : "Nagi";
    }

    private static int smallIcon(Context ctx) {
        int id = ctx.getResources().getIdentifier("ic_stat_nagi", "drawable", ctx.getPackageName());
        return id != 0 ? id : ctx.getApplicationInfo().icon;
    }

    private static PendingIntent openAppIntent(Context ctx) {
        Intent intent = new Intent(ctx, Main.class);
        intent.addFlags(Intent.FLAG_ACTIVITY_SINGLE_TOP | Intent.FLAG_ACTIVITY_CLEAR_TOP);
        return PendingIntent.getActivity(
            ctx, 0, intent, PendingIntent.FLAG_UPDATE_CURRENT | PendingIntent.FLAG_IMMUTABLE);
    }

    static PendingIntent stopServiceIntent(Context ctx, Class<?> cls, String action, int reqCode) {
        Intent intent = new Intent(ctx, cls).setAction(action);
        return PendingIntent.getService(
            ctx, reqCode, intent, PendingIntent.FLAG_UPDATE_CURRENT | PendingIntent.FLAG_IMMUTABLE);
    }

    static Notification ongoing(Context ctx, String text, int progress, int max,
            boolean indeterminate, PendingIntent stopIntent, String stopLabel) {
        ensureChannels(ctx);
        Notification.Builder b = new Notification.Builder(ctx, CHANNEL_WORK)
            .setSmallIcon(smallIcon(ctx))
            .setContentTitle(appLabel(ctx))
            .setContentText(text)
            .setOngoing(true)
            .setOnlyAlertOnce(true)
            .setCategory(Notification.CATEGORY_PROGRESS)
            .setContentIntent(openAppIntent(ctx));
        if (Build.VERSION.SDK_INT >= 31) {
            b.setForegroundServiceBehavior(Notification.FOREGROUND_SERVICE_IMMEDIATE);
        }
        if (max > 0 || indeterminate) {
            b.setProgress(Math.max(0, max), Math.max(0, Math.min(progress, Math.max(0, max))), indeterminate);
        }
        if (stopIntent != null && stopLabel != null) {
            b.addAction(new Notification.Action.Builder((android.graphics.drawable.Icon) null, stopLabel, stopIntent).build());
        }
        return b.build();
    }

    static void update(Context ctx, int id, Notification notification) {
        NotificationManager nm = ctx.getSystemService(NotificationManager.class);
        if (nm != null) nm.notify(id, notification);
    }

    static void cancel(Context ctx, int id) {
        NotificationManager nm = ctx.getSystemService(NotificationManager.class);
        if (nm != null) nm.cancel(id);
    }

    static void postDone(Context ctx, int id, String text) {
        if (!canPost(ctx)) return;
        ensureChannels(ctx);
        Notification n = new Notification.Builder(ctx, CHANNEL_DONE)
            .setSmallIcon(smallIcon(ctx))
            .setContentTitle(appLabel(ctx))
            .setContentText(text)
            .setStyle(new Notification.BigTextStyle().bigText(text))
            .setAutoCancel(true)
            .setContentIntent(openAppIntent(ctx))
            .build();
        NotificationManager nm = ctx.getSystemService(NotificationManager.class);
        if (nm != null) nm.notify(id, n);
    }

    static void startForegroundCompat(Service service, int id, Notification notification, int fgsType) {
        ensureChannels(service);
        if (Build.VERSION.SDK_INT >= 34) {
            service.startForeground(id, notification, fgsType);
        } else if (Build.VERSION.SDK_INT >= 29 && fgsType == ServiceInfo.FOREGROUND_SERVICE_TYPE_DATA_SYNC) {
            service.startForeground(id, notification, fgsType);
        } else {
            service.startForeground(id, notification);
        }
    }

    static void stopForegroundCompat(Service service) {
        service.stopForeground(Service.STOP_FOREGROUND_REMOVE);
    }

    static PowerManager.WakeLock acquireWakeLock(Context ctx, String tag) {
        PowerManager pm = ctx.getSystemService(PowerManager.class);
        if (pm == null) return null;
        PowerManager.WakeLock lock = pm.newWakeLock(PowerManager.PARTIAL_WAKE_LOCK, tag);
        lock.setReferenceCounted(false);
        lock.acquire(WAKE_TIMEOUT_MS);
        return lock;
    }

    static void releaseWakeLock(PowerManager.WakeLock lock) {
        if (lock != null && lock.isHeld()) {
            try { lock.release(); } catch (RuntimeException ignored) {}
        }
    }

    @SuppressWarnings("deprecation")
    static WifiManager.WifiLock acquireWifiLock(Context ctx, String tag) {
        try {
            WifiManager wm = ctx.getApplicationContext().getSystemService(WifiManager.class);
            if (wm == null) return null;
            int mode = Build.VERSION.SDK_INT >= 29
                ? WifiManager.WIFI_MODE_FULL_LOW_LATENCY
                : WifiManager.WIFI_MODE_FULL_HIGH_PERF;
            WifiManager.WifiLock lock = wm.createWifiLock(mode, tag);
            lock.setReferenceCounted(false);
            lock.acquire();
            return lock;
        } catch (RuntimeException ignored) {
            return null;
        }
    }

    static void releaseWifiLock(WifiManager.WifiLock lock) {
        if (lock != null && lock.isHeld()) {
            try { lock.release(); } catch (RuntimeException ignored) {}
        }
    }
}
