use crate::platform;
use std::fs::{self, File};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

pub const SOURCE: &str = "https://huggingface.co/unsloth/Qwen3.5-4B-GGUF/resolve/e87f176479d0855a907a41277aca2f8ee7a09523/Qwen3.5-4B-Q4_K_M.gguf";
pub const BYTES: u64 = 2_740_937_888;
pub const SHA256: &str = "00fe7986ff5f6b463e62455821146049db6f9313603938a70800d1fb69ef11a4";
pub const BLOCK: usize = 256 * 1024;
pub const RESERVE: u64 = 64 * 1024 * 1024;

pub fn partial_path(dir: &Path) -> PathBuf {
    dir.join("qwen35-00fe7986ff5f6b46.part")
}

pub fn discard(file: &Path) -> Result<(), String> {
    if file.exists() {
        fs::remove_file(file).map_err(|_| "一時ファイルを削除できませんでした。".to_string())?;
    }
    Ok(())
}

pub fn check_space(free: u64, needed: u64) -> Result<(), String> {
    let required = needed.saturating_add(RESERVE);
    if free < required {
        let missing_mb = (required - free + 999_999) / 1_000_000;
        return Err(format!("あと{missing_mb} MB以上の空きが必要です。"));
    }
    Ok(())
}

pub fn is_allowed_https_url(raw: &str) -> bool {
    let Some(rest) = raw.strip_prefix("https://") else {
        return false;
    };
    let authority = rest.split(['/', '?', '#']).next().unwrap_or("");
    if authority.is_empty() || authority.contains('@') {
        return false;
    }
    let host = authority
        .split(':')
        .next()
        .unwrap_or("")
        .to_ascii_lowercase();
    host == "huggingface.co"
        || host.ends_with(".huggingface.co")
        || host == "hf.co"
        || host.ends_with(".hf.co")
}

fn resolve_url_checked(start: &str) -> Result<String, String> {
    let mut current = start.to_string();
    for _ in 0..6 {
        if !is_allowed_https_url(&current) {
            return Err("配布先を確認できませんでした。".to_string());
        }
        let mut cmd = Command::new(curl_bin());
        platform::no_window(&mut cmd);
        let out = cmd
            .args([
                "-sS",
                "--head",
                "--proto",
                "=https",
                "--max-redirs",
                "0",
                "--connect-timeout",
                "15",
                "-o",
                if cfg!(windows) { "NUL" } else { "/dev/null" },
                "-w",
                "%{http_code}\n%{redirect_url}",
                &current,
            ])
            .output()
            .map_err(|_| "配布元に接続できませんでした。curlが見つかりません。".to_string())?;
        if !out.status.success() {
            return Err("配布元に接続できませんでした。接続を確認して再試行してください。".to_string());
        }
        let text = String::from_utf8_lossy(&out.stdout);
        let mut lines = text.lines();
        let code: u16 = lines.next().unwrap_or("0").trim().parse().unwrap_or(0);
        let next = lines.next().unwrap_or("").trim();
        if matches!(code, 301 | 302 | 303 | 307 | 308) {
            if next.is_empty() || !is_allowed_https_url(next) {
                return Err("配布先を確認できませんでした。".to_string());
            }
            current = next.to_string();
            continue;
        }
        if code == 0 || (code >= 400 && code != 405) {
            return Err("配布元からファイルを取得できませんでした。時間をおいて再試行してください。".to_string());
        }
        return Ok(current);
    }
    Err("配布先へのリダイレクトが多すぎます。".to_string())
}

fn curl_bin() -> &'static str {
    if cfg!(windows) {
        "curl.exe"
    } else {
        "curl"
    }
}

