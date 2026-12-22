package jp.nagi.chat;

import java.util.concurrent.ExecutorService;
import java.util.concurrent.Executors;

// The activity hosts only the optional CPU helper. Model generation runs in
// :inference with its own engine and receives a snapshot of the selected peers.
final class Wifi {
    static final ExecutorService queue = Executors.newSingleThreadExecutor();
    static volatile String peers = "";
    static volatile boolean sharing;
    private static boolean loaded;

    static String handle(String command) {
        if (command.length() > 96 || !command.matches("interfaces|status|peers|stop|clear|(start|add) [ -~]+"))
            return "error";
        if (!loaded && command.equals("peers")) return "";
        if (!loaded && command.equals("status")) return "off";
        try {
            if (!loaded) {
                System.loadLibrary("nagi_llama");
                loaded = true;
            }
            String result = Inference.wifi(command);
            if (result == null || result.equals("error")) return "error";
            if (command.startsWith("add ") || command.equals("clear")) {
                String config = Inference.wifi("config");
                peers = config == null || config.equals("error") ? "" : config;
            }
            if (command.startsWith("start ") || command.equals("stop") || command.equals("status"))
                sharing = !result.equals("off");
            return result;
        } catch (LinkageError | RuntimeException e) {
            return "error";
        }
    }

    static void close() {
        queue.execute(() -> {
            if (loaded) {
                handle("stop");
                handle("clear");
            }
        });
    }
}
