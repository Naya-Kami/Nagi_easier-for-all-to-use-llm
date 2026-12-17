"""Small synthetic rank-four weights for local integration tests only."""
import json
import random
import struct
import sys
from pathlib import Path

out = Path(sys.argv[1])
out.mkdir(exist_ok=True, parents=True)
rng = random.Random(529)

def string(value):
    return struct.pack('<Q', len(value))+value.encode('ascii')

def tensor(count):
    return b''.join(struct.pack('<e', rng.uniform(-0.02,0.02)) for _ in range(count))

def gguf(arch, name):
    header = b'GGUF' + struct.pack('<IQQ', 3, 2, 4)
    for k,v in [('general.type','adapter'), ('general.architecture',arch), ('adapter.type','lora')]:
        header += string(k) + struct.pack('<I',8) + string(v)
    header += string('adapter.lora.alpha') + struct.pack('<If',6,4.0)
    data = bytearray()
    for matrix,a,b in [('a',1024,4),('b',4,2048)]:
        header += string('blk.0.attn_q.weight.lora_'+matrix) + struct.pack('<IQQIQ',2,a,b,1,len(data))
        data.extend(tensor(a*b))
    (out/name).write_bytes(header.ljust((len(header)+31)//32*32,b'\0') + data)

def safetensors():
    meta = {'__metadata__':{'ss_base_model_version':'sd_v1'}}
    data = bytearray()
    for matrix,a,b in [('down',4,320),('up',320,4)]:
        start = len(data)
        data.extend(tensor(a*b))
        key = 'lora_unet_down_blocks_0_attentions_0_transformer_blocks_0_attn1_to_q.lora_'+matrix+'.weight'
        meta[key] = {'dtype':'F16','shape':[a,b],'data_offsets':[start,len(data)]}
    header = json.dumps(meta).encode()
    header = header.ljust((len(header)+7)//8*8,b' ')
    (out/'sd-test.safetensors').write_bytes(struct.pack('<Q',len(header)) + header + data)

gguf('qwen3','qwen-test.gguf')
gguf('llama','wrong-base.gguf')
safetensors()
