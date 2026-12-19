"""Write tiny picker inputs to a new directory. None is a usable model."""
import json
import struct
import sys
from pathlib import Path


def tensor(name):
    data = {name: {"dtype": "F16", "shape": [1], "data_offsets": [0, 2]}}
    header = json.dumps(data, separators=(",", ":")).encode("ascii")
    header += b" " * (-len(header) % 8)
    return struct.pack("<Q", len(header)) + header + bytes(2)


if __name__ == "__main__":
    if len(sys.argv) != 2:
        raise SystemExit("usage: invalid_files.py new-directory")
    root = Path(sys.argv[1])
    root.mkdir(parents=True, exist_ok=False)
    samples = {
        "Broken.safetensors": struct.pack("<Q", 256) + b'{"broken":',
        "ChatOnly.gguf": b"GGUF" + struct.pack("<I", 3),
        "SDXL.safetensors": tensor("conditioner.embedders.1.model.weight"),
        "VideoModel.safetensors": tensor("model.diffusion_model.blocks.0.cross_attn.norm_k.weight"),
        "Unknown.safetensors": tensor("test.weight"),
    }
    for name, payload in samples.items():
        (root / name).write_bytes(payload)
