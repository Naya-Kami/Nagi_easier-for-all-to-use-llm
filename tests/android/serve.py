"""Expose only explicit model files to a dedicated emulator. No external listener."""
import hashlib
import socketserver
import sys
from pathlib import Path

files = {}
for name in sys.argv[1:]:
    file = Path(name).resolve(strict=True)
    if not file.is_file() or file.suffix.lower() not in {".gguf", ".safetensors"}:
        raise ValueError("Only regular model files can be offered")
    if any(c in file.name for c in "\n\r\t"):
        raise ValueError("Invalid display name")
    key = hashlib.sha256(str(file).encode()).hexdigest()[:16]
    files[key] = file
if not files:
    raise SystemExit("usage: serve.py checkpoint.safetensors [more files...]")


class Handler(socketserver.StreamRequestHandler):
    def handle(self):
        key = self.rfile.readline(24).strip().decode("ascii", "ignore")
        if key == "list":
            for name, file in files.items():
                self.wfile.write(f"{name}\t{file.stat().st_size}\t{file.name}\n".encode())
        elif key in files:
            file = files[key]
            print("Reading", file.name, flush=True)
            try:
                with file.open("rb") as source:
                    count = self.connection.sendfile(source)
                    # ADB may drop the last buffered chunk if we close here.
                    # Wait for the other end to confirm the whole payload.
                    self.connection.settimeout(180)
                    if self.rfile.readline(24) == f"{count}\n".encode():
                        print("Complete", file.name, count, flush=True)
                    else:
                        print("Short read", file.name, flush=True)
            except (BrokenPipeError, ConnectionResetError, TimeoutError):
                print("Reader closed", file.name, flush=True)


class Server(socketserver.ThreadingTCPServer):
    allow_reuse_address = True
    daemon_threads = True


with Server(("127.0.0.1", 39492), Handler) as server:
    print("Ready for adb reverse", flush=True)
    server.serve_forever()
