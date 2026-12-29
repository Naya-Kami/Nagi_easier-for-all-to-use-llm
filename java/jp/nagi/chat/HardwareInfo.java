package jp.nagi.chat;

import android.app.ActivityManager;
import android.content.Context;
import android.content.pm.PackageManager;
import android.opengl.*;
import android.os.Build;
import java.io.*;
import java.util.*;
import org.json.*;

// Only return model names and physical memory. No hardware identifiers or
// permissions are needed. Most Android devices do not expose DRAM part numbers.
final class HardwareInfo {
    private static String cachedModels;

    static String memory(Context context) {
        ActivityManager manager = context.getSystemService(ActivityManager.class);
        if (manager == null) return "{}";
        ActivityManager.MemoryInfo info = new ActivityManager.MemoryInfo();
        manager.getMemoryInfo(info);
        return "{\"total\":" + info.totalMem + ",\"available\":" + info.availMem + "}";
    }

    static boolean supportsVulkan(Context context) {
        final int vulkan12 = (1 << 22) | (2 << 12);
        return android.os.Process.is64Bit() && context.getPackageManager()
            .hasSystemFeature(PackageManager.FEATURE_VULKAN_HARDWARE_VERSION, vulkan12);
    }

    static synchronized String models(Context context) {
        if (cachedModels != null) return cachedModels;
        JSONObject result = new JSONObject();
        try {
            result.put("cpu", cpu());
            if (!supportsVulkan(context)) result.put("computeGpus", new JSONArray());
            result.put("ramModels", new JSONArray(memoryParts(new File("/sys/firmware/devicetree/base"))));
            String gpu = renderer();
            if (!gpu.isEmpty()) {
                JSONObject card = new JSONObject().put("name", gpu).put("kind", rendererKind(gpu));
                result.put("gpus", new JSONArray().put(card));
            }
        } catch (JSONException | RuntimeException | LinkageError ignored) {
            // Retain the fields that are available on this device.
        }
        cachedModels = result.toString();
        return cachedModels;
    }

    static String wifiProfile(Context context) {
        JSONObject out = new JSONObject();
        try {
            String devName = socName(Build.MANUFACTURER, Build.MODEL);
            if (devName.isEmpty()) devName = "Android";
            String os = Build.VERSION.RELEASE != null && !Build.VERSION.RELEASE.isEmpty()
                ? "Android " + Build.VERSION.RELEASE : "Android";
            JSONObject info = new JSONObject(models(context));
            String cpu = info.optString("cpu", "");
            StringBuilder gpuText = new StringBuilder();
            JSONArray gpus = info.optJSONArray("gpus");
            if (gpus != null) {
                for (int i = 0; i < gpus.length(); i++) {
                    JSONObject g = gpus.optJSONObject(i);
                    if (g == null) continue;
                    String gName = g.optString("name", "").trim();
                    if (gName.isEmpty()) continue;
                    String kind = g.optString("kind", "");
                    if ("software".equals(kind)) continue;
                    if (gpuText.length() > 0) gpuText.append(", ");
                    gpuText.append(gName);
                    if ("integrated".equals(kind)) gpuText.append(" (内蔵)");
                    else if ("discrete".equals(kind)) gpuText.append(" (専用)");
                }
            }
            JSONObject mem = new JSONObject(memory(context));
            long ramTotalMiB = mem.optLong("total", 0L) >> 20;
            out.put("name", clip(devName, 80));
            out.put("os", clip(os, 40));
            out.put("cpu", clip(cpu, 80));
            out.put("gpu", clip(gpuText.toString(), 160));
            out.put("ramTotal", ramTotalMiB);
            out.put("threads", Runtime.getRuntime().availableProcessors());
        } catch (JSONException | RuntimeException ignored) {}
        String text = out.toString().replace('\n', ' ').replace('\r', ' ');
        if (text.getBytes(java.nio.charset.StandardCharsets.UTF_8).length > 960) {
            try {
                out.put("gpu", clip(out.optString("gpu", ""), 64));
                out.put("cpu", clip(out.optString("cpu", ""), 48));
                out.put("name", clip(out.optString("name", ""), 48));
                text = out.toString().replace('\n', ' ').replace('\r', ' ');
            } catch (JSONException ignored) {}
        }
        return text;
    }

    private static String clip(String value, int maxChars) {
        if (value == null || value.length() <= maxChars) return value == null ? "" : value;
        int end = maxChars;
        if (end > 0 && Character.isHighSurrogate(value.charAt(end - 1))) end--;
        return value.substring(0, end);
    }

    private static String name(String value) {
        if (value == null) return "";
        value = value.trim();
        if (value.matches("0+") || "unknown".equalsIgnoreCase(value)
            || "none".equalsIgnoreCase(value) || "n/a".equalsIgnoreCase(value)
            || "not specified".equalsIgnoreCase(value)) return "";
        return value;
    }

