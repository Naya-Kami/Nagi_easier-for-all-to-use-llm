use std::fs::File;
use std::io::{BufReader, Read};
use std::path::Path;

const MAX_HEADER: u64 = 128 << 20;
pub const SAFETENSORS_MAX_HEADER: u64 = 16 << 20;
const BAD: &str = "モデルの形式またはファイルサイズが正しくありません。";

const WIDTHS: [u64; 13] = [1, 1, 2, 2, 4, 4, 4, 1, 0, 0, 8, 8, 8];
const BLOCK_BYTES: [u64; 45] = [
    4, 2, 18, 20, 0, 0, 22, 24, 34, 36, 84, 110, 144, 176, 210, 292, 66, 74, 98, 50, 18, 110, 82,
    136, 1, 2, 4, 8, 8, 56, 2, 0, 0, 0, 54, 66, 0, 0, 0, 17, 36, 18, 18, 1, 1,
];
const BLOCK_SIZES: [u64; 45] = [
    1, 1, 32, 32, 0, 0, 32, 32, 32, 32, 256, 256, 256, 256, 256, 256, 256, 256, 256, 256, 32, 256,
    256, 256, 1, 1, 1, 1, 1, 256, 1, 0, 0, 0, 256, 256, 0, 0, 0, 32, 64, 128, 64, 1, 1,
];

struct GgufReader {
    reader: BufReader<File>,
    length: u64,
    position: u64,
    arch: String,
    kind: String,
    adapter: String,
    label: String,
    width: u32,
    layers: u32,
    alignment: u64,
    split: bool,
}

impl GgufReader {
    fn new(file: File, length: u64) -> Self {
        Self {
            reader: BufReader::with_capacity(64 * 1024, file),
            length,
            position: 0,
            arch: String::new(),
            kind: String::new(),
            adapter: String::new(),
            label: String::new(),
            width: 0,
            layers: 0,
            alignment: 32,
            split: false,
        }
    }

    fn bad() -> String {
        "GGUFのデータが不足しているか、形式が正しくありません。".to_string()
    }

    fn advance(&mut self, bytes: u64) -> Result<(), String> {
        let cap = self.length.min(MAX_HEADER);
        if bytes > cap.saturating_sub(self.position) {
            return Err(Self::bad());
        }
        self.position += bytes;
        Ok(())
    }

    fn read_u8(&mut self) -> Result<u8, String> {
        self.advance(1)?;
        let mut buf = [0u8; 1];
        self.reader.read_exact(&mut buf).map_err(|_| Self::bad())?;
        Ok(buf[0])
    }

    fn read_u16(&mut self) -> Result<u16, String> {
        self.advance(2)?;
        let mut buf = [0u8; 2];
        self.reader.read_exact(&mut buf).map_err(|_| Self::bad())?;
        Ok(u16::from_le_bytes(buf))
    }

    fn read_u32(&mut self) -> Result<u32, String> {
        self.advance(4)?;
        let mut buf = [0u8; 4];
        self.reader.read_exact(&mut buf).map_err(|_| Self::bad())?;
        Ok(u32::from_le_bytes(buf))
    }

    fn read_u64(&mut self) -> Result<u64, String> {
        self.advance(8)?;
        let mut buf = [0u8; 8];
        self.reader.read_exact(&mut buf).map_err(|_| Self::bad())?;
        Ok(u64::from_le_bytes(buf))
    }

    fn read_text(&mut self) -> Result<String, String> {
        let n = self.read_u64()?;
        if n > 65535 {
            return Err(Self::bad());
        }
        self.advance(n)?;
        let mut bytes = vec![0u8; n as usize];
        self.reader.read_exact(&mut bytes).map_err(|_| Self::bad())?;
        Ok(String::from_utf8_lossy(&bytes).into_owned())
    }

    fn skip(&mut self, mut n: u64) -> Result<(), String> {
        self.advance(n)?;
        let mut discard = [0u8; 8192];
        while n > 0 {
            let chunk = (n as usize).min(discard.len());
            self.reader
                .read_exact(&mut discard[..chunk])
                .map_err(|_| Self::bad())?;
            n -= chunk as u64;
        }
        Ok(())
    }

