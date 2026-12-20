use crate::platform;
use serde_json::{json, Value};
use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

pub struct RunnerHandles {
    pub active_child: Arc<Mutex<Option<Child>>>,
    pub cancelled: Arc<AtomicBool>,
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

fn select_worker(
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

// Keep the CPU budget and memory estimate local to this one worker.
fn worker_command(path: &Path, mode: &str, job: &Value, model: &Path) -> Command {
    let mut cmd = Command::new(path);
    platform::no_window(&mut cmd);
    let boost = job["highPerformance"] == true;
    let threads = if boost {
        std::thread::available_parallelism().map_or(0, |n| n.get())
    } else {
        0
    };
    let room_mib = if boost && job["image"] != true {
        let available = crate::hardware::memory()["available"].as_u64().unwrap_or(0);
        model.metadata().map_or(0, |m| available.saturating_sub(m.len()) >> 20)
    } else {
        0
    };
    cmd.env("NAGI_COMPUTE", mode)
        .env("NAGI_PERFORMANCE_THREADS", threads.to_string())
        .env("NAGI_HEADROOM_MIB", room_mib.to_string())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    cmd
}

fn device_status(line: &str) -> Option<&'static str> {
    match line.trim_end() {
        "D cpu" => Some("モデルを読み込み中（CPU）"),
        "D integrated" => Some("モデルを読み込み中（内蔵GPU）"),
        "D discrete" => Some("モデルを読み込み中（専用GPU）"),
        _ => None,
    }
}

fn write_field(w: &mut impl Write, key: &str, val: &[u8]) -> std::io::Result<()> {
    writeln!(w, "{key}={}", val.len())?;
    w.write_all(val)?;
    w.write_all(b"\n")
}

fn is_safe_uuid(s: &str) -> bool {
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
    let mut partial_text = String::new();

    let finish_error = |reason: &str, on_done: &mut D| {
        let cmd = json!({"op": "finish", "id": entry_id, "reason": reason});
        let raw = {
            let _g = disk_lock.lock().unwrap();
            nagi::execute(data_dir, cmd)
                .map(|v| v.to_string())
                .unwrap_or_else(|_| "{}".to_string())
        };
        on_done(&raw);
    };

    let finish_ok = |reply: &str, status: &str, on_done: &mut D| {
        let cmd = json!({"op": "finish", "id": entry_id, "reply": reply, "status": status});
        let raw = {
            let _g = disk_lock.lock().unwrap();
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

        let mut cmd = worker_command(&worker, mode, &job, &model_file);
        let mut child = match cmd.spawn() {
            Ok(c) => c,
            Err(_) => {
                finish_error("推論エンジンを起動できませんでした。", &mut on_done);
                return;
            }
        };

        if let Some(mut stdin) = child.stdin.take() {
            let write_res = (|| -> std::io::Result<()> {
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
                let _ = child.kill();
                let _ = child.wait();
                finish_error("推論ジョブを送信できませんでした。", &mut on_done);
                return;
            }
        }

        let stdout = child.stdout.take();
        *handles.active_child.lock().unwrap() = Some(child);

        if let Some(out) = stdout {
            let mut reader = BufReader::new(out);
            let mut line = String::new();
            while reader.read_line(&mut line).unwrap_or(0) > 0 {
                if let Some(msg) = device_status(&line) {
                    on_stream(entry_id, 1, msg);
                } else if let Some(rest) = line.trim_end_matches(&['\r', '\n'][..]).strip_prefix("S ") {
                    let mut nums = rest.split_whitespace();
                    if let (Some(done_s), Some(tot_s)) = (nums.next(), nums.next()) {
                        if let (Ok(d), Ok(t)) = (done_s.parse::<i64>(), tot_s.parse::<i64>()) {
                            if t > 0 {
                                let stage = if d >= t {
                                    "画像を仕上げ中"
                                } else {
                                    "画像を生成中"
                                };
                                on_stream(entry_id, 1, &format!("{stage}　{d} / {t}"));
                            }
                        }
                    }
                }
                line.clear();
            }
        }

        let child_opt = handles.active_child.lock().unwrap().take();
        let status = child_opt.and_then(|mut c| c.wait().ok());
        if handles.cancelled.load(Ordering::Relaxed) {
            let _ = std::fs::remove_file(&out_path);
            finish_error("生成を停止しました。", &mut on_done);
            return;
        }
        let ok = status.map(|s| s.success()).unwrap_or(false) && out_path.is_file();
        if !ok {
            let _ = std::fs::remove_file(&out_path);
            let msg = if !adapters.is_empty() {
                "LoRAと画像モデルの組み合わせを確認してください。LoRAをオフにして再試行できます。"
                    .to_string()
            } else {
                let fmt = job["imageFormat"].as_str().unwrap_or("この方式");
                format!("{fmt}で画像を生成できません。ファイルの組み合わせと空きメモリをご確認ください。")
            };
            finish_error(&msg, &mut on_done);
            return;
        }
        finish_ok("", "done", &mut on_done);
        return;
    }

    // Chat inference path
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

    let mut cmd = worker_command(&worker, mode, &job, &model_file);
    let mut child = match cmd.spawn() {
        Ok(c) => c,
        Err(_) => {
            finish_error("推論エンジンを起動できませんでした。", &mut on_done);
            return;
        }
    };

    if let Some(mut stdin) = child.stdin.take() {
        let write_res = (|| -> std::io::Result<()> {
            write_field(&mut stdin, "model", model_file.to_string_lossy().as_bytes())?;
            write_field(
                &mut stdin,
                "budget",
                job["budget"].as_i64().unwrap_or(512).to_string().as_bytes(),
            )?;
            for turn in turns {
                write_field(&mut stdin, "turn", turn.as_str().unwrap_or("").as_bytes())?;
            }
            for (p, w) in &adapters {
                write_field(&mut stdin, "lora_path", p.as_bytes())?;
                write_field(&mut stdin, "lora_weight", w.to_string().as_bytes())?;
            }
            stdin.write_all(b"END\n")?;
            stdin.flush()
        })();
        if write_res.is_err() {
            let _ = child.kill();
            let _ = child.wait();
            finish_error("推論ジョブを送信できませんでした。", &mut on_done);
            return;
        }
    }

    let stdout = child.stdout.take();
    *handles.active_child.lock().unwrap() = Some(child);

    let mut answer_bytes: Vec<u8> = Vec::new();
    let mut last_emit = Instant::now();
    if let Some(out) = stdout {
        let mut reader = BufReader::new(out);
        let mut line = String::new();
        while reader.read_line(&mut line).unwrap_or(0) > 0 {
            let trimmed = line.trim_end_matches(&['\r', '\n'][..]);
            if let Some(msg) = device_status(trimmed) {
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
                        on_stream(entry_id, 1, &msg);
                    }
                }
            } else if let Some(len_s) = trimmed.strip_prefix("T ") {
                if let Ok(n) = len_s.trim().parse::<usize>() {
                    if n <= 1024 * 1024 {
                        let mut chunk = vec![0u8; n];
                        if reader.read_exact(&mut chunk).is_ok() {
                            answer_bytes.extend_from_slice(&chunk);
                            if last_emit.elapsed().as_millis() >= 80 {
                                let valid_len = match std::str::from_utf8(&answer_bytes) {
                                    Ok(_) => answer_bytes.len(),
                                    Err(e) => e.valid_up_to(),
                                };
                                let txt = std::str::from_utf8(&answer_bytes[..valid_len])
                                    .unwrap_or("")
                                    .trim();
                                if !txt.is_empty() {
                                    partial_text = txt.to_string();
                                    on_stream(entry_id, 2, &partial_text);
                                    last_emit = Instant::now();
                                }
                            }
                        } else {
                            break;
                        }
                    }
                }
            }
            line.clear();
        }
    }

    let child_opt = handles.active_child.lock().unwrap().take();
    let code = child_opt
        .and_then(|mut c| c.wait().ok())
        .and_then(|s| s.code())
        .unwrap_or(3);

    let full_reply = String::from_utf8_lossy(&answer_bytes).trim().to_string();
    if !full_reply.is_empty() {
        partial_text = full_reply.clone();
    }

    if handles.cancelled.load(Ordering::Relaxed) {
        if partial_text.is_empty() {
            finish_error("生成を停止しました。", &mut on_done);
        } else {
            finish_ok(&partial_text, "stopped", &mut on_done);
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
    } else if code == 3 || full_reply.is_empty() {
        finish_error("返答を生成できません。軽いモデルや短い質問をお試しください。", &mut on_done);
    } else {
        finish_ok(&full_reply, if code == 4 { "limit" } else { "done" }, &mut on_done);
    }
}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use super::*;
    use std::fs;
    use std::os::unix::fs::PermissionsExt;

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
