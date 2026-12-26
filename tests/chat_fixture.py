"""Create a small, untrained GGUF to exercise chat without downloading weights."""
import os
from pathlib import Path
import sys

import numpy as np

llama = Path(os.environ["ENGINES"]) / "llama"
sys.path.insert(0, str(llama / "gguf-py"))
import gguf

# Keep the pinned tokenizer, including byte fallbacks for Japanese input.
reader = gguf.GGUFReader(llama / "models" / "ggml-vocab-llama-spm.gguf")
writer = gguf.GGUFWriter(sys.argv[1], "llama")
for name, field in reader.fields.items():
    if name.startswith("tokenizer."):
        writer.add_key_value(name, field.contents(), field.types[0], sub_type=field.types[-1])

width = 128
hidden = 512
vocab = len(reader.fields["tokenizer.ggml.tokens"].data)
writer.add_name("Nagi synthetic test model")
writer.add_context_length(2048)
writer.add_embedding_length(width)
writer.add_block_count(1)
writer.add_feed_forward_length(hidden)
writer.add_head_count(4)
writer.add_head_count_kv(4)
writer.add_layer_norm_rms_eps(1e-5)
rng = np.random.default_rng(2026)


def matrix(name, rows, columns):
    data = rng.normal(0, 0.02, (rows, columns)).astype(np.float32)
    writer.add_tensor(name + ".weight", data)


for name in ("output_norm", "blk.0.attn_norm", "blk.0.ffn_norm"):
    writer.add_tensor(name + ".weight", np.ones(width, dtype=np.float32))
matrix("token_embd", vocab, width)
matrix("output", vocab, width)
for name in ("q", "k", "v", "output"):
    matrix("blk.0.attn_" + name, width, width)
matrix("blk.0.ffn_gate", hidden, width)
matrix("blk.0.ffn_up", hidden, width)
matrix("blk.0.ffn_down", width, hidden)
writer.write_header_to_file()
writer.write_kv_data_to_file()
writer.write_tensors_to_file()
writer.close()
