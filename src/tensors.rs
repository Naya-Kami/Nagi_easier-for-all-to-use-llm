//! Model tensor metadata only (Safetensors and GGUF).
//! We never map multi-GB weights into the UI process.
use crate::Result;
use serde::de::{Error, MapAccess, Visitor};
use serde::{Deserialize, Deserializer};
use std::collections::HashMap;
use std::io::{BufReader, Read};
use std::path::Path;

pub const MAX_HEADER: usize = 16 << 20;
pub const GGUF_MAGIC: [u8; 4] = *b"GGUF";
const CORRUPT: &str = "Safetensorsのヘッダーが破損しているか、形式が正しくありません。";
const GGUF_CORRUPT: &str = "GGUFのヘッダーが破損しているか、形式が正しくありません。";
const INCOMPLETE: &str =
    "ファイルが途中で切れているか、重みのサイズが一致しません。再取得してください。";
type Shape = Vec<u64>;

#[derive(Deserialize)]
struct Tensor {
    dtype: String,
    shape: Shape,
    data_offsets: [u64; 2],
}

// JSON objects normally keep only the last occurrence of a key. Safetensors
// forbids duplicate names. Reject them even if the last offsets look valid.
struct TensorMap;
impl<'de> Visitor<'de> for TensorMap {
    type Value = HashMap<String, Tensor>;
    fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.write_str("a Safetensors header")
    }
    fn visit_map<M: MapAccess<'de>>(
        self,
        mut map: M,
    ) -> std::result::Result<Self::Value, M::Error> {
        let mut tensors = HashMap::new();
        let mut metadata = false;
        while let Some(key) = map.next_key::<String>()? {
            if key == "__metadata__" {
                if metadata {
                    return Err(M::Error::duplicate_field("__metadata__"));
                }
                map.next_value::<HashMap<String, serde_json::Value>>()?;
                metadata = true;
                continue;
            }
            if key.is_empty()
                || key.len() > 4096
                || key.contains('\0')
                || tensors.contains_key(&key)
            {
                return Err(M::Error::custom("invalid or duplicate tensor name"));
            }
            tensors.insert(key, map.next_value::<Tensor>()?);
        }
        Ok(tensors)
    }
}

const GGUF_WIDTHS: [u64; 13] = [1, 1, 2, 2, 4, 4, 4, 1, 0, 0, 8, 8, 8];
// Matches GGML / stable-diffusion.cpp SD_TYPE_* enum (0..=44).
const GGML_BLOCK_BYTES: [u64; 45] = [
    4, 2, 18, 20, 0, 0, 22, 24, 34, 36, 84, 110, 144, 176, 210, 292, 66, 74, 98, 50, 18, 110, 82,
    136, 1, 2, 4, 8, 8, 56, 2, 0, 0, 0, 54, 66, 0, 0, 0, 17, 36, 18, 18, 1, 1,
];
const GGML_BLOCK_SIZES: [u64; 45] = [
    1, 1, 32, 32, 0, 0, 32, 32, 32, 32, 256, 256, 256, 256, 256, 256, 256, 256, 256, 256, 32, 256,
    256, 256, 1, 1, 1, 1, 1, 256, 1, 0, 0, 0, 256, 256, 0, 0, 0, 32, 64, 128, 64, 1, 1,
];

fn ggml_type_layout(typ: u32) -> Result<(u64, u64)> {
    if typ == 143 {
        return Ok((128, 28));
    }
    let idx = usize::try_from(typ)
        .map_err(|_| "この量子化形式には対応していません。別のGGUFを選んでください。")?;
    if idx >= GGML_BLOCK_BYTES.len() || GGML_BLOCK_BYTES[idx] == 0 {
        return Err("この量子化形式には対応していません。別のGGUFを選んでください。");
    }
    Ok((GGML_BLOCK_SIZES[idx], GGML_BLOCK_BYTES[idx]))
}

struct GgufCursor<'a> {
    data: &'a [u8],
    pos: usize,
}

