use crate::platform;
use serde_json::{json, Value};
use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

pub struct ChatResident {
    worker_path: PathBuf,
    mode: String,
    high_perf: bool,
    wifi: String,
    child: Option<Child>,
    stdin: Option<ChildStdin>,
    reader: Option<BufReader<ChildStdout>>,
    last_used: Instant,
}

impl Drop for ChatResident {
    fn drop(&mut self) {
        self.stdin.take();
        self.reader.take();
        if let Some(mut child) = self.child.take() {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}

pub fn clear_chat_resident(slot: &Mutex<Option<ChatResident>>) {
    let old = slot.lock().unwrap_or_else(|e| e.into_inner()).take();
    drop(old);
}

pub fn reap_idle_chat_resident(slot: &Mutex<Option<ChatResident>>, max_idle: Duration) {
    let expired = {
        let mut guard = slot.lock().unwrap_or_else(|e| e.into_inner());
        let stale = guard
            .as_ref()
            .map(|r| r.last_used.elapsed() >= max_idle)
            .unwrap_or(false);
        if stale {
            guard.take()
        } else {
            None
        }
    };
    drop(expired);
}

pub struct RunnerHandles {
    pub active_child: Arc<Mutex<Option<Child>>>,
    pub chat_resident: Arc<Mutex<Option<ChatResident>>>,
    pub cancelled: Arc<AtomicBool>,
}

impl RunnerHandles {
    // Stop can arrive while the worker is starting or reading the job pipe.
    // Publish the child and check for that earlier stop under the same mutex
    // that cancel_inference uses to kill an already running worker.
    fn register(&self, mut child: Child) -> (Option<ChildStdin>, Option<ChildStdout>) {
        let pipes = (child.stdin.take(), child.stdout.take());
        let mut active = self.active_child.lock().unwrap_or_else(|e| e.into_inner());
        if self.cancelled.load(Ordering::Relaxed) {
            let _ = child.kill();
        }
        *active = Some(child);
        pipes
    }

    fn register_existing(&self, mut child: Child) {
        let mut active = self.active_child.lock().unwrap_or_else(|e| e.into_inner());
        if self.cancelled.load(Ordering::Relaxed) {
            let _ = child.kill();
        }
        *active = Some(child);
    }

    fn send_failed(&self) -> &'static str {
        let child = self.active_child.lock().unwrap_or_else(|e| e.into_inner()).take();
        if let Some(mut child) = child {
            let _ = child.kill();
            let _ = child.wait();
        }
        if self.cancelled.load(Ordering::Relaxed) {
            "生成を停止しました。"
        } else {
            "推論ジョブを送信できませんでした。"
        }
    }
}

pub(crate) fn find_worker(exe_dir: &Path, base_name: &str) -> Result<PathBuf, String> {
    let bin = if cfg!(windows) {
        format!("{base_name}.exe")
    } else {
        base_name.to_string()
    };
    let direct = exe_dir.join(&bin);
    if direct.is_file() {
        return Ok(direct);
    }
    if let Some(dir) = std::env::var_os("NAGI_WORKERS_DIR") {
        let alt = PathBuf::from(dir).join(&bin);
        if alt.is_file() {
            return Ok(alt);
        }
    }
    Err("この環境では推論エンジンが見つかりませんでした。".to_string())
}

fn probe_gpu(path: &Path, mode: &str, cancelled: &AtomicBool) -> bool {
    let mut probe = Command::new(path);
    platform::no_window(&mut probe);
    let Ok(mut child) = probe
        .arg("--probe")
        .env("NAGI_COMPUTE", mode)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
    else {
        return false;
    };
    let start = Instant::now();
    while !cancelled.load(Ordering::Relaxed) && start.elapsed() < Duration::from_secs(10) {
        match child.try_wait() {
            Ok(Some(status)) => return status.success(),
            Ok(None) => std::thread::sleep(Duration::from_millis(20)),
            Err(_) => break,
        }
    }
    let _ = child.kill();
    let _ = child.wait();
    false
}

pub(crate) fn select_worker(
    exe_dir: &Path,
    base: &str,
    mode: &str,
    cancelled: &AtomicBool,
) -> Result<PathBuf, String> {
    // Probe in a separate process so a broken Vulkan loader cannot take down the app.
    if !cfg!(target_os = "macos") && mode != "cpu" {
        if let Ok(path) = find_worker(exe_dir, &format!("{base}-vk")) {
            if probe_gpu(&path, mode, cancelled) {
                return Ok(path);
            }
        }
    }
    if cancelled.load(Ordering::Relaxed) {
        return Err("生成を停止しました。".into());
    }
    find_worker(exe_dir, base)
}

// Sample the OS limits for each job. Both engines account for the actual
// files they are about to use, including auxiliary weights and LoRAs.
fn worker_command(path: &Path, mode: &str, job: &Value) -> Command {
    let mut cmd = Command::new(path);
    platform::no_window(&mut cmd);
    let threads = std::thread::available_parallelism().map_or(0, |n| n.get());
    let boost = if job["highPerformance"] == true {
        threads
    } else {
        0
    };
    let available = crate::hardware::inference_available()
        .map(|bytes| (bytes >> 20).to_string())
        .unwrap_or_default();
    cmd.env_remove("NAGI_WIFI")
        .env("NAGI_COMPUTE", mode)
        .env("NAGI_CPU_THREADS", threads.to_string())
        .env("NAGI_PERFORMANCE_THREADS", boost.to_string())
        .env("NAGI_AVAILABLE_MIB", available)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    cmd
}

fn wifi_progress(done: i64, mut fields: std::str::SplitWhitespace<'_>) -> String {
    let mut number = || fields.next().and_then(|s| s.parse::<u32>().ok());
    let Some(mib) = number() else {
        return String::new();
    };
    let mut status = match (mib, number()) {
        (0, _) if done == 0 => " · 分散を準備中".into(),
        (0, _) => " · この端末".into(),
        (_, Some(peers)) => format!(" · 分散 {peers}台 {mib} MiB"),
        (_, None) => format!(" · 分散 {mib} MiB"),
    };
    if let Some(gpu) = number().filter(|n| *n > 0) {
        status.push_str(&format!(" · 自端末GPU {gpu} MiB"));
    }
    status
}

fn device_status(line: &str) -> Option<&'static str> {
    match line.trim_end() {
        "D wifi" => Some("モデルを読み込み中（端末間の分散）"),
        "D cpu" => Some("モデルを読み込み中（CPU）"),
        "D cpu-compact" => Some("省メモリモードで再試行中（CPU・量子化）"),
        "D cpu-disk" => Some("省メモリモードで再試行中（CPU・ディスク併用）"),
        "D integrated" => Some("モデルを読み込み中（内蔵GPU）"),
        "D discrete" => Some("モデルを読み込み中（専用GPU）"),
        "D loading" => Some("モデルを読み込み中"),
        "D preparing" => Some("プロンプト・条件を準備中"),
        "D vae_encode" => Some("画像をエンコード中"),
        "D vae_decode" => Some("画像をデコード中（仕上げ）"),
        _ => None,
    }
}

