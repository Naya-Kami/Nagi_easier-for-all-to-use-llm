package jp.nagi.releasecheck;

import android.app.Activity;
import android.app.Instrumentation;
import android.app.UiAutomation;
import android.graphics.Rect;
import android.os.Bundle;
import android.os.SystemClock;
import android.util.Base64;
import android.view.InputDevice;
import android.view.KeyEvent;
import android.view.MotionEvent;
import android.view.accessibility.AccessibilityNodeInfo;
import java.nio.charset.StandardCharsets;
import java.util.ArrayDeque;

/** Keep a single accessibility session open throughout each test on older WebView builds. */
public final class Check extends Instrumentation {
    private UiAutomation ui;
    private String steps;
    private final StringBuilder log = new StringBuilder();

    @Override public void onCreate(Bundle args) {
        super.onCreate(args);
        steps = new String(Base64.decode(args.getString("steps"), Base64.DEFAULT), StandardCharsets.UTF_8);
        start();
    }

    @Override public void onStart() {
        Bundle result = new Bundle();
        try {
            ui = getUiAutomation();
            for (String step : steps.split("\n")) {
                if (step.equals("back")) {
                    for (int kind : new int[]{KeyEvent.ACTION_DOWN, KeyEvent.ACTION_UP}) {
                        if (!ui.injectInputEvent(new KeyEvent(kind, KeyEvent.KEYCODE_BACK), true)) {
                            throw new AssertionError("Back event was not delivered");
                        }
                    }
                    SystemClock.sleep(350);
                } else {
                    boolean tap = step.startsWith("+");
                    String label = step.substring(1);
                    Rect bounds = find(label);
                    log.append(tap ? "Tap " : "Found ").append(label).append(" ").append(bounds).append("\n");
                    if (tap) {
                        touch(bounds);
                        SystemClock.sleep(350);
                    }
                }
            }
            result.putString("log", log.toString());
            result.putString("end", "NAGI_SUCCESS");
            finish(Activity.RESULT_OK, result);
        } catch (Throwable error) {
            result.putString("log", log.toString());
            result.putString("error", android.util.Log.getStackTraceString(error));
            finish(Activity.RESULT_CANCELED, result);
        }
    }

    private static String labelOf(CharSequence value) {
        return value == null ? "" : value.toString().trim();
    }

    private Rect find(String query) {
        long deadline = SystemClock.uptimeMillis() + 25_000;
        String goal = query.replaceAll("\\s+", "");
        StringBuilder last = new StringBuilder();
        while (SystemClock.uptimeMillis() < deadline) {
            last.setLength(0);
            ArrayDeque<AccessibilityNodeInfo> queue = new ArrayDeque<>();
            AccessibilityNodeInfo root = ui.getRootInActiveWindow();
            if (root != null) queue.add(root);
            int best = -1;
            Rect result = null;
            while (!queue.isEmpty()) {
                AccessibilityNodeInfo node = queue.remove();
                for (int i = 0; i < node.getChildCount(); i++) {
                    AccessibilityNodeInfo child = node.getChild(i);
                    if (child != null) queue.add(child);
                }
                String label = (labelOf(node.getText()) + " " + labelOf(node.getContentDescription())).trim();
                if (label.isEmpty()) continue;
                if (last.length() < 700) last.append(label).append("/");
                if (!label.replaceAll("\\s+", "").contains(goal)) continue;
                Rect bounds = new Rect();
                node.getBoundsInScreen(bounds);
                if (bounds.isEmpty()) continue;
                boolean spinner = "android.widget.Spinner".equals(labelOf(node.getClassName()));
                int score = (query.equals(label) ? 4 : 0) + (spinner ? 2 : node.isClickable() ? 1 : 0);
                if (score > best || (score == best && bounds.top > result.top)) {
                    best = score;
                    result = bounds;
                }
            }
            if (result != null) return result;
            SystemClock.sleep(350);
        }
        throw new AssertionError("Missing " + query + " on " + last);
    }

    private void touch(Rect rect) {
        long down = SystemClock.uptimeMillis();
        for (int kind : new int[]{MotionEvent.ACTION_DOWN, MotionEvent.ACTION_UP}) {
            MotionEvent touch = MotionEvent.obtain(down, SystemClock.uptimeMillis(), kind,
                rect.centerX(), rect.centerY(), 0);
            touch.setSource(InputDevice.SOURCE_TOUCHSCREEN);
            boolean delivered = ui.injectInputEvent(touch, true);
            touch.recycle();
            if (!delivered) throw new AssertionError("Tap was not delivered");
            if (kind == MotionEvent.ACTION_DOWN) SystemClock.sleep(65);
        }
    }
}