    static String rendererKind(String gpu) {
        String lower = gpu.toLowerCase(Locale.ROOT);
        if (lower.contains("swiftshader") || lower.contains("llvmpipe") || lower.contains("lavapipe")) return "software";
        if (lower.startsWith("adreno") || lower.startsWith("mali-")
                || lower.startsWith("immortalis-") || lower.startsWith("samsung xclipse")
                || lower.startsWith("xclipse") || lower.startsWith("powervr"))
            return "integrated";
        return null;
    }

    private static String cpu() {
        if (Build.VERSION.SDK_INT >= 31) {
            String soc = socName(Build.SOC_MANUFACTURER, Build.SOC_MODEL);
            if (!soc.isEmpty()) return soc;
        }
        try (BufferedReader reader = new BufferedReader(new FileReader("/proc/cpuinfo"))) {
            return cpuName(reader);
        } catch (IOException | SecurityException ignored) {
            return "";
        }
    }

    static String socName(String manufacturer, String chip) {
        String model = name(chip), maker = name(manufacturer);
        if (model.isEmpty() || maker.isEmpty() || model.regionMatches(true, 0, maker, 0, maker.length()))
            return model;
        return maker + " " + model;
    }

    static String cpuName(BufferedReader reader) throws IOException {
        String model = "";
        String line;
        while ((line = reader.readLine()) != null) {
            int sep = line.indexOf(':');
            if (sep <= 0) continue;
            String key = line.substring(0, sep).trim();
            String value = name(line.substring(sep + 1));
            if ("Hardware".equals(key) && !value.isEmpty()) return value;
            if (model.isEmpty() && ("model name".equals(key) || "Processor".equals(key))) model = value;
        }
        return model;
    }

    static Set<String> memoryParts(File tree) {
        Set<String> parts = new LinkedHashSet<>();
        try {
            File[] nodes = tree.listFiles();
            if (nodes == null) return parts;
            for (File node : nodes) {
                if (!node.getName().matches("memory(@[0-9a-fA-F,]+)?")) continue;
                try (BufferedReader r = new BufferedReader(new FileReader(new File(node, "part-number")))) {
                    String part = name(r.readLine());
                    if (!part.isEmpty()) parts.add(part);
                } catch (IOException ignored) {}
            }
        } catch (SecurityException ignored) {}
        return parts;
    }

    // A tiny off-screen ES context gives the platform's renderer name even
    // before a model has been installed. Run on a dedicated background thread.
    private static String renderer() {
        EGLDisplay display = EGL14.eglGetDisplay(EGL14.EGL_DEFAULT_DISPLAY);
        int[] version = new int[2];
        if (display == EGL14.EGL_NO_DISPLAY || !EGL14.eglInitialize(display, version, 0, version, 1))
            return "";
        EGLContext context = EGL14.EGL_NO_CONTEXT;
        EGLSurface surface = EGL14.EGL_NO_SURFACE;
        try {
            int[] attrs = { EGL14.EGL_RENDERABLE_TYPE, EGL14.EGL_OPENGL_ES2_BIT,
                EGL14.EGL_SURFACE_TYPE, EGL14.EGL_PBUFFER_BIT, EGL14.EGL_NONE };
            EGLConfig[] configs = new EGLConfig[1];
            int[] count = new int[1];
            if (!EGL14.eglChooseConfig(display, attrs, 0, configs, 0, 1, count, 0) || count[0] == 0)
                return "";
            context = EGL14.eglCreateContext(display, configs[0], EGL14.EGL_NO_CONTEXT,
                new int[] { EGL14.EGL_CONTEXT_CLIENT_VERSION, 2, EGL14.EGL_NONE }, 0);
            if (context == EGL14.EGL_NO_CONTEXT) return "";
            surface = EGL14.eglCreatePbufferSurface(display, configs[0],
                new int[] { EGL14.EGL_WIDTH, 1, EGL14.EGL_HEIGHT, 1, EGL14.EGL_NONE }, 0);
            if (surface == EGL14.EGL_NO_SURFACE ||
                    !EGL14.eglMakeCurrent(display, surface, surface, context)) return "";
            return name(GLES20.glGetString(GLES20.GL_RENDERER));
        } finally {
            EGL14.eglMakeCurrent(display, EGL14.EGL_NO_SURFACE, EGL14.EGL_NO_SURFACE, EGL14.EGL_NO_CONTEXT);
            if (surface != EGL14.EGL_NO_SURFACE) EGL14.eglDestroySurface(display, surface);
            if (context != EGL14.EGL_NO_CONTEXT) EGL14.eglDestroyContext(display, context);
            // Do not call eglTerminate(EGL_DEFAULT_DISPLAY): it is shared with HWUI/WebView in the UI process.
            EGL14.eglReleaseThread();
        }
    }
}
