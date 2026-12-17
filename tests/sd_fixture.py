"""Build a synthetic SD 1.x checkpoint for integration tests without a download.

The file uses the real SD 1.5 shapes but random/sparse parameters. It exercises
the engine and LoRA path, and cannot be used to judge artwork. Needs numpy.
"""
import json
import math
import struct
import sys
import numpy as np

offset = 0
tensors = {}

def tensor(name, *shape):
    global offset
    end = offset + 2 * math.prod(shape)
    assert name not in tensors
    tensors[name] = dict(shape=shape, dtype='F16', data_offsets=[offset, end])
    offset = end

def weight(name, width, *rest, bias=True):
    tensor(name+'.weight', width, *rest)
    if bias:
        tensor(name+'.bias', width)

def conv(name, a, b, k=3):
    weight(name,b,a,k,k)

def attention(prefix, n):
    weight(prefix+'norm',n)
    conv(prefix+'proj_in',n,n,1)
    conv(prefix+'proj_out',n,n,1)
    block = prefix+'transformer_blocks.0.'
    for i in range(1,4):
        weight(block+'norm'+str(i),n)
    for i in range(1,3):
        layer = block+'attn'+str(i)+'.'
        for a in 'qkv':
            weight(layer+'to_'+a,n,n if i==1 or a=='q' else 768,bias=False)
        weight(layer+'to_out.0',n,n)
    weight(block+'ff.net.0.proj',8*n,n)
    weight(block+'ff.net.2',n,4*n)

def res(prefix, a, b):
    weight(prefix+'in_layers.0',a)
    conv(prefix+'in_layers.2',a,b)
    weight(prefix+'emb_layers.1',b,1280)
    weight(prefix+'out_layers.0',b)
    conv(prefix+'out_layers.3',b,b)
    if a!=b:
        conv(prefix+'skip_connection',a,b,1)

u = 'model.diffusion_model.'
weight(u+'time_embed.0',1280,320)
weight(u+'time_embed.2',1280,1280)
conv(u+'input_blocks.0.0',4,320)
stack=[320]
a=320
for i,b in enumerate([320,640,1280,1280]):
    for j in range(2):
        layer = u+'input_blocks.'+str(len(stack))+'.'
        res(layer+'0.',a,b)
        if i<3:
            attention(layer+'1.',b)
        stack.append(b)
        a=b
    if i<3:
        conv(u+'input_blocks.'+str(len(stack))+'.0.op',a,b)
        stack.append(b)
res(u+'middle_block.0.',a,a)
attention(u+'middle_block.1.',a)
res(u+'middle_block.2.',a,a)
for i,b in enumerate([1280,1280,640,320]):
    for j in range(3):
        layer = u+'output_blocks.'+str(3*i+j)+'.'
        res(layer+'0.',a+stack.pop(),b)
        if i>0:
            attention(layer+'1.',b)
        if j==2 and i<3:
            conv(layer+('1.' if i==0 else '2.')+'conv',b,b)
        a=b
weight(u+'out.0',320)
conv(u+'out.2',320,4)

te = 'cond_stage_model.transformer.text_model.'
tensor(te+'embeddings.token_embedding.weight',49408,768)
tensor(te+'embeddings.position_embedding.weight',77,768)
weight(te+'final_layer_norm',768)
for i in range(12):
    layer = te+'encoder.layers.'+str(i)+'.'
    for a in ('q','k','v','out'):
        weight(layer+'self_attn.'+a+'_proj',768,768)
    weight(layer+'layer_norm1',768)
    weight(layer+'layer_norm2',768)
    weight(layer+'mlp.fc1',3072,768)
    weight(layer+'mlp.fc2',768,3072)

def vae_block(prefix,a,b):
    weight(prefix+'norm1',a)
    weight(prefix+'norm2',b)
    conv(prefix+'conv1',a,b)
    conv(prefix+'conv2',b,b)
    if a!=b:
        conv(prefix+'nin_shortcut',a,b,1)

vae='first_stage_model.'
conv(vae+'post_quant_conv',4,4,1)
conv(vae+'quant_conv',8,8,1)
for decoder in (True,False):
    prefix=vae+('decoder.' if decoder else 'encoder.')
    a=512 if decoder else 128
    conv(prefix+'conv_in',4 if decoder else 3,a)
    vae_block(prefix+'mid.block_1.',512,512)
    vae_block(prefix+'mid.block_2.',512,512)
    weight(prefix+'mid.attn_1.norm',512)
    for k in ['q','k','v','proj_out']:
        conv(prefix+'mid.attn_1.'+k,512,512,1)
    for i in (range(3,-1,-1) if decoder else range(4)):
        b=[128,256,512,512][i]
        layer = prefix+('up.' if decoder else 'down.')+str(i)+'.'
        for j in range(3 if decoder else 2):
            vae_block(layer+'block.'+str(j)+'.',a,b)
            a=b
        if (i>0 if decoder else i<3):
            conv(layer+('upsample.conv' if decoder else 'downsample.conv'),a,b)
    weight(prefix+'norm_out',a)
    conv(prefix+'conv_out',a,3 if decoder else 8)
header=json.dumps(tensors,separators=(',',':')).encode()
header=header.ljust((len(header)+7)//8*8,b' ')
rng=np.random.default_rng(31)
with open(sys.argv[1],'wb') as f:
    f.write(struct.pack('<Q',len(header))+header)
    f.truncate(8+len(header)+offset)
    for name,t in tensors.items():
        shape=t['shape']
        if name.endswith('.bias') or (math.prod(shape)>2000000 and not name.startswith('first_stage_model.decoder.')):
            continue
        f.seek(8+len(header)+t['data_offsets'][0])
        if len(shape)==1:
            data=np.ones(shape,dtype='<f2')
        else:
            data=rng.standard_normal(shape,dtype=np.float32)*(.65/math.sqrt(math.prod(shape[1:])))
        f.write(data.astype('<f2').tobytes())
print(len(tensors),'tensors',offset,'bytes')