    fn ignore(&mut self, typ: u32, n: u64, depth: u32) -> Result<(), String> {
        let idx = usize::try_from(typ).map_err(|_| Self::bad())?;
        if idx >= WIDTHS.len() || depth > 4 {
            return Err(Self::bad());
        }
        if WIDTHS[idx] > 0 {
            let bytes = n.checked_mul(WIDTHS[idx]).ok_or_else(Self::bad)?;
            self.skip(bytes)
        } else {
            if n > 4_000_000 {
                return Err(Self::bad());
            }
            for _ in 0..n {
                if idx == 8 {
                    let s = self.read_u64()?;
                    self.skip(s)?;
                } else {
                    let inner_type = self.read_u32()?;
                    let inner_n = self.read_u64()?;
                    self.ignore(inner_type, inner_n, depth + 1)?;
                }
            }
            Ok(())
        }
    }

    fn metadata(&mut self) -> Result<(), String> {
        let key = self.read_text()?;
        let typ = self.read_u32()?;
        if typ == 8 {
            match key.as_str() {
                "general.architecture" => {
                    self.arch = self.read_text()?;
                    return Ok(());
                }
                "general.type" => {
                    self.kind = self.read_text()?;
                    return Ok(());
                }
                "general.size_label" => {
                    self.label = self.read_text()?;
                    return Ok(());
                }
                "adapter.type" => {
                    self.adapter = self.read_text()?;
                    return Ok(());
                }
                _ => {}
            }
        }
        if key == "split.count" {
            let parts: u64 = match typ {
                0 => self.read_u8()? as u64,
                2 => self.read_u16()? as u64,
                4 => self.read_u32()? as u64,
                5 => {
                    let v = self.read_u32()? as i32;
                    if v < 0 {
                        return Err(Self::bad());
                    }
                    v as u64
                }
                10 => self.read_u64()?,
                _ => return Err(Self::bad()),
            };
            self.split |= parts > 1;
            return Ok(());
        }
        if typ == 4 {
            match key.as_str() {
                "general.alignment" => {
                    self.alignment = self.read_u32()? as u64;
                    return Ok(());
                }
                "qwen35.embedding_length" => {
                    self.width = self.read_u32()?;
                    return Ok(());
                }
                "qwen35.block_count" => {
                    self.layers = self.read_u32()?;
                    return Ok(());
                }
                _ => {}
            }
        }
        self.ignore(typ, 1, 0)
    }

    fn tensor_end(&mut self, previous: u64) -> Result<u64, String> {
        let name_size = self.read_u64()?;
        if name_size == 0 || name_size >= 64 {
            return Err(Self::bad());
        }
        self.skip(name_size)?;
        let dims = self.read_u32()?;
        if !(1..=4).contains(&dims) {
            return Err(Self::bad());
        }
        let row = self.read_u64()?;
        let mut elements = row;
        for _ in 1..dims {
            elements = elements.checked_mul(self.read_u64()?).ok_or_else(Self::bad)?;
        }
        let typ = self.read_u32()?;
        let offset = self.read_u64()?;
        let (block, bytes) = if typ == 143 {
            (128u64, 28u64)
        } else {
            let idx = usize::try_from(typ).map_err(|_| {
                "この量子化形式には対応していません。別のGGUFを選んでください。".to_string()
            })?;
            if idx >= BLOCK_BYTES.len() || BLOCK_BYTES[idx] == 0 {
                return Err(
                    "この量子化形式には対応していません。別のGGUFを選んでください。".to_string(),
                );
            }
            (BLOCK_SIZES[idx], BLOCK_BYTES[idx])
        };
        let expected = previous
            .checked_add(self.alignment - 1)
            .ok_or_else(Self::bad)?
            / self.alignment
            * self.alignment;
        if row % block != 0 || elements == 0 || offset != expected {
            return Err(Self::bad());
        }
        offset
            .checked_add(
                (elements / block)
                    .checked_mul(bytes)
                    .ok_or_else(Self::bad)?,
            )
            .ok_or_else(Self::bad)
    }