fn write_field(w: &mut impl Write, key: &str, val: &[u8]) -> std::io::Result<()> {
    writeln!(w, "{key}={}", val.len())?;
    w.write_all(val)?;
    w.write_all(b"\n")
}

// Append directly to the accumulated reply. A cancelled worker can close
// its pipe halfway through a piece, and a token may split a UTF-8 character.
fn read_piece(reader: &mut impl Read, reply: &mut Vec<u8>, len: usize) -> bool {
    if len > 1024 * 1024 {
        return false;
    }
    let start = reply.len();
    reply.resize(start + len, 0);
    if reader.read_exact(&mut reply[start..]).is_err() {
        reply.truncate(start);
        return false;
    }
    true
}

fn reply_prefix(bytes: &[u8]) -> &str {
    match std::str::from_utf8(bytes) {
        Ok(text) => text,
        Err(e) => std::str::from_utf8(&bytes[..e.valid_up_to()]).unwrap_or_default(),
    }
}

pub(crate) fn is_safe_uuid(s: &str) -> bool {
    s.len() == 36
        && s.bytes()
            .all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f' | b'-'))
}

fn valid_model_suffix(s: &str) -> bool {
    if s == ".model" {
        return true;
    }
    let Some(ext) = s.strip_prefix(".model.") else {
        return false;
    };
    !ext.is_empty() && ext.bytes().all(|b| b.is_ascii_lowercase())
}