pub fn sha256_file<F>(path: &Path, total: u64, cancelled: &AtomicBool, mut progress: F) -> Result<String, String>
where
    F: FnMut(u64, u64, bool),
{
    let mut f = File::open(path).map_err(|_| "ダウンロードしたファイルを開けませんでした。".to_string())?;
    let mut hasher = Sha256::new();
    let mut buf = vec![0u8; BLOCK];
    let mut done = 0u64;
    let mut next_report = 0u64;
    loop {
        if cancelled.load(Ordering::Relaxed) {
            return Err("取得を一時停止しました".to_string());
        }
        let n = f
            .read(&mut buf)
            .map_err(|_| "ファイルを確認できませんでした。".to_string())?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
        done += n as u64;
        if done >= next_report {
            progress(done, total, true);
            next_report = done + 16 * 1024 * 1024;
        }
    }
    progress(done, total, true);
    Ok(hasher.finalize_hex())
}

pub fn fetch<F>(
    part: &Path,
    free_bytes: u64,
    cancelled: Arc<AtomicBool>,
    child_holder: Arc<Mutex<Option<Child>>>,
    progress: F,
) -> Result<(), String>
where
    F: FnMut(u64, u64, bool) + Send + 'static,
{
    fetch_url(
        SOURCE,
        BYTES,
        SHA256,
        part,
        free_bytes,
        cancelled,
        child_holder,
        progress,
    )
}

#[allow(clippy::too_many_arguments)]
pub fn fetch_url<F>(
    source: &str,
    expected_bytes: u64,
    expected_sha256: &str,
    part: &Path,
    free_bytes: u64,
    cancelled: Arc<AtomicBool>,
    child_holder: Arc<Mutex<Option<Child>>>,
    mut progress: F,
) -> Result<(), String>
where
    F: FnMut(u64, u64, bool) + Send + 'static,
{
    if let Some(parent) = part.parent() {
        fs::create_dir_all(parent)
            .map_err(|_| "保存フォルダを作成できませんでした。".to_string())?;
    }
    let current_len = fs::metadata(part).map(|m| m.len()).unwrap_or(0);
    if current_len > expected_bytes {
        discard(part)?;
    }
    let offset = fs::metadata(part).map(|m| m.len()).unwrap_or(0);
    check_space(free_bytes, expected_bytes.saturating_sub(offset))?;

    if offset < expected_bytes {
        let target_url = resolve_url_checked(source)?;
        let mut cmd = Command::new(curl_bin());
        platform::no_window(&mut cmd);
        cmd.args([
            "-sS",
            "--fail",
            "--proto",
            "=https",
            "--max-redirs",
            "0",
            "--connect-timeout",
            "15",
            "--speed-time",
            "30",
            "--speed-limit",
            "1",
            "--write-out",
            "\n%{http_code}\n%{url_effective}",
            "-o",
        ])
        .arg(part);
        if offset > 0 {
            cmd.args(["-C", &offset.to_string()]);
        }
        cmd.arg(&target_url)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());

        let mut child = cmd
            .spawn()
            .map_err(|_| "ダウンロード処理を起動できませんでした。".to_string())?;
        let stdout_pipe = child.stdout.take();
        let stdout_reader = thread::spawn(move || {
            let mut buf = Vec::new();
            if let Some(pipe) = stdout_pipe {
                let _ = pipe.take(16 * 1024).read_to_end(&mut buf);
            }
            buf
        });
        *child_holder.lock().unwrap_or_else(|e| e.into_inner()) = Some(child);

        loop {
            if cancelled.load(Ordering::Relaxed) {
                if let Some(c) = child_holder.lock().unwrap_or_else(|e| e.into_inner()).as_mut() {
                    let _ = c.kill();
                }
                break;
            }
            let done_opt = {
                let mut guard = child_holder.lock().unwrap_or_else(|e| e.into_inner());
                match guard.as_mut() {
                    Some(c) => c.try_wait().map_err(|_| "通信状態の確認に失敗しました。".to_string())?,
                    None => Some(std::process::ExitStatus::default()),
                }
            };
            let current = fs::metadata(part).map(|m| m.len()).unwrap_or(offset);
            progress(current.min(expected_bytes), expected_bytes, false);
            if done_opt.is_some() {
                break;
            }
            thread::sleep(Duration::from_millis(200));
        }

        let finished = child_holder.lock().unwrap_or_else(|e| e.into_inner()).take();
        let status_opt = match finished {
            Some(mut c) => Some(
                c.wait()
                    .map_err(|_| "通信が中断されました。接続を確認して再試行してください。".to_string())?,
            ),
            None => None,
        };
        let stdout_bytes = stdout_reader.join().unwrap_or_default();
        if let Some(status) = status_opt {
            if cancelled.load(Ordering::Relaxed) {
                return Err("取得を一時停止しました".to_string());
            }
            let out_text = String::from_utf8_lossy(&stdout_bytes);
            let lines: Vec<&str> = out_text.lines().collect();
            let final_url = lines.last().copied().unwrap_or("");
            let code: u16 = lines
                .len()
                .checked_sub(2)
                .and_then(|i| lines[i].trim().parse().ok())
                .unwrap_or(0);
            if !final_url.is_empty() && !is_allowed_https_url(final_url) {
                discard(part)?;
                return Err("配布先を確認できませんでした。".to_string());
            }
            if let Err(msg) = check_transfer_response(status.success(), status.code(), code, offset) {
                if offset == 0 && code > 0 && code != 200 {
                    let _ = discard(part);
                }
                return Err(msg);
            }
        }
    }

    if cancelled.load(Ordering::Relaxed) {
        return Err("取得を一時停止しました".to_string());
    }
    let size = fs::metadata(part).map(|m| m.len()).unwrap_or(0);
    if size != expected_bytes {
        return Err("通信が中断されました。接続を確認して再試行してください。".to_string());
    }
    let hash = sha256_file(part, expected_bytes, &cancelled, progress)?;
    if hash != expected_sha256 {
        discard(part)?;
        return Err(
            "ファイルが破損していたため削除しました。もう一度取得してください。".to_string(),
        );
    }
    Ok(())
}