    fn read(&mut self, lora: bool) -> Result<bool, String> {
        if self.read_u32()? != 0x4655_4747 {
            return Err(Self::bad());
        }
        let version = self.read_u32()?;
        if version != 2 && version != 3 {
            return Err("GGUF v2 または v3 を選んでください。".to_string());
        }
        let tensors = self.read_u64()?;
        let fields = self.read_u64()?;
        if tensors > 1_000_000 || fields > 100_000 {
            return Err(Self::bad());
        }
        for _ in 0..fields {
            self.metadata()?;
        }
        if self.split {
            return Err("分割GGUFです。結合済みの単体ファイルを選んでください。".to_string());
        }
        if self.arch == "clip" || self.kind == "projector" || self.kind == "mmproj" {
            return Err("画像認識用の補助ファイルです。会話モデル本体を選んでください。".to_string());
        }
        let is_adapter = self.kind == "adapter" && self.adapter == "lora";
        if is_adapter && !lora {
            return Err("LoRAファイルです。「LoRA」から追加してください。".to_string());
        }
        if lora && !is_adapter {
            return Err("チャット用のLoRAアダプター（.gguf）を選んでください。".to_string());
        }
        if self.kind == "adapter" && !is_adapter {
            return Err("未対応のアダプターです。".to_string());
        }
        if self.arch.is_empty()
            || tensors == 0
            || self.alignment < 1
            || self.alignment > 65536
            || (self.alignment & (self.alignment - 1)) != 0
        {
            return Err(Self::bad());
        }
        let mut end = 0u64;
        for _ in 0..tensors {
            end = self.tensor_end(end)?;
        }
        let start = ((self.position + self.alignment - 1) / self.alignment) * self.alignment;
        if end > self.length.saturating_sub(start) {
            return Err(Self::bad());
        }
        Ok(!lora
            && self.arch == "qwen35"
            && (self.label == "4B" || (self.width == 2560 && self.layers == 32)))
    }
}

pub fn read_safetensors_header(path: &Path) -> Result<(Vec<u8>, u64), String> {
    let mut f = File::open(path).map_err(|_| "ファイルを開けません。".to_string())?;
    let size = f
        .metadata()
        .map_err(|_| "ファイルサイズを取得できません。".to_string())?
        .len();
    if size < 10 {
        return Err("ファイルが途中で切れています。再取得してください。".to_string());
    }
    let mut len_buf = [0u8; 8];
    f.read_exact(&mut len_buf)
        .map_err(|_| "ファイルが途中で切れています。再取得してください。".to_string())?;
    let n = u64::from_le_bytes(len_buf);
    if (n as u32) == 0x4655_4747 {
        return Err("GGUFは会話用です。画像用の .safetensors を選んでください。".to_string());
    }
    if n < 2 || n > SAFETENSORS_MAX_HEADER || n >= size - 8 {
        return Err("Safetensorsのヘッダーが不正か、ファイルが不完全です。".to_string());
    }
    let mut header = vec![0u8; n as usize];
    f.read_exact(&mut header)
        .map_err(|_| "ファイルが途中で切れています。再取得してください。".to_string())?;
    Ok((header, size))
}

pub fn read_image_header(path: &Path) -> Result<(Vec<u8>, u64, bool), String> {
    let mut f = File::open(path).map_err(|_| "ファイルを開けません。".to_string())?;
    let size = f
        .metadata()
        .map_err(|_| "ファイルサイズを取得できません。".to_string())?
        .len();
    if size < 10 {
        return Err("ファイルが途中で切れています。再取得してください。".to_string());
    }
    let mut head = [0u8; 8];
    f.read_exact(&mut head)
        .map_err(|_| "ファイルが途中で切れています。再取得してください。".to_string())?;
    if head[..4] == nagi::tensors::GGUF_MAGIC {
        let mut rest = BufReader::with_capacity(64 * 1024, f);
        let mut chained = std::io::Cursor::new(head).chain(&mut rest);
        let raw = nagi::tensors::read_gguf_header_stream(&mut chained, nagi::tensors::MAX_HEADER)
            .map_err(|e| e.to_string())?;
        return Ok((raw, size, true));
    }
    let n = u64::from_le_bytes(head);
    if n < 2 || n > SAFETENSORS_MAX_HEADER || n >= size - 8 {
        return Err("Safetensorsのヘッダーが不正か、ファイルが不完全です。".to_string());
    }
    let mut header = vec![0u8; n as usize];
    f.read_exact(&mut header)
        .map_err(|_| "ファイルが途中で切れています。再取得してください。".to_string())?;
    Ok((header, size, false))
}