impl<'a> GgufCursor<'a> {
    fn new(data: &'a [u8]) -> Self {
        Self { data, pos: 0 }
    }
    fn read_bytes(&mut self, n: usize) -> Result<&'a [u8]> {
        let end = self.pos.checked_add(n).ok_or(GGUF_CORRUPT)?;
        if end > self.data.len() {
            return Err(INCOMPLETE);
        }
        let slice = &self.data[self.pos..end];
        self.pos = end;
        Ok(slice)
    }
    fn read_u16(&mut self) -> Result<u16> {
        let b = self.read_bytes(2)?;
        Ok(u16::from_le_bytes([b[0], b[1]]))
    }
    fn read_u32(&mut self) -> Result<u32> {
        let b = self.read_bytes(4)?;
        Ok(u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    }
    fn read_u64(&mut self) -> Result<u64> {
        let b = self.read_bytes(8)?;
        Ok(u64::from_le_bytes([
            b[0], b[1], b[2], b[3], b[4], b[5], b[6], b[7],
        ]))
    }
    fn read_str(&mut self, max_len: usize) -> Result<String> {
        let n = usize::try_from(self.read_u64()?).map_err(|_| GGUF_CORRUPT)?;
        if n > max_len {
            return Err(GGUF_CORRUPT);
        }
        let raw = self.read_bytes(n)?;
        Ok(String::from_utf8_lossy(raw).into_owned())
    }
    fn skip(&mut self, n: u64) -> Result<()> {
        let n = usize::try_from(n).map_err(|_| GGUF_CORRUPT)?;
        self.read_bytes(n)?;
        Ok(())
    }
    fn skip_value(&mut self, typ: u32, count: u64, depth: u32) -> Result<()> {
        let idx = usize::try_from(typ).map_err(|_| GGUF_CORRUPT)?;
        if idx >= GGUF_WIDTHS.len() || depth > 4 {
            return Err(GGUF_CORRUPT);
        }
        if GGUF_WIDTHS[idx] > 0 {
            let bytes = count.checked_mul(GGUF_WIDTHS[idx]).ok_or(GGUF_CORRUPT)?;
            self.skip(bytes)
        } else {
            if count > 4_000_000 {
                return Err(GGUF_CORRUPT);
            }
            for _ in 0..count {
                if idx == 8 {
                    let s = self.read_u64()?;
                    self.skip(s)?;
                } else {
                    let inner_type = self.read_u32()?;
                    let inner_n = self.read_u64()?;
                    self.skip_value(inner_type, inner_n, depth + 1)?;
                }
            }
            Ok(())
        }
    }
}