// Pure-Rust FIPS 180-4 SHA-256 so desktop has zero external crypto crate dependencies.
pub struct Sha256 {
    state: [u32; 8],
    count: u64,
    buf: [u8; 64],
}

impl Sha256 {
    const K: [u32; 64] = [
        0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5,
        0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174,
        0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da,
        0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7, 0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967,
        0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85,
        0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070,
        0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
        0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2,
    ];

    pub fn new() -> Self {
        Self {
            state: [
                0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a,
                0x510e527f, 0x9b05688c, 0x1f83d9ab, 0x5be0cd19,
            ],
            count: 0,
            buf: [0; 64],
        }
    }

    pub fn update(&mut self, data: &[u8]) {
        let mut idx = (self.count % 64) as usize;
        self.count += data.len() as u64;
        let mut pos = 0;
        if idx > 0 {
            let take = (64 - idx).min(data.len());
            self.buf[idx..idx + take].copy_from_slice(&data[..take]);
            pos += take;
            idx += take;
            if idx == 64 {
                let block = self.buf;
                self.compress(&block);
            }
        }
        while pos + 64 <= data.len() {
            let mut block = [0u8; 64];
            block.copy_from_slice(&data[pos..pos + 64]);
            self.compress(&block);
            pos += 64;
        }
        if pos < data.len() {
            let rem = data.len() - pos;
            self.buf[..rem].copy_from_slice(&data[pos..]);
        }
    }