pub fn safetensors_pad(header_len: u64) -> u64 {
    if header_len < 2 || header_len > SAFETENSORS_MAX_HEADER {
        return 0;
    }
    let p = (16 - ((8 + header_len) % 16)) % 16;
    if header_len + p <= SAFETENSORS_MAX_HEADER {
        p
    } else {
        0
    }
}

pub fn inspect_model_file(path: &Path, image: bool, lora: bool) -> Result<bool, String> {
    if !image {
        let f = File::open(path).map_err(|_| GgufReader::bad())?;
        let length = f.metadata().map_err(|_| GgufReader::bad())?.len();
        return GgufReader::new(f, length).read(lora);
    }
    let (header, size) = read_safetensors_header(path).map_err(|e| {
        if e.contains("GGUF") || e.contains("途中で切れて") {
            e
        } else {
            BAD.to_string()
        }
    })?;
    let text = std::str::from_utf8(&header)
        .map_err(|_| BAD.to_string())?
        .to_ascii_lowercase();
    if !text.starts_with('{') || !text.trim_end().ends_with('}') {
        return Err(BAD.to_string());
    }
    let parsed: serde_json::Value =
        serde_json::from_slice(&header).map_err(|_| BAD.to_string())?;
    let obj = parsed.as_object().ok_or_else(|| BAD.to_string())?;
    let mut max_end = 0u64;
    for (k, v) in obj {
        if k == "__metadata__" {
            continue;
        }
        let arr = v
            .get("data_offsets")
            .and_then(|o| o.as_array())
            .ok_or_else(|| BAD.to_string())?;
        if arr.len() != 2 {
            return Err(BAD.to_string());
        }
        let start = arr[0].as_u64().ok_or_else(|| BAD.to_string())?;
        let end = arr[1].as_u64().ok_or_else(|| BAD.to_string())?;
        if end < start {
            return Err(BAD.to_string());
        }
        max_end = max_end.max(end);
    }
    if max_end != size - (header.len() as u64) - 8 {
        return Err("画像モデルのファイルが不完全です。".to_string());
    }
    let (mut a, mut b) = (false, false);
    let (mut hada_a, mut hada_b) = (false, false);
    let (mut lokr1, mut lokr1a, mut lokr1b) = (false, false, false);
    let (mut lokr2, mut lokr2a, mut lokr2b) = (false, false, false);
    let mut diff = false;
    for k in obj.keys() {
        if k == "__metadata__" {
            continue;
        }
        let kl = k.to_ascii_lowercase();
        if kl.ends_with(".lora_down.weight")
            || kl.ends_with(".lora_a.weight")
            || kl.ends_with(".lora_a.default.weight")
            || kl.ends_with(".lora_a")
            || kl.ends_with(".lora.down.weight")
            || kl.ends_with("_lora.down.weight")
            || kl.ends_with(".lora_linear_layer.down.weight")
        {
            a = true;
        } else if kl.ends_with(".lora_up.weight")
            || kl.ends_with(".lora_b.weight")
            || kl.ends_with(".lora_b.default.weight")
            || kl.ends_with(".lora_b")
            || kl.ends_with(".lora.up.weight")
            || kl.ends_with("_lora.up.weight")
            || kl.ends_with(".lora_linear_layer.up.weight")
        {
            b = true;
        } else if kl.ends_with(".hada_w1_a") || kl.ends_with(".hada_w2_a") {
            hada_a = true;
        } else if kl.ends_with(".hada_w1_b") || kl.ends_with(".hada_w2_b") {
            hada_b = true;
        } else if kl.ends_with(".lokr_w1") {
            lokr1 = true;
        } else if kl.ends_with(".lokr_w1_a") {
            lokr1a = true;
        } else if kl.ends_with(".lokr_w1_b") {
            lokr1b = true;
        } else if kl.ends_with(".lokr_w2") {
            lokr2 = true;
        } else if kl.ends_with(".lokr_w2_a") {
            lokr2a = true;
        } else if kl.ends_with(".lokr_w2_b") {
            lokr2b = true;
        } else if kl.ends_with(".diff") {
            diff = true;
        }
    }
    let has_lokr1 = lokr1 || (lokr1a && lokr1b);
    let has_lokr2 = lokr2 || (lokr2a && lokr2b);
    if a != b || hada_a != hada_b || lokr1a != lokr1b || lokr2a != lokr2b || has_lokr1 != has_lokr2
    {
        return Err("LoRAの重みが不足しています。".to_string());
    }
    let is_lora = a || hada_a || has_lokr1 || diff;
    if is_lora && !lora {
        return Err("LoRAファイルです。「LoRA」から追加してください。".to_string());
    }
    if !is_lora && lora {
        return Err("画像用LoRAの .safetensors を選んでください。".to_string());
    }
    if !lora
        && (size < 1024 * 1024
            || !text.contains("first_stage_model.")
            || !(text.contains("cond_stage_model.")
                || text.contains("conditioner.embedders.")
                || text.contains("text_encoders."))
            || !text.contains("diffusion_model."))
    {
        return Err("UNet・CLIP・VAEを含む画像モデルの単体ファイルを選んでください。".to_string());
    }
    Ok(false)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::io::Write;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn tmp_path(name: &str) -> std::path::PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        std::env::temp_dir().join(format!("nagi-inspect-{name}-{nanos}"))
    }

    fn push_str(buf: &mut Vec<u8>, s: &str) {
        buf.extend_from_slice(&(s.len() as u64).to_le_bytes());
        buf.extend_from_slice(s.as_bytes());
    }

    fn make_gguf(arch: &str, kind: Option<&str>, adapter: Option<&str>, label: Option<&str>) -> Vec<u8> {
        let mut pairs: Vec<(&str, &str)> = vec![("general.architecture", arch)];
        if let Some(k) = kind {
            pairs.push(("general.type", k));
        }
        if let Some(a) = adapter {
            pairs.push(("adapter.type", a));
        }
        if let Some(l) = label {
            pairs.push(("general.size_label", l));
        }
        let mut buf = Vec::new();
        buf.extend_from_slice(&0x4655_4747u32.to_le_bytes());
        buf.extend_from_slice(&3u32.to_le_bytes());
        buf.extend_from_slice(&1u64.to_le_bytes()); // tensors
        buf.extend_from_slice(&(pairs.len() as u64).to_le_bytes()); // fields
        for (k, v) in pairs {
            push_str(&mut buf, k);
            buf.extend_from_slice(&8u32.to_le_bytes());
            push_str(&mut buf, v);
        }
        // tensor: 1D len 32 f32 -> 128 bytes
        push_str(&mut buf, "blk.0.weight");
        buf.extend_from_slice(&1u32.to_le_bytes());
        buf.extend_from_slice(&32u64.to_le_bytes());
        buf.extend_from_slice(&0u32.to_le_bytes()); // F32 (4 bytes/elem)
        buf.extend_from_slice(&0u64.to_le_bytes()); // offset 0
        while buf.len() % 32 != 0 {
            buf.push(0);
        }
        buf.resize(buf.len() + 128, 0);
        buf
    }

    #[test]
    fn gguf_validation_and_lora_checks() {
        let p = tmp_path("qwen4b.gguf");
        fs::write(&p, make_gguf("qwen35", None, None, Some("4B"))).unwrap();
        assert!(inspect_model_file(&p, false, false).unwrap());
        assert!(inspect_model_file(&p, false, true).is_err());

        fs::write(&p, make_gguf("qwen35", Some("adapter"), Some("lora"), None)).unwrap();
        assert!(inspect_model_file(&p, false, false).is_err());
        assert!(!inspect_model_file(&p, false, true).unwrap());

        fs::write(&p, make_gguf("clip", Some("projector"), None, None)).unwrap();
        assert!(inspect_model_file(&p, false, false).is_err());

        // split.count as UINT8(0) = 0 -> not split; INT32(5) = 2 -> split rejected; GGML type 44 accepted.
        let build_custom_gguf = |split_type: u32, split_bytes: &[u8], tensor_type: u32| {
            let mut buf = Vec::new();
            buf.extend_from_slice(b"GGUF");
            buf.extend_from_slice(&3u32.to_le_bytes());
            buf.extend_from_slice(&1u64.to_le_bytes()); // n_tensors
            buf.extend_from_slice(&2u64.to_le_bytes()); // n_kv
            push_str(&mut buf, "general.architecture");
            buf.extend_from_slice(&8u32.to_le_bytes());
            push_str(&mut buf, "llama");
            push_str(&mut buf, "split.count");
            buf.extend_from_slice(&split_type.to_le_bytes());
            buf.extend_from_slice(split_bytes);
            push_str(&mut buf, "blk.0.weight");
            buf.extend_from_slice(&1u32.to_le_bytes());
            buf.extend_from_slice(&32u64.to_le_bytes());
            buf.extend_from_slice(&tensor_type.to_le_bytes());
            buf.extend_from_slice(&0u64.to_le_bytes());
            while buf.len() % 32 != 0 {
                buf.push(0);
            }
            buf.resize(buf.len() + 32, 0);
            buf
        };
        fs::write(&p, build_custom_gguf(0, &[0u8], 44)).unwrap();
        assert!(!inspect_model_file(&p, false, false).unwrap());
        fs::write(&p, build_custom_gguf(5, &2i32.to_le_bytes(), 44)).unwrap();
        assert!(inspect_model_file(&p, false, false).is_err());
        let _ = fs::remove_file(p);
    }

    fn write_safetensors(path: &Path, hdr: &[u8], body_len: usize) {
        let mut f = File::create(path).unwrap();
        f.write_all(&(hdr.len() as u64).to_le_bytes()).unwrap();
        f.write_all(hdr).unwrap();
        f.write_all(&vec![0u8; body_len]).unwrap();
    }

    #[test]
    fn safetensors_lora_validation() {
        let p = tmp_path("lora.safetensors");
        for hdr in [
            br#"{"lora_unet.lora_down.weight":{"dtype":"F16","shape":[4,4],"data_offsets":[0,32]},"lora_unet.lora_up.weight":{"dtype":"F16","shape":[4,4],"data_offsets":[32,64]}}"#.as_slice(),
            br#"{"transformer.blocks.0.attn.to_q.lora_A.default.weight":{"dtype":"F16","shape":[4,4],"data_offsets":[0,32]},"transformer.blocks.0.attn.to_q.lora_B.default.weight":{"dtype":"F16","shape":[4,4],"data_offsets":[32,64]}}"#.as_slice(),
            br#"{"transformer.blocks.0.attn.to_q.lora_A":{"dtype":"F16","shape":[4,4],"data_offsets":[0,32]},"transformer.blocks.0.attn.to_q.lora_B":{"dtype":"F16","shape":[4,4],"data_offsets":[32,64]}}"#.as_slice(),
            br#"{"unet.down_blocks.0.to_q_lora.down.weight":{"dtype":"F16","shape":[4,4],"data_offsets":[0,32]},"unet.down_blocks.0.to_q_lora.up.weight":{"dtype":"F16","shape":[4,4],"data_offsets":[32,64]}}"#.as_slice(),
            br#"{"lora_unet.hada_w1_a":{"dtype":"F16","shape":[4,4],"data_offsets":[0,32]},"lora_unet.hada_w1_b":{"dtype":"F16","shape":[4,4],"data_offsets":[32,64]}}"#.as_slice(),
            br#"{"lora_unet.lokr_w1":{"dtype":"F16","shape":[4,4],"data_offsets":[0,32]},"lora_unet.lokr_w2":{"dtype":"F16","shape":[4,4],"data_offsets":[32,64]}}"#.as_slice(),
            br#"{"lora_unet.diff":{"dtype":"F16","shape":[4,4],"data_offsets":[0,64]}}"#.as_slice(),
        ] {
            write_safetensors(&p, hdr, 64);
            assert!(!inspect_model_file(&p, true, true).unwrap());
            assert!(inspect_model_file(&p, true, false).is_err());
        }
        // Missing matching pair must fail.
        for bad in [
            br#"{"transformer.blocks.0.lora_A.default.weight":{"dtype":"F16","shape":[4,4],"data_offsets":[0,32]}}"#.as_slice(),
            br#"{"lora_unet.hada_w1_a":{"dtype":"F16","shape":[4,4],"data_offsets":[0,32]}}"#.as_slice(),
            br#"{"lora_unet.lokr_w1":{"dtype":"F16","shape":[4,4],"data_offsets":[0,32]}}"#.as_slice(),
        ] {
            write_safetensors(&p, bad, 32);
            assert!(inspect_model_file(&p, true, true).is_err());
        }
        let _ = fs::remove_file(p);
    }
}