/// Stream-read a bounded GGUF header (metadata + tensor table) without touching weight data.
pub fn read_gguf_header_stream<R: Read>(reader: &mut R, limit: usize) -> Result<Vec<u8>> {
    struct Recorder<'a, R: Read> {
        inner: &'a mut R,
        buf: Vec<u8>,
        limit: usize,
    }
    impl<R: Read> Recorder<'_, R> {
        fn read_exact_rec(&mut self, n: usize) -> Result<usize> {
            let start = self.buf.len();
            let end = start.checked_add(n).ok_or(GGUF_CORRUPT)?;
            if end > self.limit {
                return Err(GGUF_CORRUPT);
            }
            self.buf.resize(end, 0);
            self.inner
                .read_exact(&mut self.buf[start..end])
                .map_err(|_| INCOMPLETE)?;
            Ok(start)
        }
        fn read_u32(&mut self) -> Result<u32> {
            let s = self.read_exact_rec(4)?;
            Ok(u32::from_le_bytes([
                self.buf[s],
                self.buf[s + 1],
                self.buf[s + 2],
                self.buf[s + 3],
            ]))
        }
        fn read_u64(&mut self) -> Result<u64> {
            let s = self.read_exact_rec(8)?;
            Ok(u64::from_le_bytes([
                self.buf[s],
                self.buf[s + 1],
                self.buf[s + 2],
                self.buf[s + 3],
                self.buf[s + 4],
                self.buf[s + 5],
                self.buf[s + 6],
                self.buf[s + 7],
            ]))
        }
        fn skip_rec(&mut self, n: u64) -> Result<()> {
            let n = usize::try_from(n).map_err(|_| GGUF_CORRUPT)?;
            self.read_exact_rec(n)?;
            Ok(())
        }
        fn skip_value(&mut self, typ: u32, count: u64, depth: u32) -> Result<()> {
            let idx = usize::try_from(typ).map_err(|_| GGUF_CORRUPT)?;
            if idx >= GGUF_WIDTHS.len() || depth > 4 {
                return Err(GGUF_CORRUPT);
            }
            if GGUF_WIDTHS[idx] > 0 {
                let bytes = count.checked_mul(GGUF_WIDTHS[idx]).ok_or(GGUF_CORRUPT)?;
                self.skip_rec(bytes)
            } else {
                if count > 4_000_000 {
                    return Err(GGUF_CORRUPT);
                }
                for _ in 0..count {
                    if idx == 8 {
                        let s = self.read_u64()?;
                        self.skip_rec(s)?;
                    } else {
                        let inner_type = self.read_u32()?;
                        let inner_n = self.read_u64()?;
                        self.skip_value(inner_type, inner_n, depth + 1)?;
                    }
                }
                Ok(())
            }
        }
    }

    let mut rec = Recorder {
        inner: reader,
        buf: Vec::with_capacity(64 * 1024),
        limit,
    };
    let m = rec.read_exact_rec(4)?;
    if rec.buf[m..m + 4] != GGUF_MAGIC {
        return Err(GGUF_CORRUPT);
    }
    let version = rec.read_u32()?;
    if version != 2 && version != 3 {
        return Err("GGUF v2 または v3 を選んでください。");
    }
    let n_tensors = rec.read_u64()?;
    let n_kv = rec.read_u64()?;
    if n_tensors == 0 || n_tensors > 1_000_000 || n_kv > 100_000 {
        return Err(GGUF_CORRUPT);
    }
    for _ in 0..n_kv {
        let key_len = rec.read_u64()?;
        if key_len > 65535 {
            return Err(GGUF_CORRUPT);
        }
        rec.skip_rec(key_len)?;
        let typ = rec.read_u32()?;
        rec.skip_value(typ, 1, 0)?;
    }
    for _ in 0..n_tensors {
        let name_len = rec.read_u64()?;
        if name_len == 0 || name_len > 4096 {
            return Err(GGUF_CORRUPT);
        }
        rec.skip_rec(name_len)?;
        let n_dims = rec.read_u32()?;
        if n_dims > 5 {
            return Err(GGUF_CORRUPT);
        }
        rec.skip_rec(n_dims as u64 * 8)?;
        let _typ = rec.read_u32()?;
        let _off = rec.read_u64()?;
    }
    Ok(rec.buf)
}

pub struct Header {
    tensors: HashMap<String, Tensor>,
    pub size: u64,
    gguf: bool,
}

impl Header {
    pub fn read(path: &Path) -> Result<Self> {
        let mut f = std::fs::File::open(path).map_err(|_| "モデルのファイルを開けません。")?;
        let size = f.metadata().map_err(|_| CORRUPT)?.len();
        let mut head = [0u8; 8];
        f.read_exact(&mut head).map_err(|_| INCOMPLETE)?;
        if head[..4] == GGUF_MAGIC {
            let mut rest = BufReader::with_capacity(64 * 1024, f);
            let mut chained = std::io::Cursor::new(head).chain(&mut rest);
            let raw = read_gguf_header_stream(&mut chained, MAX_HEADER)?;
            return Self::parse_gguf(&raw, Some(size));
        }
        let n = u64::from_le_bytes(head);
        if n > MAX_HEADER as u64 || n < 2 || n + 8 > size {
            return Err(CORRUPT);
        }
        let mut bytes = vec![0; n as usize];
        f.read_exact(&mut bytes).map_err(|_| INCOMPLETE)?;
        Self::parse(&bytes, Some(size))
    }

