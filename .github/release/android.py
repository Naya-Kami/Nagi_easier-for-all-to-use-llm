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
    for _ in range(10):
        try:
            shell("uiautomator", "dump", "/sdcard/nagi-test.xml")
            root = ET.fromstring(shell("cat", "/sdcard/nagi-test.xml"))
        except (ET.ParseError, subprocess.CalledProcessError):
            continue
        last = []
        for node in root.iter("node"):
            text = node.get("text", "") + " " + node.get("content-desc", "")
            if text.strip():
                last.append(text.strip()[:65])
            if label in text:
                x, y, right, bottom = map(int, re.findall(r"\d+", node.get("bounds", "")))
                if right <= x or bottom <= y:
                    continue
                if press:
                    shell("input", "tap", str((x + right) // 2), str((y + bottom) // 2))
                return
        time.sleep(0.6)
    raise AssertionError((label, last[:26]))


def open_app(package):
    result = shell("am", "start", "-W", "-n", package + "/jp.nagi.chat.Main")
    assert "Status: ok" in result, result
    wait_for("Nagiへようこそ")


def test(edition, package, folder, key):
    print("Testing", edition, package, flush=True)
    unsigned = Path("Nagi-" + edition + "-2.0.1-unsigned.apk")
    old = hashlib.sha256(unsigned.read_bytes()).hexdigest()
    signed = folder / (edition + ".apk")
    run("apksigner", "sign", "--ks", key, "--ks-pass", "env:NAGI_TEMP_PASSWORD", "--out", signed, unsigned)
    run("apksigner", "verify", "--min-sdk-version", "28", signed)
    run("zipalign", "-c", "-P", "16", "4", signed)
    assert hashlib.sha256(unsigned.read_bytes()).hexdigest() == old
    assert "Success" in run("adb", "install", "-r", "-g", signed)
    manifest = shell("dumpsys", "package", package)
    assert "versionCode=21 " in manifest and "versionName=2.0.1" in manifest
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
