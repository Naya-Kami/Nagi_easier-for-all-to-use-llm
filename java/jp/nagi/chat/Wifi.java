package jp.nagi.chat;

import android.content.Context;
import android.net.wifi.WifiManager;
import java.util.concurrent.ExecutorService;
import java.util.concurrent.Executors;
import java.util.concurrent.TimeUnit;

// The main process hosts the optional CPU/GPU helper and pairing sessions.
// WifiService keeps the provider alive in the background while sharing is on.
final class Wifi {
    static final ExecutorService queue = Executors.newSingleThreadExecutor();
    static volatile String peers = "";
    static volatile boolean sharing;
    private static volatile boolean loaded;
    private static boolean profileSent;
    private static WifiManager.WifiLock hostWifiLock;
    private static String lastProviderLabel = "";

    private static String providerSummary(String statusJson) {
        if (statusJson == null || statusJson.equals("off")) return "";
        if (statusJson.contains("\"computing\":true")) return "Wi-Fi分散 · ホスト端末の計算を分担中";
        if (statusJson.contains("\"connected\":true")) return "Wi-Fi分散 · ホスト端末と接続中";
        return "Wi-Fi分散のリソースを提供中（接続待機中）";
    }

    private static void syncLocksAndService(Context context, String statusJson) {
        if (context == null) return;
        Context app = context.getApplicationContext();
        boolean needHostLock = !peers.isEmpty();
        if (needHostLock && (hostWifiLock == null || !hostWifiLock.isHeld())) {
            hostWifiLock = Notifications.acquireWifiLock(app, "Nagi:WifiHostRadio");
        } else if (!needHostLock && hostWifiLock != null) {
            Notifications.releaseWifiLock(hostWifiLock);
            hostWifiLock = null;
        }
        if (sharing && statusJson != null) {
            String label = providerSummary(statusJson);
            if (!label.equals(lastProviderLabel)) {
                lastProviderLabel = label;
                WifiService.sync(app, true, label);
            }
        } else if (!sharing && !lastProviderLabel.isEmpty()) {
            lastProviderLabel = "";
            WifiService.sync(app, false, "");
        }
    }

    static String handle(Context context, String command) {
        if (command.length() > 128 || !command.matches("interfaces|status|code|regen|kick|discover|peers|stop|clear|(start|add|remove) [ -~]+"))
            return "error";
        if (!loaded && (command.equals("peers") || command.equals("clear") || command.startsWith("remove ")))
            return "[]";
        if (!loaded && (command.equals("status") || command.equals("stop"))) return "off";
        if (!loaded && (command.equals("code") || command.equals("regen") || command.equals("kick")))
            return "error";
        try {
            if (!loaded) {
                if (context != null && HardwareInfo.supportsVulkan(context)) {
                    try {
                        System.loadLibrary("nagi_llama_vk");
                    } catch (UnsatisfiedLinkError unavailable) {
                        System.loadLibrary("nagi_llama");
                    }
                } else {
                    System.loadLibrary("nagi_llama");
                }
                loaded = true;
            }
            if (!profileSent && context != null && (command.startsWith("start ") || command.startsWith("add "))) {
                String res = Inference.wifi("profile " + HardwareInfo.wifiProfile(context));
                if ("ok".equals(res)) profileSent = true;
            }
            String result = Inference.wifi(command);
            if (result == null) return "error";
            boolean ok = !result.equals("error") && !result.startsWith("error:");
            if (ok && (command.startsWith("add ") || command.startsWith("remove ")
                    || command.equals("clear") || command.equals("peers"))) {
                String config = Inference.wifi("config");
                peers = config == null || config.equals("error") || config.startsWith("error:") ? "" : config;
                // A peer update has no provider status. Keep the current notification.
                syncLocksAndService(context, null);
            }
            if (ok && (command.startsWith("start ") || command.equals("stop")
                    || command.equals("status") || command.equals("kick"))) {
                sharing = !result.equals("off");
                syncLocksAndService(context, result);
            }
            return result;
        } catch (LinkageError | RuntimeException e) {
            return "error";
        }
    }

    static String currentPeers() {
        if (!loaded) return peers;
        try {
            return queue.submit(() -> {
                if (!loaded) return peers;
                String config = Inference.wifi("config");
                String clean = config == null || config.equals("error") || config.startsWith("error:") ? "" : config;
                peers = clean;
                return clean;
            }).get(2, TimeUnit.SECONDS);
        } catch (Exception ignored) {
            return peers;
        }
    }

    static void close(Context context) {
        Context app = context == null ? null : context.getApplicationContext();
        queue.execute(() -> {
            if (loaded) {
                handle(app, "stop");
                handle(app, "clear");
            }
            Notifications.releaseWifiLock(hostWifiLock);
            hostWifiLock = null;
            lastProviderLabel = "";
            if (app != null) WifiService.sync(app, false, "");
        });
    }
}
