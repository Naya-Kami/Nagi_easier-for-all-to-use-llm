//! Safetensors metadata only. We never map multi-GB weights into the UI process.
use crate::Result;
use serde_json::Value;
use std::io::Read;
use std::path::Path;

pub const MAX_HEADER: usize = 16 << 20;
const CORRUPT: &str = "Safetensorsのヘッダーが破損しているか、形式が正しくありません。";
const INCOMPLETE: &str =
    "ファイルが途中で切れているか、重みのサイズが一致しません。再取得してください。";
type Shape = Vec<u64>;

pub struct Header {
    shapes: std::collections::HashMap<String, Shape>,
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
        let root: Value = serde_json::from_slice(raw).map_err(|_| CORRUPT)?;
        let obj = root.as_object().ok_or(CORRUPT)?;
        let mut spans = Vec::new();
        let mut shapes = std::collections::HashMap::new();
        for (key, tensor) in obj {
            if key == "__metadata__" {
                if !tensor.is_object() {
                    return Err(CORRUPT);
                }
                continue;
            }
            if key.is_empty() || key.len() > 4096 || key.contains('\0') {
                return Err(CORRUPT);
            }
            let width: u64 = match tensor["dtype"].as_str().ok_or(CORRUPT)? {
                "BOOL" | "U8" | "I8" | "F8_E4M3" | "F8_E5M2" | "F8_E8M0" => 1,
                "F16" | "BF16" | "I16" | "U16" => 2,
                "F32" | "I32" | "U32" => 4,
                "F64" | "I64" | "U64" => 8,
                _ => return Err("この画像モデルのデータ型には対応していません。"),
            };
            let dims = tensor["shape"].as_array().ok_or(CORRUPT)?;
            if dims.len() > 8 {
                return Err(CORRUPT);
            }
            let mut shape = Vec::with_capacity(dims.len());
            let mut size = width;
            for d in dims {
                let v = d.as_u64().ok_or(CORRUPT)?;
                if v > i32::MAX as u64 {
                    return Err(CORRUPT);
                }
                size = size.checked_mul(v).ok_or(CORRUPT)?;
                shape.push(v);
            }
            let [start, end] = tensor["data_offsets"].as_array().ok_or(CORRUPT)?.as_slice() else {
                return Err(CORRUPT);
            };
            let start = start.as_u64().ok_or(CORRUPT)?;
            let end = end.as_u64().ok_or(CORRUPT)?;
            if start.checked_add(size) != Some(end) {
                return Err(INCOMPLETE);
            }
            spans.push((start, end));
            shapes.insert(key.to_owned(), shape);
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
        Ok(Self { shapes, size })
    }

    pub fn names(&self) -> impl Iterator<Item = &str> {
        self.shapes.keys().map(String::as_str)
    }
    pub fn shape(&self, name: &str) -> Option<&[u64]> {
        self.shapes.get(name).map(Vec::as_slice)
    }
    pub fn has(&self, name: &str) -> bool {
        self.shapes.contains_key(name)
    }
    pub fn starts(&self, prefix: &str) -> bool {
        self.names().any(|key| key.starts_with(prefix))
    }
}