    fn compress(&mut self, block: &[u8; 64]) {
        let mut w = [0u32; 64];
        for i in 0..16 {
            w[i] = u32::from_be_bytes([
                block[i * 4],
                block[i * 4 + 1],
                block[i * 4 + 2],
                block[i * 4 + 3],
            ]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16]
                .wrapping_add(s0)
                .wrapping_add(w[i - 7])
                .wrapping_add(s1);
        }
        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut h] = self.state;
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let temp1 = h
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(Self::K[i])
                .wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let temp2 = s0.wrapping_add(maj);
            h = g;
            g = f;
            f = e;
            e = d.wrapping_add(temp1);
            d = c;
            c = b;
            b = a;
            a = temp1.wrapping_add(temp2);
        }
        self.state[0] = self.state[0].wrapping_add(a);
        self.state[1] = self.state[1].wrapping_add(b);
        self.state[2] = self.state[2].wrapping_add(c);
        self.state[3] = self.state[3].wrapping_add(d);
        self.state[4] = self.state[4].wrapping_add(e);
        self.state[5] = self.state[5].wrapping_add(f);
        self.state[6] = self.state[6].wrapping_add(g);
        self.state[7] = self.state[7].wrapping_add(h);
    }

    pub fn finalize_hex(mut self) -> String {
        let bits = self.count.saturating_mul(8);
        self.update(&[0x80]);
        while (self.count % 64) != 56 {
            self.update(&[0]);
        }
        self.update(&bits.to_be_bytes());
        let mut out = String::with_capacity(64);
        for word in self.state {
            out.push_str(&format!("{word:08x}"));
        }
        out
    }
}

fn check_transfer_response(
    success: bool,
    exit_code: Option<i32>,
    http_code: u16,
    offset: u64,
) -> Result<(), String> {
    if exit_code == Some(33) || http_code == 416 || (offset > 0 && http_code == 200) {
        return Err(
            "配布元が再開に対応できません。一時データを削除すると最初から取得できます。"
                .to_string(),
        );
    }
    if http_code >= 400 {
        return Err(format!(
            "配布元に接続できませんでした（HTTP {http_code}）。時間をおいて再試行してください。"
        ));
    }
    let expected_http = if offset > 0 { 206 } else { 200 };
    if !success || http_code != expected_http {
        return Err(
            "通信が中断されました。接続を確認して再試行してください。".to_string(),
        );
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sha256_nist_vectors() {
        let s1 = Sha256::new();
        assert_eq!(
            s1.finalize_hex(),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
        let mut s2 = Sha256::new();
        s2.update(b"abc");
        assert_eq!(
            s2.finalize_hex(),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        let mut s3 = Sha256::new();
        s3.update(b"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq");
        assert_eq!(
            s3.finalize_hex(),
            "248d6a61d20638b8e5c026930c3e6039a33ce45964ff2167f6ecedd419db06c1"
        );
    }

    #[test]
    fn redirect_allowlist_checks() {
        assert!(is_allowed_https_url(SOURCE));
        assert!(is_allowed_https_url("https://cdn-lfs-us-1.hf.co/foo"));
        assert!(is_allowed_https_url("https://cas-bridge.xethub.hf.co/bar?x=1"));
        assert!(!is_allowed_https_url("http://huggingface.co/foo"));
        assert!(!is_allowed_https_url("https://evilhuggingface.co/foo"));
        assert!(!is_allowed_https_url("https://user@huggingface.co/foo"));
    }

    #[test]
    fn transfer_response_rejects_http_errors_and_bad_resume() {
        assert!(check_transfer_response(true, Some(0), 200, 0).is_ok());
        assert!(check_transfer_response(true, Some(0), 206, 1024).is_ok());
        // Even if curl exited 0 without --fail, HTTP 4xx/5xx must be rejected.
        let e404 = check_transfer_response(true, Some(0), 404, 0).unwrap_err();
        assert!(e404.contains("HTTP 404"), "{e404}");
        let e503 = check_transfer_response(false, Some(22), 503, 1024).unwrap_err();
        assert!(e503.contains("HTTP 503"), "{e503}");
        // Server ignoring Range on resume (200 or 416 or curl exit 33) must error.
        assert!(check_transfer_response(true, Some(0), 200, 1024).unwrap_err().contains("再開"));
        assert!(check_transfer_response(false, Some(22), 416, 1024).unwrap_err().contains("再開"));
        assert!(check_transfer_response(false, Some(33), 200, 1024).unwrap_err().contains("再開"));
        // Unexpected 3xx or truncated exit 18 must fail.
        assert!(check_transfer_response(true, Some(0), 302, 0).is_err());
        assert!(check_transfer_response(false, Some(18), 200, 0).is_err());
    }
}
