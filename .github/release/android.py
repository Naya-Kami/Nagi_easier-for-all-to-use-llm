"""Exercise both release packages on a clean Android emulator with a disposable test key."""
import hashlib
import re
import os
import secrets
import subprocess
import tempfile
import time
import xml.etree.ElementTree as ET
from pathlib import Path


def run(*args):
    return subprocess.check_output(args, text=True, timeout=150).strip()


def shell(*args):
    return run("adb", "shell", *args)


def wait_for(label, press=False):
    # Android's accessibility service can take a moment to expose a new WebView.
    last = []
    seen = set()
    for attempt in range(9):
        try:
            destination = "/sdcard/nagi-" + str(time.monotonic_ns()) + ".xml"
            output = shell("uiautomator", "dump", destination)
            if destination not in output:
                time.sleep(0.4)
                continue
            root = ET.fromstring(shell("cat", destination))
        except (ET.ParseError, subprocess.CalledProcessError):
            continue
        last = []
        candidates = []
        for node in root.iter("node"):
            text = node.get("text", "") + " " + node.get("content-desc", "")
            if text.strip():
                last.append(text.strip()[:65])
            if "".join(label.split()) in "".join(text.split()):
                x, y, right, bottom = map(int, re.findall(r"\d+", node.get("bounds", "")))
                if right <= x or bottom <= y:
                    continue
                exact = text.strip() == label
                is_button = 2 if node.get("class") == "android.widget.Spinner" else int(node.get("clickable") == "true")
                candidates.append((exact, is_button, text.strip(), (x + right) // 2, (y + bottom) // 2))
        if candidates:
            _, _, title, x, y = max(candidates)
            print("Tap" if press else "Found", label, title[:60], x, y, flush=True)
            if press:
                shell("input", "tap", str(x), str(y))
            return
        key = tuple(last[:30])
        if key not in seen:
            print("Looking for", label, "on", key, flush=True)
            seen.add(key)
        time.sleep(0.6)
    raise AssertionError((label, last[:26]))


def open_app(package, home="Nagiへようこそ"):
    result = shell("am", "start", "-W", "-n", package + "/jp.nagi.chat.Main")
    assert "Status: ok" in result, result
    print(result.splitlines()[0], flush=True)
    wait_for(home)


def install(edition, package, folder, key, version):
    name = "Nagi-" + edition + "-" + version
    unsigned = Path(name + "-unsigned.apk")
    old = hashlib.sha256(unsigned.read_bytes()).hexdigest()
    signed = folder / (name + ".apk")
    run("apksigner", "sign", "--ks", key, "--ks-pass", "env:NAGI_TEMP_PASSWORD", "--out", signed, unsigned)
    run("apksigner", "verify", "--min-sdk-version", "28", signed)
    run("zipalign", "-c", "-P", "16", "4", signed)
    assert hashlib.sha256(unsigned.read_bytes()).hexdigest() == old
    assert "Success" in run("adb", "install", "-r", "-g", signed)
    manifest = shell("dumpsys", "package", package)
    code = "20" if version == "2.0.0" else "21"
    assert "versionCode=" + code + " " in manifest and "versionName=" + version in manifest


def test(edition, package, folder, key):
    upgrade = os.getenv("TEST_UPGRADE") == "1"
    print("Testing", edition, package, flush=True)
    if upgrade:
        install(edition, package, folder, key, "2.0.0")
        home = "モデルを選択" if edition == "4B" else "モデルを登録"
        open_app(package, home)
        wait_for("生成設定", True)
        wait_for("設定を保存")
        wait_for("チャット", True)
        # Android's WebView exposes a collapsed HTML select by label only.
        # Its numeric options are accessible after opening the spinner.
        wait_for("返答の長さの上限", True)
        wait_for("256 トークン", True)
        wait_for("設定を保存", True)
        wait_for(home)
        shell("am", "force-stop", package)
        print("2.0.0 saved the non-default reply budget", flush=True)
    install(edition, package, folder, key, "2.0.1")
    open_app(package)
    print("Install, launch, native bridge, and home screen OK", flush=True)
    wait_for("表示と入力", True)
    wait_for("会話の文字サイズ")
    wait_for("ダーク", True)
    wait_for("設定を保存", True)
    wait_for("Nagiへようこそ")
    shell("am", "force-stop", package)
    open_app(package)
    wait_for("生成設定", True)
    wait_for("設定を保存")
    if upgrade:
        # This text is populated from the selected value, uniquely for 256.
        wait_for("短めの回答向け")
        print("Same-key upgrade 2.0.0 -> 2.0.1 preserved the old setting", flush=True)
    shell("input", "keyevent", "KEYCODE_BACK")
    wait_for("Nagiへようこそ")
    assert shell("pidof", package)
    shell("am", "force-stop", package)
    print("Display controls, restart, settings and Android Back OK", flush=True)


with tempfile.TemporaryDirectory() as tmp:
    folder = Path(tmp)
    key = folder / "test-only.jks"
    os.environ["NAGI_TEMP_PASSWORD"] = secrets.token_hex(20)
    run("keytool", "-genkeypair", "-alias", "test-only", "-keystore", key,
        "-storepass:env", "NAGI_TEMP_PASSWORD", "-keypass:env", "NAGI_TEMP_PASSWORD",
        "-keyalg", "RSA", "-keysize", "2048", "-validity", "2", "-dname", "CN=Release Test Only")
    print("Android", shell("getprop", "ro.build.version.release"), shell("getprop", "ro.product.cpu.abi"), flush=True)
    test("4B", "jp.nagi.chat", folder, key)
    test("Lite", "jp.nagi.chat.lite", folder, key)
print("Both packages verified. Temporary keys and signed test copies removed.")