pub fn run_job<S, D>(
    data_dir: &Path,
    exe_dir: &Path,
    entry_id: &str,
    job: Value,
    disk_lock: &Mutex<()>,
    handles: RunnerHandles,
    mut on_stream: S,
    mut on_done: D,
) where
    S: FnMut(&str, u8, &str),
    D: FnMut(&str),
{
    let is_image = job["image"].as_bool().unwrap_or(false);

    let finish_error = |reason: &str, on_done: &mut D| {
        let cmd = json!({"op": "finish", "id": entry_id, "reason": reason});
        let raw = {
            let _g = disk_lock.lock().unwrap_or_else(|e| e.into_inner());
            nagi::execute(data_dir, cmd)
                .map(|v| v.to_string())
                .unwrap_or_else(|_| "{}".to_string())
        };
        on_done(&raw);
    };

    let finish_ok = |reply: &str, status: &str, on_done: &mut D| {
        let cmd = json!({"op": "finish", "id": entry_id, "reply": reply, "status": status});
        let raw = {
            let _g = disk_lock.lock().unwrap_or_else(|e| e.into_inner());
            nagi::execute(data_dir, cmd)
                .map(|v| v.to_string())
                .unwrap_or_else(|_| "{}".to_string())
        };
        on_done(&raw);
    };

    let mode = job["compute"].as_str().unwrap_or("auto");
    let model_id = job["model"].as_str().unwrap_or("");
    let model_file = data_dir.join(format!("{model_id}.model"));
    if !is_image && !model_file.is_file() {
        finish_error("モデルが見つかりません。もう一度登録してください。", &mut on_done);
        return;
    }

    let mut adapters: Vec<(String, f32)> = Vec::new();
    if let Some(refs) = job["loras"].as_array() {
        for r in refs {
            let key = r["id"].as_str().unwrap_or("");
            let adapter = data_dir.join(format!("{key}.lora"));
            if !is_safe_uuid(key) || !adapter.is_file() {
                finish_error(
                    "LoRAが見つかりません。オフにするか、再登録してください。",
                    &mut on_done,
                );
                return;
            }
            let weight = r["weight"].as_f64().unwrap_or(0.8) as f32;
            adapters.push((adapter.to_string_lossy().into_owned(), weight));
        }
    }

    on_stream(
        entry_id,
        1,
        if adapters.is_empty() {
            "モデルを読み込み中"
        } else {
            "モデルとLoRAを読み込み中"
        },
    );

    if is_image {
        clear_chat_resident(&handles.chat_resident);
        if job["imageBackend"].as_str() != Some("stable-diffusion.cpp") {
            finish_error("この画像生成エンジンは利用できません。", &mut on_done);
            return;
        }
        let worker = match select_worker(exe_dir, "nagi-sd", mode, &handles.cancelled) {
            Ok(w) => w,
            Err(e) => {
                finish_error(&e, &mut on_done);
                return;
            }
        };
        let options = &job["imageSettings"];
        let parts = match job["imageInputs"].as_array() {
            Some(p) => p,
            None => {
                finish_error("画像モデルの構成を確認できません。", &mut on_done);
                return;
            }
        };
        let mut inputs: Vec<(String, String)> = Vec::with_capacity(parts.len());
        for part in parts {
            let suffix = part["suffix"].as_str().unwrap_or("");
            if !valid_model_suffix(suffix) {
                finish_error("モデルの構成を確認できません。", &mut on_done);
                return;
            }
            let component = data_dir.join(format!("{model_id}{suffix}"));
            if !component.is_file() {
                let title = part["title"].as_str().unwrap_or("モデル部品");
                finish_error(
                    &format!("{title}が見つかりません。モデルを再登録してください。"),
                    &mut on_done,
                );
                return;
            }
            let opt = part["option"].as_str().unwrap_or("");
            inputs.push((opt.to_string(), component.to_string_lossy().into_owned()));
        }

        let prompt = job["turns"]
            .as_array()
            .and_then(|t| t.first())
            .and_then(|v| v.as_str())
            .unwrap_or("");
        let out_path = data_dir.join(format!("{entry_id}.img"));

        let mut cmd = worker_command(&worker, mode, &job);
        let child = match cmd.spawn() {
            Ok(c) => c,
            Err(_) => {
                finish_error("推論エンジンを起動できませんでした。", &mut on_done);
                return;
            }
        };

        let (stdin, stdout) = handles.register(child);
        if let Some(mut stdin) = stdin {
            let write_res = (|| -> std::io::Result<()> {
                write_field(&mut stdin, "wifi", job["wifi"].as_str().unwrap_or("").as_bytes())?;
                write_field(&mut stdin, "out", out_path.to_string_lossy().as_bytes())?;
                write_field(&mut stdin, "prompt", prompt.as_bytes())?;
                write_field(
                    &mut stdin,
                    "negative",
                    options["negative"].as_str().unwrap_or("").as_bytes(),
                )?;
                write_field(
                    &mut stdin,
                    "width",
                    options["width"].as_i64().unwrap_or(384).to_string().as_bytes(),
                )?;
                write_field(
                    &mut stdin,
                    "height",
                    options["height"].as_i64().unwrap_or(384).to_string().as_bytes(),
                )?;
                write_field(
                    &mut stdin,
                    "steps",
                    options["steps"].as_i64().unwrap_or(16).to_string().as_bytes(),
                )?;
                write_field(
                    &mut stdin,
                    "seed",
                    options["seed"].as_i64().unwrap_or(0).to_string().as_bytes(),
                )?;
                write_field(
                    &mut stdin,
                    "clip_skip",
                    options["clipSkip"].as_i64().unwrap_or(0).to_string().as_bytes(),
                )?;
                write_field(
                    &mut stdin,
                    "cfg",
                    options["cfg"].as_f64().unwrap_or(7.0).to_string().as_bytes(),
                )?;
                write_field(
                    &mut stdin,
                    "sampler",
                    options["sampler"].as_str().unwrap_or("auto").as_bytes(),
                )?;
                write_field(
                    &mut stdin,
                    "schedule",
                    options["schedule"].as_str().unwrap_or("auto").as_bytes(),
                )?;
                write_field(
                    &mut stdin,
                    "prediction",
                    options["prediction"].as_str().unwrap_or("auto").as_bytes(),
                )?;
                write_field(
                    &mut stdin,
                    "rng_type",
                    options["rngType"].as_str().unwrap_or("auto").as_bytes(),
                )?;
                write_field(
                    &mut stdin,
                    "sampler_rng_type",
                    options["samplerRngType"].as_str().unwrap_or("auto").as_bytes(),
                )?;
                write_field(
                    &mut stdin,
                    "cache",
                    options["cache"].as_str().unwrap_or("off").as_bytes(),
                )?;
                write_field(
                    &mut stdin,
                    "weight_type",
                    options["weightType"].as_str().unwrap_or("auto").as_bytes(),
                )?;
                write_field(
                    &mut stdin,
                    "flow_shift",
                    options["flowShift"]
                        .as_f64()
                        .unwrap_or(0.0)
                        .to_string()
                        .as_bytes(),
                )?;
                write_field(
                    &mut stdin,
                    "eta",
                    options["eta"]
                        .as_f64()
                        .unwrap_or(0.0)
                        .to_string()
                        .as_bytes(),
                )?;
                write_field(
                    &mut stdin,
                    "distilled_guidance",
                    options["distilledGuidance"]
                        .as_f64()
                        .unwrap_or(0.0)
                        .to_string()
                        .as_bytes(),
                )?;
                write_field(
                    &mut stdin,
                    "cfg_rescale",
                    options["cfgRescale"]
                        .as_f64()
                        .unwrap_or(0.0)
                        .to_string()
                        .as_bytes(),
                )?;
                write_field(
                    &mut stdin,
                    "ztsnr",
                    options["ztsnr"].as_str().unwrap_or("auto").as_bytes(),
                )?;
                if let Some(dp) = job["detectedPrediction"].as_str().filter(|s| !s.is_empty()) {
                    write_field(&mut stdin, "detected_prediction", dp.as_bytes())?;
                }
                for (k, p) in &inputs {
                    write_field(&mut stdin, "input_key", k.as_bytes())?;
                    write_field(&mut stdin, "input_path", p.as_bytes())?;
                }
                for (p, w) in &adapters {
                    write_field(&mut stdin, "lora_path", p.as_bytes())?;
                    write_field(&mut stdin, "lora_weight", w.to_string().as_bytes())?;
                }
                stdin.write_all(b"END\n")?;
                stdin.flush()
            })();
            if write_res.is_err() {
                finish_error(handles.send_failed(), &mut on_done);
                return;
            }
        }

        let mut last_error: Option<String> = None;
        if let Some(out) = stdout {
            let mut reader = BufReader::new(out);
            let mut line = String::new();
            while read_bounded_line(&mut reader, &mut line, 64 * 1024).unwrap_or(0) > 0 {
                let trimmed = line.trim_end_matches(&['\r', '\n'][..]);
                if let Some(msg) = device_status(trimmed) {
                    on_stream(entry_id, 1, msg);
                } else if let Some(rest) = trimmed.strip_prefix("E ") {
                    let detail = rest.trim();
                    if !detail.is_empty() {
                        last_error = Some(detail.chars().take(200).collect());
                    }
                } else if let Some(rest) = trimmed.strip_prefix("S ") {
                    let mut nums = rest.split_whitespace();
                    if let (Some(done_s), Some(tot_s)) = (nums.next(), nums.next()) {
                        if let (Ok(d), Ok(t)) = (done_s.parse::<i64>(), tot_s.parse::<i64>()) {
                            if t > 0 {
                                let stage = if d >= t {
                                    "画像を仕上げ中"
                                } else {
                                    "画像を生成中"
                                };
                                let wifi = wifi_progress(d, nums);
                                on_stream(entry_id, 1, &format!("{stage}　{d} / {t}{wifi}"));
                            }
                        }
                    }
                }
                line.clear();
            }
        }

        let child_opt = handles.active_child.lock().unwrap_or_else(|e| e.into_inner()).take();
        let status = child_opt.and_then(|mut c| c.wait().ok());
        if handles.cancelled.load(Ordering::Relaxed) {
            let _ = std::fs::remove_file(&out_path);
            finish_error("生成を停止しました。", &mut on_done);
            return;
        }
        let code = status.and_then(|s| s.code()).unwrap_or(3);
        let ok = code == 0 && out_path.is_file();
        if !ok {
            let _ = std::fs::remove_file(&out_path);
            let base = if code == 2 {
                "画像の設定を確認してください。".to_string()
            } else if code == 4 {
                "画像生成を完了できませんでした。サイズを小さくするか、軽い設定で再試行してください。"
                    .to_string()
            } else if !adapters.is_empty() {
                "LoRAと画像モデルの組み合わせを確認してください。LoRAをオフにして再試行できます。"
                    .to_string()
            } else {
                let fmt = job["imageFormat"].as_str().unwrap_or("この方式");
                format!("{fmt}で画像を生成できません。ファイルの組み合わせと空きメモリをご確認ください。")
            };
            let msg = match last_error {
                Some(detail) => format!("{base}（詳細: {detail}）"),
                None => base,
            };
            finish_error(&msg, &mut on_done);
            return;
        }
        finish_ok("", "done", &mut on_done);
        return;
    }

    // Chat inference path (reuse warm --serve worker for zero-reload & KV prefix caching)
    let worker = match select_worker(exe_dir, "nagi-llama", mode, &handles.cancelled) {
        Ok(w) => w,
        Err(e) => {
            finish_error(&e, &mut on_done);
            return;
        }
    };
    let turns = match job["turns"].as_array() {
        Some(t) => t,
        None => {
            finish_error("入力を確認してください。", &mut on_done);
            return;
        }
    };
    let high_perf = job["highPerformance"] == true;
    let wifi_cfg = job["wifi"].as_str().unwrap_or("").to_string();
    let thinking = job["thinking"] == true;

    let write_chat_job = |stdin: &mut ChildStdin| -> std::io::Result<()> {
        write_field(stdin, "wifi", wifi_cfg.as_bytes())?;
        write_field(stdin, "model", model_file.to_string_lossy().as_bytes())?;
        write_field(
            stdin,
            "budget",
            job["budget"].as_i64().unwrap_or(512).to_string().as_bytes(),
        )?;
        write_field(stdin, "thinking", if thinking { b"1" } else { b"0" })?;
        for turn in turns {
            write_field(stdin, "turn", turn.as_str().unwrap_or("").as_bytes())?;
        }
        for (p, w) in &adapters {
            write_field(stdin, "lora_path", p.as_bytes())?;
            write_field(stdin, "lora_weight", w.to_string().as_bytes())?;
        }
        stdin.write_all(b"END\n")?;
        stdin.flush()
    };

    let mut existing = handles.chat_resident.lock().unwrap_or_else(|e| e.into_inner()).take();
    let mut reused = false;
    let (mut stdin_opt, mut reader_opt): (Option<ChildStdin>, Option<BufReader<ChildStdout>>) = (None, None);
    if let Some(mut res) = existing.take() {
        let alive = res
            .child
            .as_mut()
            .and_then(|c| c.try_wait().ok())
            .map(|st| st.is_none())
            .unwrap_or(false);
        if alive
            && res.worker_path == worker
            && res.mode == mode
            && res.high_perf == high_perf
            && res.wifi == wifi_cfg
            && res.last_used.elapsed() < Duration::from_secs(180)
        {
            if let (Some(child), Some(stdin), Some(reader)) =
                (res.child.take(), res.stdin.take(), res.reader.take())
            {
                handles.register_existing(child);
                stdin_opt = Some(stdin);
                reader_opt = Some(reader);
                reused = true;
            }
        }
        drop(res);
    }

    let spawn_fresh = |handles: &RunnerHandles| -> Result<(Option<ChildStdin>, Option<BufReader<ChildStdout>>), &'static str> {
        let mut cmd = worker_command(&worker, mode, &job);
        cmd.arg("--serve");
        let child = cmd
            .spawn()
            .map_err(|_| "推論エンジンを起動できませんでした。")?;
        let (stdin, stdout) = handles.register(child);
        Ok((stdin, stdout.map(BufReader::new)))
    };

    if !reused {
        match spawn_fresh(&handles) {
            Ok(pipes) => {
                stdin_opt = pipes.0;
                reader_opt = pipes.1;
            }
            Err(msg) => {
                finish_error(msg, &mut on_done);
                return;
            }
        }
    }

    let mut send_ok = false;
    if let Some(ref mut stdin) = stdin_opt {
        if write_chat_job(stdin).is_ok() {
            send_ok = true;
        }
    }
    if !send_ok && reused && !handles.cancelled.load(Ordering::Relaxed) {
        // Stale resident pipe closed right before write; transparently spawn a fresh worker once.
        let _ = handles.send_failed();
        match spawn_fresh(&handles) {
            Ok(pipes) => {
                stdin_opt = pipes.0;
                reader_opt = pipes.1;
                if let Some(ref mut stdin) = stdin_opt {
                    send_ok = write_chat_job(stdin).is_ok();
                }
            }
            Err(msg) => {
                finish_error(msg, &mut on_done);
                return;
            }
        }
    }
    if !send_ok {
        finish_error(handles.send_failed(), &mut on_done);
        return;
    }

    let mut answer_bytes: Vec<u8> = Vec::new();
    let mut last_emit = Instant::now();
    let mut saw_result = false;
    let mut code: i32 = 3;
    if let Some(ref mut reader) = reader_opt {
        let mut line = String::new();
        while read_bounded_line(reader, &mut line, 64 * 1024).unwrap_or(0) > 0 {
            let trimmed = line.trim_end_matches(&['\r', '\n'][..]);
            if let Some(rc_s) = trimmed.strip_prefix("R ") {
                code = rc_s.trim().parse::<i32>().unwrap_or(3);
                saw_result = true;
                break;
            } else if let Some(msg) = device_status(trimmed) {
                on_stream(entry_id, 1, msg);
            } else if let Some(rest) = trimmed.strip_prefix("P ") {
                let mut nums = rest.split_whitespace();
                if let (Some(ds), Some(ts)) = (nums.next(), nums.next()) {
                    if let (Ok(d), Ok(t)) = (ds.parse::<i64>(), ts.parse::<i64>()) {
                        let msg = if d == t {
                            "返答を生成中".to_string()
                        } else if t > 128 {
                            format!("入力を処理中　{d} / {t}")
                        } else {
                            "入力を処理中".to_string()
                        };
                        let wifi = wifi_progress(d, nums);
                        on_stream(entry_id, 1, &format!("{msg}{wifi}"));
                    }
                }
            } else if let Some(len_s) = trimmed.strip_prefix("T ") {
                if let Ok(n) = len_s.trim().parse::<usize>() {
                    if !read_piece(reader, &mut answer_bytes, n) {
                        break;
                    }
                    if last_emit.elapsed().as_millis() >= 80 {
                        let text = reply_prefix(&answer_bytes).trim();
                        if !text.is_empty() {
                            on_stream(entry_id, 2, text);
                            last_emit = Instant::now();
                        }
                    }
                }
            }
            line.clear();
        }
    }

    let child_opt = handles.active_child.lock().unwrap_or_else(|e| e.into_inner()).take();
    let cancelled = handles.cancelled.load(Ordering::Relaxed);
    if !cancelled && saw_result && matches!(code, 0 | 4) {
        if let (Some(mut child), Some(stdin), Some(reader)) = (child_opt, stdin_opt, reader_opt) {
            if matches!(child.try_wait(), Ok(None)) {
                let mut slot = handles.chat_resident.lock().unwrap_or_else(|e| e.into_inner());
                *slot = Some(ChatResident {
                    worker_path: worker,
                    mode: mode.to_string(),
                    high_perf,
                    wifi: wifi_cfg,
                    child: Some(child),
                    stdin: Some(stdin),
                    reader: Some(reader),
                    last_used: Instant::now(),
                });
            } else {
                let _ = child.wait();
            }
        }
    } else {
        drop(stdin_opt);
        drop(reader_opt);
        if let Some(mut child) = child_opt {
            if !saw_result {
                if let Some(c) = child.wait().ok().and_then(|s| s.code()) {
                    code = c;
                }
            } else {
                let _ = child.kill();
                let _ = child.wait();
            }
        }
    }

    let text = String::from_utf8_lossy(&answer_bytes);
    let full_reply = text.trim();

    if cancelled {
        if full_reply.is_empty() {
            finish_error("生成を停止しました。", &mut on_done);
        } else {
            finish_ok(full_reply, "stopped", &mut on_done);
        }
        return;
    }

    if code == 1 {
        finish_error("このGGUFを開けません。対応形式やファイルの破損をご確認ください。", &mut on_done);
    } else if code == 2 {
        finish_error("入力が長すぎます。メッセージを短くしてください。", &mut on_done);
    } else if code == 5 {
        finish_error(
            "LoRAを適用できません。ベースモデルに対応したGGUF形式のLoRAを選んでください。",
            &mut on_done,
        );
    } else if !matches!(code, 0 | 4) || full_reply.is_empty() {
        finish_error("返答を生成できません。軽いモデルや短い質問をお試しください。", &mut on_done);
    } else {
        finish_ok(
            full_reply,
            if code == 4 { "limit" } else { "done" },
            &mut on_done,
        );
    }
}