    pub fn parse(raw: &[u8], length: Option<u64>) -> Result<Self> {
        if raw.len() >= 4 && raw[..4] == GGUF_MAGIC {
            return Self::parse_gguf(raw, length);
        }
        if raw.len() > MAX_HEADER || raw.first() != Some(&b'{') {
            return Err(CORRUPT);
        }
        let mut parser = serde_json::Deserializer::from_slice(raw);
        let tensors = parser.deserialize_map(TensorMap).map_err(|_| CORRUPT)?;
        parser.end().map_err(|_| CORRUPT)?;
        let mut spans = Vec::with_capacity(tensors.len());
        for tensor in tensors.values() {
            let width: u64 = match tensor.dtype.as_str() {
                "BOOL" | "I8" | "U8" | "F8_E4M3" | "F8_E5M2" => 1,
                "F16" | "BF16" | "I16" | "U16" => 2,
                "F32" | "I32" | "U32" => 4,
                "F64" | "I64" | "U64" => 8,
                _ => return Err("この画像モデルのデータ型には対応していません。"),
            };
            if tensor.shape.len() > 8 {
                return Err(CORRUPT);
            }
            let mut elems: u64 = 1;
            for &v in &tensor.shape {
                if v > i32::MAX as u64 {
                    return Err(CORRUPT);
                }
                elems = elems.checked_mul(v).ok_or(CORRUPT)?;
            }
            let size = width.checked_mul(elems).ok_or(CORRUPT)?;
            let [start, end] = tensor.data_offsets;
            if start.checked_add(size) != Some(end) {
                return Err(INCOMPLETE);
            }
            spans.push((start, end));
        }
        if spans.is_empty() {
            return Err("重みが入っていないファイルです。");
        }
        spans.sort_unstable();
        let mut cursor = 0;
        for (i, (start, end)) in spans.into_iter().enumerate() {
            if i == 0 {
                if start != 0 {
                    return Err("重みの位置が重複しているか、データに欠落があります。");
                }
            } else if start < cursor {
                return Err("重みの位置が重複しているか、データに欠落があります。");
            } else if start > cursor {
                let gap = start - cursor;
                if gap >= 64 || start % 16 != 0 {
                    return Err("重みの位置が重複しているか、データに欠落があります。");
                }
            }
            cursor = end;
        }
        let size = cursor.checked_add(raw.len() as u64 + 8).ok_or(CORRUPT)?;
        if cursor == 0 || size > i64::MAX as u64 || length.is_some_and(|n| n != size) {
            return Err(INCOMPLETE);
        }
        Ok(Self {
            tensors,
            size,
            gguf: false,
        })
    }

