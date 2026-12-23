package jp.nagi.chat;

import android.content.Context;
import java.util.concurrent.ExecutorService;
import java.util.concurrent.Executors;

// The activity hosts the optional CPU/GPU helper. Model generation runs in
// :inference with its own engine and receives a snapshot of the selected peers.
final class Wifi {
    static final ExecutorService queue = Executors.newSingleThreadExecutor();
    static volatile String peers = "";
    static volatile boolean sharing;
    private static boolean loaded;
    private static boolean profileSent;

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
                Inference.wifi("profile " + HardwareInfo.wifiProfile(context));
                profileSent = true;
            }
            String result = Inference.wifi(command);
            if (result == null) return "error";
            boolean ok = !result.equals("error") && !result.startsWith("error:");
            if (ok && (command.startsWith("add ") || command.startsWith("remove ")
                    || command.equals("clear") || command.equals("peers"))) {
                String config = Inference.wifi("config");
                peers = config == null || config.equals("error") || config.startsWith("error:") ? "" : config;
            }
            if (ok && (command.startsWith("start ") || command.equals("stop")
                    || command.equals("status") || command.equals("kick")))
                sharing = !result.equals("off");
            return result;
        } catch (LinkageError | RuntimeException e) {
            return "error";
        }
    }

    static void close() {
        queue.execute(() -> {
            if (loaded) {
                handle(null, "stop");
                handle(null, "clear");
            }
        });
    }
}