fn read_bounded_line<R: BufRead>(
    reader: &mut R,
    out: &mut String,
    max_bytes: usize,
) -> std::io::Result<usize> {
    out.clear();
    let mut kept = Vec::new();
    let mut total = 0usize;
    loop {
        let buf = reader.fill_buf()?;
        if buf.is_empty() {
            break;
        }
        let (take, found_nl) = match buf.iter().position(|&b| b == b'\n') {
            Some(pos) => (pos + 1, true),
            None => (buf.len(), false),
        };
        if kept.len() < max_bytes {
            let room = max_bytes - kept.len();
            let copy = take.min(room);
            kept.extend_from_slice(&buf[..copy]);
        }
        reader.consume(take);
        total = total.saturating_add(take);
        if found_nl {
            break;
        }
    }
    out.push_str(&String::from_utf8_lossy(&kept));
    Ok(total)
}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    #[test]
    fn bounded_line_truncates_oversize_line_without_losing_next_line() {
        let mut input = "abcdefghij\nnext\n".as_bytes();
        let mut line = String::new();
        let n1 = super::read_bounded_line(&mut input, &mut line, 4).unwrap();
        assert_eq!(n1, 11);
        assert_eq!(line, "abcd");
        let n2 = super::read_bounded_line(&mut input, &mut line, 4).unwrap();
        assert_eq!(n2, 5);
        assert_eq!(line, "next");
    }

    #[test]
    fn wifi_status_reports_only_the_worker_confirmed_capacity() {
        let label = |done: i64, line: &str| super::wifi_progress(done, line.split_whitespace());
        assert_eq!(label(1, ""), "");
        assert_eq!(label(1, "-1 0 0"), "");
        assert_eq!(label(0, "0 0 0"), " · 分散を準備中");
        assert_eq!(label(1, "0 0 0"), " · この端末");
        assert_eq!(label(1, "43"), " · 分散 43 MiB");
        assert_eq!(label(1, "43 2 12"), " · 分散 2台 43 MiB · 自端末GPU 12 MiB");
    }

    use super::*;
    use std::fs;
    use std::os::unix::fs::PermissionsExt;

    #[test]
    fn reply_keeps_complete_pieces_across_split_characters_and_interruption() {
        let mut input = "山と海".as_bytes();
        let mut reply = Vec::new();
        assert!(read_piece(&mut input, &mut reply, 4));
        assert_eq!(reply_prefix(&reply), "山");
        assert!(read_piece(&mut input, &mut reply, 2));
        assert_eq!(reply_prefix(&reply), "山と");
        assert!(!read_piece(&mut input, &mut reply, 1024 * 1024 + 1));
        assert_eq!(input, "海".as_bytes());
        assert!(!read_piece(&mut input, &mut reply, 4));
        assert_eq!(reply, "山と".as_bytes());
    }

    #[test]
    fn both_engines_get_os_limits_and_boost_is_opt_in() {
        for image in [false, true] {
            for boost in [true, false] {
                let job = json!({"image": image, "highPerformance": boost});
                let cmd = worker_command(Path::new("test-worker"), "cpu", &job);
                let setting = |key: &str| {
                    cmd.get_envs()
                        .find(|(k, _)| *k == key)
                        .and_then(|(_, v)| v)
                        .and_then(|v| v.to_str())
                        .unwrap()
                };
                assert_eq!(setting("NAGI_COMPUTE"), "cpu");
                let quota = setting("NAGI_CPU_THREADS");
                assert!(quota.parse::<usize>().is_ok());
                assert_eq!(
                    setting("NAGI_PERFORMANCE_THREADS"),
                    if boost { quota } else { "0" }
                );
                let memory = setting("NAGI_AVAILABLE_MIB");
                assert!(memory.is_empty() || memory.parse::<u64>().is_ok());
                assert!(cmd.get_envs().all(|(k, _)| k != "NAGI_RAM_LIMIT_MIB"));
            }
        }
    }

    #[test]
    fn worker_selection_handles_missing_or_unusable_gpu() {
        let dir = std::env::temp_dir().join(format!("nagi-probe-{}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        let cpu = dir.join("test-worker");
        let gpu = dir.join("test-worker-vk");
        let cancelled = AtomicBool::new(false);
        let choose = |mode| select_worker(&dir, "test-worker", mode, &cancelled);
        fs::write(&cpu, "").unwrap();
        assert_eq!(choose("auto").unwrap(), cpu);
        fs::write(
            &gpu,
            "#!/bin/sh\n[ \"$1\" = --probe ] && [ \"$NAGI_COMPUTE\" != discrete ]\n",
        )
        .unwrap();
        fs::set_permissions(&gpu, fs::Permissions::from_mode(0o700)).unwrap();
        assert_eq!(choose("auto").unwrap(), gpu);
        assert_eq!(choose("integrated").unwrap(), gpu);
        assert_eq!(choose("discrete").unwrap(), cpu);
        assert_eq!(choose("cpu").unwrap(), cpu);
        cancelled.store(true, Ordering::Relaxed);
        assert!(choose("auto").is_err());
        fs::remove_dir_all(dir).unwrap();
    }
}
