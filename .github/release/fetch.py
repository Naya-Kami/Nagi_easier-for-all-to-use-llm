"""Fetch the exact shipped archive, verify it before launching any code."""
from pathlib import Path
import hashlib
import os
import subprocess
import sys
import zipfile

root = Path(__file__).parent
base = "https://raw.githubusercontent.com/Naya-Kami/Nagi_easier-for-all-to-use-llm/a0647a83225f37ed89fae17d53c714fc075fd4be/downloads/v2.0.1/"
checksums = {path: digest for digest, path in (line.split() for line in (root / "SHA256SUMS.txt").read_text().splitlines())}


def run(*args):
    subprocess.run(args, check=True)


def fetch(path):
    digest = checksums[path]
    name = Path(path).name
    run("curl", "--fail", "-sSL", "--retry", "4", "--connect-timeout", "30", base + path, "-o", name)
    if hashlib.sha256(Path(name).read_bytes()).hexdigest() != digest:
        raise ValueError("Release checksum mismatch for " + name)
    print(name, "OK", flush=True)
    return name


if __name__ == "__main__":
    target = sys.argv[1]
    if target == "android":
        for edition in ("4B", "Lite"):
            fetch("android/Nagi-" + edition + "-2.0.1-unsigned.apk")
        sys.exit(0)
    archive = fetch(target)
    if sys.platform == "darwin":
        run("ditto", "-x", "-k", archive, ".")
        run("codesign", "--verify", "--deep", "--strict", "Nagi.app")
        app = Path("Nagi.app/Contents/MacOS/nagi")
    elif os.name == "nt":
        with zipfile.ZipFile(archive) as package:
            package.extractall()
        app = Path(archive[:-4]) / "Nagi.exe"
    else:
        run("tar", "xzf", archive)
        app = Path(archive[:-7]) / "nagi"
    assert app.is_file()
    # Both CPU workers must load without extras and reject an empty job.
    for worker in ("nagi-llama", "nagi-sd"):
        binary = app.resolve().with_name(worker + app.suffix)
        status = subprocess.run([binary], input=b"END\n", timeout=45)
        if status.returncode != 1:
            raise RuntimeError(f"{binary.name}: unexpected result {status.returncode}")
        print(binary.name, "loaded and rejected an empty job")
    with open(os.environ["GITHUB_ENV"], "a") as env:
        print("NAGI_EXE=" + str(app.resolve()), file=env)
