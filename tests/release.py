"""Check stable app identities and versions before packaging (Python 3.11+)."""
from pathlib import Path
import re
import tomllib
import xml.etree.ElementTree as ET

root = Path(__file__).resolve().parents[1]


def read(path):
    return (root / path).read_text(encoding="utf-8")


def require(path, text):
    if text not in read(path):
        raise ValueError(f"{path} is missing {text!r}")


version = tomllib.loads(read("Cargo.toml"))["package"]["version"]
if not re.fullmatch(r"\d+\.\d+\.\d+", version):
    raise ValueError(f"Expected a stable version, got {version}")
for folder in ("", "desktop/"):
    manifest = tomllib.loads(read(folder + "Cargo.toml"))
    lock = tomllib.loads(read(folder + "Cargo.lock"))
    for package in [manifest["package"], *lock["package"]]:
        if package["name"] in ("nagi", "nagi-desktop") and package["version"] != version:
            raise ValueError(f"Version mismatch in {folder} for {package['name']}")

android = "{http://schemas.android.com/apk/res/android}"
code = None
for suffix, package, label in [
    ("", "jp.nagi.chat", "Nagi 4B"),
    ("-Lite", "jp.nagi.chat.lite", "Nagi Lite"),
]:
    path = f"AndroidManifest{suffix}.xml"
    manifest = ET.parse(root / path).getroot()
    app = manifest.find("application")
    if manifest.get("package") != package or app.get(android + "label") != label:
        raise ValueError(f"{path} has the wrong application identity")
    current = int(manifest.get(android + "versionCode"))
    if current <= 20 or (code is not None and current != code) or manifest.get(android + "versionName") != version:
        raise ValueError(f"{path} has the wrong version")
    code = current
    require("tests/verify-apk.sh", f"pkg={package}; label='{label}'")

for platform in ("build-linux", "build-windows", "build-macos", "package-macos-source"):
    path = f"desktop/{platform}.sh"
    require(path, f'VERSION="{version}"')
    if "preview" in read(path).lower() or "試験版" in read(path):
        raise ValueError(f"{path} still targets the preview")
require("README.md", f"Nagi {version}（ビルド{code}）")
require("README.md", f"/tree/v{version})")
require("README.md", f'Nagi-$edition-{version}"')
require("desktop/build-linux.sh", f"Nagi {version} for Linux")
require("desktop/build-windows.sh", f"Nagi {version} for Windows")
require("desktop/package-macos-source.sh", f"Nagi {version} for macOS")
require("desktop/package-macos-source.sh", f"Nagi-{version}-macos-source.tar.gz")
require("desktop/build-macos.sh", "<string>jp.nagi.chat</string>")
require("desktop/src/bridge.js", f"version: () => '{version}'")
require("desktop/src/main.rs", f"Nagi Desktop {version} (build {code})")
require("desktop/src/bridge.js", f"buildNumber: () => {code}")
require("desktop/build-macos.sh", f"<string>{code}</string>")
require("desktop/win/nagi.manifest", f'version="{version}.0"')
for path in ("desktop/win/nagi.rc", "desktop/win/worker.rc"):
    require(path, "FILEFLAGS 0x0L")
    for key in ("FileVersion", "ProductVersion"):
        revision = code if key == "FileVersion" and path.endswith("nagi.rc") else 0
        label_version = f"{version}.{revision}" if revision else version
        require(path, f'{key.upper()} {version.replace(".", ",")},{revision}')
        require(path, f'VALUE "{key}", "{label_version}\\0"')
print(f"Nagi {version} release metadata matches (Android versionCode {code})")
