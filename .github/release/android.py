"""Exercise both release packages on a clean Android emulator with a disposable test key."""
import hashlib
import base64
import os
import secrets
import subprocess
import tempfile
from pathlib import Path


def run(*args):
    return subprocess.check_output(args, text=True, timeout=150).strip()


def shell(*args):
    return run("adb", "shell", *args)


def check(package, *steps):
    result = shell("am", "start", "-W", "-n", package + "/jp.nagi.chat.Main")
    assert "Status: ok" in result, result
    encoded = base64.b64encode("\n".join(steps).encode()).decode("ascii")
    output = shell("am", "instrument", "-w", "-r", "-e", "steps", encoded, "jp.nagi.releasecheck/.Check")
    print(output, flush=True)
    assert "end=NAGI_SUCCESS" in output
    assert shell("pidof", package)
    shell("am", "force-stop", package)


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
        check(package, "?" + home, "+生成設定", "?設定を保存", "+チャット",
              "+返答の長さの上限", "+256 トークン", "+設定を保存", "?" + home)
        print("2.0.0 saved the non-default reply budget", flush=True)
    install(edition, package, folder, key, "2.0.1")
    check(package, "?Nagiへようこそ", "+表示と入力", "?会話の文字サイズ",
          "+ダーク", "+設定を保存", "?Nagiへようこそ")
    print("Install, launch, native bridge, and home screen OK", flush=True)
    saved = ["?短めの回答向け"] if upgrade else []
    check(package, "?Nagiへようこそ", "+生成設定", "?設定を保存", *saved,
          "back", "?Nagiへようこそ")
    if upgrade:
        print("Same-key upgrade 2.0.0 -> 2.0.1 preserved the old setting", flush=True)
    print("Display controls, restart, settings and Android Back OK", flush=True)


with tempfile.TemporaryDirectory() as tmp:
    folder = Path(tmp)
    key = folder / "test-only.jks"
    os.environ["NAGI_TEMP_PASSWORD"] = secrets.token_hex(20)
    run("keytool", "-genkeypair", "-alias", "test-only", "-keystore", key,
        "-storepass:env", "NAGI_TEMP_PASSWORD", "-keypass:env", "NAGI_TEMP_PASSWORD",
        "-keyalg", "RSA", "-keysize", "2048", "-validity", "2", "-dname", "CN=Release Test Only")
    run("bash", ".github/release/checker.sh", folder)
    assert "Success" in run("adb", "install", "-r", folder / "check.apk")
    print("Android", shell("getprop", "ro.build.version.release"), shell("getprop", "ro.product.cpu.abi"), flush=True)
    test("4B", "jp.nagi.chat", folder, key)
    test("Lite", "jp.nagi.chat.lite", folder, key)
print("Both packages verified. Temporary keys and signed test copies removed.")