    fn parse_gguf(raw: &[u8], length: Option<u64>) -> Result<Self> {
        if raw.len() > MAX_HEADER || raw.len() < 24 || raw[..4] != GGUF_MAGIC {
            return Err(GGUF_CORRUPT);
        }
        let mut cur = GgufCursor::new(raw);
        let _magic = cur.read_u32()?;
        let version = cur.read_u32()?;
        if version != 2 && version != 3 {
            return Err("GGUF v2 または v3 を選んでください。");
        }
        let n_tensors = cur.read_u64()?;
        let n_kv = cur.read_u64()?;
        if n_tensors == 0 || n_tensors > 1_000_000 || n_kv > 100_000 {
            return Err(GGUF_CORRUPT);
        }
        let mut alignment = 32u64;
        let mut split = false;
        let mut kind = String::new();
        for _ in 0..n_kv {
            let key = cur.read_str(65535)?;
            let typ = cur.read_u32()?;
            if typ == 8 && key == "general.type" {
                kind = cur.read_str(65535)?;
            } else if key == "general.alignment" && typ == 4 {
                alignment = cur.read_u32()? as u64;
            } else if key == "split.count" {
                let parts: u64 = match typ {
                    0 => cur.read_bytes(1)?[0] as u64,
                    2 => cur.read_u16()? as u64,
                    4 => cur.read_u32()? as u64,
                    5 => {
                        let v = cur.read_u32()? as i32;
                        if v < 0 {
                            return Err(GGUF_CORRUPT);
                        }
                        v as u64
                    }
                    10 => cur.read_u64()?,
                    _ => return Err(GGUF_CORRUPT),
                };
                split |= parts > 1;
            } else {
                cur.skip_value(typ, 1, 0)?;
            }
        }
        if split {
            return Err("分割GGUFです。結合済みの単体ファイルを選んでください。");
        }
        if kind == "adapter" {
            return Err("LoRAファイルです。「LoRA」から追加してください。");
        }
        if alignment == 0 || alignment > 65536 || (alignment & (alignment - 1)) != 0 {
            return Err(GGUF_CORRUPT);
        }

        let cap = (n_tensors as usize).min(raw.len().saturating_sub(cur.pos) / 24);
        let mut tensors = HashMap::with_capacity(cap);
        let mut spans: Vec<(u64, u64)> = Vec::with_capacity(cap);
        for _ in 0..n_tensors {
            let name = cur.read_str(4096)?;
            if name.is_empty() || name.contains('\0') || tensors.contains_key(&name) {
                return Err(GGUF_CORRUPT);
            }
            let n_dims = cur.read_u32()?;
            if n_dims > 5 {
                return Err(GGUF_CORRUPT);
            }
            let mut ne = Vec::with_capacity(n_dims as usize);
            let mut elements = 1u64;
            for _ in 0..n_dims {
                let d = cur.read_u64()?;
                if d == 0 || d > i32::MAX as u64 {
                    return Err(GGUF_CORRUPT);
                }
                elements = elements.checked_mul(d).ok_or(GGUF_CORRUPT)?;
                ne.push(d);
            }
            let row = ne.first().copied().unwrap_or(1);
            let typ = cur.read_u32()?;
            let offset = cur.read_u64()?;
            let (block, block_bytes) = ggml_type_layout(typ)?;
            if row % block != 0 {
                return Err(GGUF_CORRUPT);
            }
            let nbytes = (elements / block)
                .checked_mul(block_bytes)
                .ok_or(GGUF_CORRUPT)?;
            let end = offset.checked_add(nbytes).ok_or(GGUF_CORRUPT)?;
            // Reverse GGML dimension order [ne0, ne1, ...] to match PyTorch/Safetensors
            // [..., ne1, ne0] so shared architecture validators work identically.
            ne.reverse();
            spans.push((offset, end));
            tensors.insert(
                name,
                Tensor {
                    dtype: format!("GGML_{typ}"),
                    shape: ne,
                    data_offsets: [offset, end],
                },
            );
        }
        if spans.is_empty() {
            return Err("重みが入っていないファイルです。");
        }
        spans.sort_unstable();
        let mut cursor = 0u64;
        for (start, end) in spans {
            if start < cursor {
                return Err("重みの位置が重複しているか、データに欠落があります。");
            }
            cursor = end;
        }
        if cur.pos != raw.len() {
            return Err(GGUF_CORRUPT);
        }
        let header_end = cur.pos as u64;
        let data_offset = header_end
            .checked_add(alignment - 1)
            .ok_or(GGUF_CORRUPT)?
            / alignment
            * alignment;
        let min_size = data_offset.checked_add(cursor).ok_or(GGUF_CORRUPT)?;
        if cursor == 0 || min_size > i64::MAX as u64 || length.is_some_and(|n| n < min_size) {
            return Err(INCOMPLETE);
        }
        Ok(Self {
            tensors,
            size: length.unwrap_or(min_size),
            gguf: true,
        })
    }

    pub fn is_gguf(&self) -> bool {
        self.gguf
    }
    pub fn names(&self) -> impl Iterator<Item = &str> {
        self.tensors.keys().map(String::as_str)
    }
    pub fn shape(&self, name: &str) -> Option<&[u64]> {
        self.tensors.get(name).map(|t| t.shape.as_slice())
    }
    pub fn has(&self, name: &str) -> bool {
        self.tensors.contains_key(name)
    }
    pub fn starts(&self, prefix: &str) -> bool {
        self.names().any(|key| key.starts_with(prefix))
    }
}
