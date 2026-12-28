//! Safetensors metadata only. We never map multi-GB weights into the UI process.
use crate::Result;
use serde::de::{Error, MapAccess, Visitor};
use serde::{Deserialize, Deserializer};
use std::collections::HashMap;
use std::io::Read;
use std::path::Path;

pub const MAX_HEADER: usize = 16 << 20;
const CORRUPT: &str = "Safetensorsのヘッダーが破損しているか、形式が正しくありません。";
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

pub struct Header {
    tensors: HashMap<String, Tensor>,
    pub size: u64,
}

impl Header {
    pub fn read(path: &Path) -> Result<Self> {
        let mut f = std::fs::File::open(path).map_err(|_| "モデルのファイルを開けません。")?;
        let size = f.metadata().map_err(|_| CORRUPT)?.len();
        let mut len = [0u8; 8];
        f.read_exact(&mut len).map_err(|_| INCOMPLETE)?;
        let n = u64::from_le_bytes(len);
        if n > MAX_HEADER as u64 || n < 2 || n + 8 > size {
            return Err(CORRUPT);
        }
        let mut bytes = vec![0; n as usize];
        f.read_exact(&mut bytes).map_err(|_| INCOMPLETE)?;
        Self::parse(&bytes, Some(size))
    }

    pub fn parse(raw: &[u8], length: Option<u64>) -> Result<Self> {
        if raw.len() > MAX_HEADER || raw.first() != Some(&b'{') {
            return Err(CORRUPT);
        }
        let mut parser = serde_json::Deserializer::from_slice(raw);
        let tensors = parser.deserialize_map(TensorMap).map_err(|_| CORRUPT)?;
        parser.end().map_err(|_| CORRUPT)?;
        let mut spans = Vec::with_capacity(tensors.len());
        for tensor in tensors.values() {
            let (width, marker_only): (u64, bool) = match tensor.dtype.as_str() {
                "I8" | "U8" | "F8_E4M3" | "F8_E5M2" => (1, false),
                "F16" | "BF16" => (2, false),
                "F32" | "I32" => (4, false),
                "F64" | "I64" => (8, false),
                "BOOL" => (1, true),
                "I16" | "U16" => (2, true),
                "U32" => (4, true),
                "U64" => (8, true),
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
            if marker_only && elems > 1024 {
                return Err("この画像モデルのデータ型には対応していません。");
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
        for (start, end) in spans {
            if start != cursor {
                return Err("重みの位置が重複しているか、データに欠落があります。");
            }
            cursor = end;
        }
        let size = cursor.checked_add(raw.len() as u64 + 8).ok_or(CORRUPT)?;
        if cursor == 0 || size > i64::MAX as u64 || length.is_some_and(|n| n != size) {
            return Err(INCOMPLETE);
        }
        Ok(Self { tensors, size })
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
