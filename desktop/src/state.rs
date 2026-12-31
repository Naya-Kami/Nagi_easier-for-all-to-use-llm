use crate::{download, hardware, inference, inspect, platform};
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};
use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::Child;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc::{self, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Instant, SystemTime, UNIX_EPOCH};

const MAX_BYTES: u64 = 32 * 1024 * 1024 * 1024;

struct SinglePick {
    path: PathBuf,
    name: String,
    size: u64,
}

struct ImageSelection {
    path: PathBuf,
    token: String,
    name: String,
    matches: HashSet<String>,
    variant: String,
    prediction: String,
    issues: Value,
    size: u64,
    pad: u64,
    is_component: bool,
    is_gguf: bool,
}

pub struct SseHub {
    clients: Mutex<Vec<Sender<String>>>,
    pub active_count: AtomicUsize,
    pub ever_connected: AtomicBool,
    pub last_zero_at: Mutex<Option<Instant>>,
}

impl SseHub {
    pub fn new() -> Self {
        Self {
            clients: Mutex::new(Vec::new()),
            active_count: AtomicUsize::new(0),
            ever_connected: AtomicBool::new(false),
            last_zero_at: Mutex::new(Some(Instant::now())),
        }
    }

    pub fn subscribe(&self) -> (mpsc::Receiver<String>, usize) {
        let (tx, rx) = mpsc::channel();
        self.clients.lock().unwrap_or_else(|e| e.into_inner()).push(tx);
        self.ever_connected.store(true, Ordering::Relaxed);
        let n = self.active_count.fetch_add(1, Ordering::Relaxed) + 1;
        *self.last_zero_at.lock().unwrap_or_else(|e| e.into_inner()) = None;
        (rx, n)
    }

    pub fn disconnect(&self) {
        let prev = self.active_count.fetch_sub(1, Ordering::Relaxed);
        if prev <= 1 {
            *self.last_zero_at.lock().unwrap_or_else(|e| e.into_inner()) = Some(Instant::now());
        }
    }

    pub fn emit(&self, event: &str, data: Value) {
        let msg = format!("event: {event}\ndata: {data}\n\n");
        let mut guard = self.clients.lock().unwrap_or_else(|e| e.into_inner());
        guard.retain(|tx| tx.send(msg.clone()).is_ok());
    }
}

#[derive(Clone)]
struct ActiveJob {
    id: String,
    chat_id: String,
    code: u8,
    text: String,
}

#[derive(Clone)]
struct ActiveTransfer {
    download: bool,
    title: String,
    done: u64,
    total: u64,
    verifying: bool,
}

#[derive(Clone)]
struct LastTransfer {
    seq: u64,
    outcome: String,
    message: String,
}

pub struct AppState {
    pub data_dir: PathBuf,
    pub exe_dir: PathBuf,
    pub auth_token: String,
    pub disk_lock: Mutex<()>,
    pub hub: SseHub,
    pub sleep: platform::SleepInhibitor,

    wifi: Mutex<crate::wifi::Wifi>,
    single_pick: Mutex<Option<SinglePick>>,
    image_slots: Mutex<HashMap<String, ImageSelection>>,

    transfer_active: AtomicBool,
    transfer_cancelled: Arc<AtomicBool>,
    transfer_child: Arc<Mutex<Option<Child>>>,
    active_transfer: Mutex<Option<ActiveTransfer>>,
    last_transfer: Mutex<Option<LastTransfer>>,

    inference_running: Arc<AtomicBool>,
    inference_cancelled: Arc<AtomicBool>,
    inference_child: Arc<Mutex<Option<Child>>>,
    chat_resident: Arc<Mutex<Option<inference::ChatResident>>>,
    active_job: Arc<Mutex<Option<ActiveJob>>>,
}

impl AppState {
    pub fn new(data_dir: PathBuf, exe_dir: PathBuf, auth_token: String) -> Self {
        let state = Self {
            data_dir,
            exe_dir,
            auth_token,
            disk_lock: Mutex::new(()),
            hub: SseHub::new(),
            sleep: platform::SleepInhibitor::new(),
            wifi: Mutex::default(),
            single_pick: Mutex::new(None),
            image_slots: Mutex::new(HashMap::new()),
            transfer_active: AtomicBool::new(false),
            transfer_cancelled: Arc::new(AtomicBool::new(false)),
            transfer_child: Arc::new(Mutex::new(None)),
            active_transfer: Mutex::new(None),
            last_transfer: Mutex::new(None),
            inference_running: Arc::new(AtomicBool::new(false)),
            inference_cancelled: Arc::new(AtomicBool::new(false)),
            inference_child: Arc::new(Mutex::new(None)),
            chat_resident: Arc::new(Mutex::new(None)),
            active_job: Arc::new(Mutex::new(None)),
        };
        state.startup_recover();
        state
    }

    pub fn busy(&self) -> bool {
        self.transfer_active.load(Ordering::Relaxed)
            || self.inference_running.load(Ordering::Relaxed)
    }

    pub fn status_json(&self) -> Value {
        let mut out = json!({});
        if let Some(j) = self.active_job.lock().unwrap_or_else(|e| e.into_inner()).clone() {
            out["activeJob"] = json!({
                "id": j.id,
                "chatId": j.chat_id,
                "code": j.code,
                "text": j.text,
            });
        }
        if let Some(t) = self.active_transfer.lock().unwrap_or_else(|e| e.into_inner()).clone() {
            out["activeTransfer"] = json!({
                "download": t.download,
                "title": t.title,
                "done": t.done,
                "total": t.total,
                "verifying": t.verifying,
            });
        } else if let Some(last) = self.last_transfer.lock().unwrap_or_else(|e| e.into_inner()).clone() {
            let mut obj = json!({
                "seq": last.seq,
                "outcome": last.outcome,
            });
            if !last.message.is_empty() {
                obj["message"] = json!(last.message);
            }
            out["lastTransfer"] = obj;
        }
        out
    }

    fn attach_status(&self, obj: &mut Value) {
        let st = self.status_json();
        if let Some(j) = st.get("activeJob") {
            obj["activeJob"] = j.clone();
        }
        if let Some(t) = st.get("activeTransfer") {
            obj["activeTransfer"] = t.clone();
        }
    }

    pub fn cancel_transfer(&self) {
        self.transfer_cancelled.store(true, Ordering::Relaxed);
        if let Some(c) = self.transfer_child.lock().unwrap_or_else(|e| e.into_inner()).as_mut() {
            let _ = c.kill();
        }
    }

    pub fn cancel_inference(&self) {
        self.inference_cancelled.store(true, Ordering::Relaxed);
        if let Some(c) = self.inference_child.lock().unwrap_or_else(|e| e.into_inner()).as_mut() {
            let _ = c.kill();
        }
    }

    pub fn reap_idle_resident(&self) {
        if !self.inference_running.load(Ordering::SeqCst) {
            inference::reap_idle_chat_resident(
                &self.chat_resident,
                std::time::Duration::from_secs(180),
            );
        }
    }

    pub fn shutdown(&self) {
        self.cancel_transfer();
        self.cancel_inference();
        inference::clear_chat_resident(&self.chat_resident);
        self.wifi.lock().unwrap_or_else(|e| e.into_inner()).shutdown();
        self.sleep.clear();
    }

    fn startup_recover(&self) {
        let _g = self.disk_lock.lock().unwrap_or_else(|e| e.into_inner());
        let _ = fs::create_dir_all(&self.data_dir);
        if let Ok(entries) = fs::read_dir(&self.data_dir) {
            let mut adding_markers: Vec<(std::path::PathBuf, String)> = Vec::new();
            for entry in entries.flatten() {
                let name = entry.file_name().to_string_lossy().into_owned();
                if let Some(id) = name.strip_suffix(".importing") {
                    if crate::inference::is_safe_uuid(id) {
                        let _ = fs::remove_file(entry.path());
                    }
                } else if let Some(id) = name.strip_suffix(".adding") {
                    if crate::inference::is_safe_uuid(id) {
                        adding_markers.push((entry.path(), id.to_string()));
                    }
                }
            }
            if !adding_markers.is_empty() {
                if let Ok(st) = nagi::execute(&self.data_dir, json!({"op": "storage", "fourB": true})) {
                    let mut saved = HashSet::new();
                    if let Some(models) = st["models"].as_array() {
                        for m in models {
                            if let Some(id) = m["id"].as_str() {
                                saved.insert(id.to_string());
                            }
                        }
                    }
                    for (marker, id) in adding_markers {
                        if !saved.contains(id.as_str()) {
                            let prefix = format!("{id}.model");
                            let mut all_ok = true;
                            if let Ok(files) = fs::read_dir(&self.data_dir) {
                                for f in files.flatten() {
                                    let fnm = f.file_name().to_string_lossy().into_owned();
                                    if fnm == prefix || fnm.starts_with(&(prefix.clone() + ".")) {
                                        if fs::remove_file(f.path()).is_err() {
                                            all_ok = false;
                                        }
                                    }
                                }
                            }
                            if !all_ok {
                                continue;
                            }
                        }
                        let _ = fs::remove_file(marker);
                    }
                }
            }
        }
    }

    fn call_core(&self, mut obj: Value) -> Result<Value, String> {
        let op = obj["op"].as_str().unwrap_or("").to_string();
        obj["fourB"] = json!(true);
        obj["lite"] = json!(false);
        obj["verifyFiles"] = json!(true);
        let free = platform::free_disk_space(&self.data_dir);
        if op == "storage" || op == "menu" {
            let partial = download::partial_path(&self.data_dir);
            let bytes = fs::metadata(partial).map(|m| m.len()).unwrap_or(0);
            obj["setup"] = json!({
                "total": download::BYTES,
                "bytes": bytes,
                "free": free,
                "reserve": download::RESERVE,
                "ram": hardware::total_ram(),
            });
        }
        if op == "storage" {
            obj["free"] = json!(free);
        }
        nagi::execute(&self.data_dir, obj).map_err(|s| s.to_string())
    }

    fn copy_with_progress(
        &self,
        src: &Path,
        dst: &Path,
        offset: u64,
        total: u64,
        expected: Option<u64>,
    ) -> Result<u64, String> {
        let mut input = File::open(src)
            .map_err(|_| "ファイルを開けません。端末内のファイルをご確認ください。".to_string())?;
        let mut out = File::create(dst)
            .map_err(|_| "ファイルを保存できません。空き容量をご確認ください。".to_string())?;
        let mut buf = vec![0u8; download::BLOCK];
        let mut copied = 0u64;
        let mut last_report = Instant::now();
        self.emit_progress(offset, total, false);
        loop {
            if self.transfer_cancelled.load(Ordering::Relaxed) {
                return Err("コピーを中止しました".to_string());
            }
            let n = input
                .read(&mut buf)
                .map_err(|_| "ファイルを読み込めませんでした。".to_string())?;
            if n == 0 {
                break;
            }
            copied += n as u64;
            if copied > MAX_BYTES {
                return Err("ファイルが大きすぎます。".to_string());
            }
            out.write_all(&buf[..n])
                .map_err(|_| "ファイルを保存できません。空き容量をご確認ください。".to_string())?;
            if last_report.elapsed().as_millis() >= 120 {
                self.emit_progress(offset + copied, total, false);
                last_report = Instant::now();
            }
        }
        out.flush()
            .map_err(|_| "ファイルを保存できません。空き容量をご確認ください。".to_string())?;
        if let Some(exp) = expected {
            if copied != exp {
                return Err("ファイルが途中で切れています。再取得してください。".to_string());
            }
        }
        self.emit_progress(offset + copied, total, true);
        Ok(copied)
    }

    // Stream-copy a Safetensors file while padding its JSON header with trailing
    // spaces so (8 + header_len) is 16-byte aligned for mmap in stable-diffusion.cpp.
    fn copy_safetensors_aligned(
        &self,
        src: &Path,
        dst: &Path,
        offset: u64,
        total: u64,
        raw_expected: u64,
        expected_pad: u64,
    ) -> Result<u64, String> {
        let mut input = File::open(src)
            .map_err(|_| "ファイルを開けません。端末内のファイルをご確認ください。".to_string())?;
        let mut out = File::create(dst)
            .map_err(|_| "ファイルを保存できません。空き容量をご確認ください。".to_string())?;
        self.emit_progress(offset, total, false);
        let written = copy_safetensors_stream(
            &mut input,
            &mut out,
            raw_expected,
            expected_pad,
            || self.transfer_cancelled.load(Ordering::Relaxed),
            |done| self.emit_progress(offset + done, total, false),
        )?;
        self.emit_progress(offset + written, total, true);
        Ok(written)
    }

    fn emit_progress(&self, done: u64, total: u64, verifying: bool) {
        if let Some(t) = self.active_transfer.lock().unwrap_or_else(|e| e.into_inner()).as_mut() {
            t.done = done;
            t.total = total;
            t.verifying = verifying;
        }
        self.hub.emit(
            "progress",
            json!({"done": done, "total": total, "verifying": verifying}),
        );
    }

    pub fn perform(self: &Arc<Self>, raw: &str) -> Value {
        match self.perform_inner(raw) {
            Ok(v) => v,
            Err(msg) => json!({"failure": msg}),
        }
    }

    fn perform_inner(self: &Arc<Self>, raw: &str) -> Result<Value, String> {
        let mut a: Value =
            serde_json::from_str(raw).map_err(|_| "操作を完了できませんでした。".to_string())?;
        let op = a["op"]
            .as_str()
            .ok_or_else(|| "操作を完了できませんでした。".to_string())?
            .to_string();

        if op == "wifi" {
            let command = a["command"].as_str().unwrap_or_default();
            let value = self.wifi.lock().unwrap_or_else(|e| e.into_inner()).request(&self.exe_dir, command)?;
            return Ok(json!({"value": value}));
        }
        if op == "hardware" {
            return Ok(hardware::models(&self.exe_dir));
        }
        if op == "memory" {
            return Ok(hardware::memory());
        }
        if op == "bgStatus" {
            return Ok(self.status_json());
        }

        if self.transfer_active.load(Ordering::Relaxed)
            && !matches!(
                op.as_str(),
                "haptic"
                    | "copy"
                    | "menu"
                    | "load"
                    | "open"
                    | "history"
                    | "storage"
                    | "prompts"
                    | "imageComponents"
                    | "componentStatus"
            )
        {
            return Err("ファイルの保存が終わるまでお待ちください。".to_string());
        }

        match op.as_str() {
            "haptic" | "copy" => return Ok(json!({})),
            "stop" => {
                self.cancel_inference();
                inference::clear_chat_resident(&self.chat_resident);
                return Ok(json!({}));
            }
            "discard4B" => {
                let p = download::partial_path(&self.data_dir);
                let _g = self.disk_lock.lock().unwrap_or_else(|e| e.into_inner());
                download::discard(&p)?;
                return Ok(json!({}));
            }
            "download4B" | "downloadComponent" => {
                if self.inference_running.load(Ordering::Relaxed) {
                    return Err("現在は取得できません。".to_string());
                }
                return self.run_transfer(true, a);
            }
            "discardComponent" | "imageComponents" | "componentStatus" => {
                let _g = self.disk_lock.lock().unwrap_or_else(|e| e.into_inner());
                return self.call_core(a);
            }
            "useComponent" => {
                let cid = a["id"].as_str().unwrap_or("").to_string();
                let slot = a["slot"].as_str().unwrap_or("").to_string();
                if !slot.bytes().all(|b| b.is_ascii_lowercase()) || slot.is_empty() || slot.len() > 16 {
                    return Err("選択欄を確認してください。".to_string());
                }
                let preset = nagi::image_formats::component_json(&cid).map_err(|e| e.to_string())?;
                let path = nagi::image_formats::component_file(&self.data_dir, &cid)
                    .map_err(|e| e.to_string())?;
                let expected = preset["bytes"].as_u64().unwrap_or(0);
                let len = fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
                if !path.is_file() || len != expected {
                    return Err("共有部品が見つかりません。ダウンロードしてください。".to_string());
                }
                let (header, real_len) = inspect::read_safetensors_header(&path)?;
                let probe = nagi::image_formats::probe(&header, Some(real_len))
                    .map_err(|e| e.to_string())?;
                let mut matches = HashSet::new();
                if let Some(list) = probe["matches"].as_array() {
                    for entry in list {
                        let f = entry["format"].as_str().unwrap_or("");
                        let r = entry["role"].as_str().unwrap_or("");
                        if !f.is_empty() && !r.is_empty() {
                            matches.insert(format!("{f}:{r}"));
                        }
                    }
                }
                if matches.is_empty() {
                    let f = probe["format"].as_str().unwrap_or("");
                    let r = probe["role"].as_str().unwrap_or("");
                    if !f.is_empty() && !r.is_empty() {
                        matches.insert(format!("{f}:{r}"));
                    }
                }
                let name = preset["fileName"].as_str().unwrap_or("").to_string();
                let size = probe["size"].as_u64().unwrap_or(real_len);
                let token = platform::uuid_v4();
                let free = platform::free_disk_space(&self.data_dir);
                let pad = inspect::safetensors_pad(header.len() as u64);
                let item = json!({
                    "file": name,
                    "size": size,
                    "pad": pad,
                    "free": free,
                    "reserve": download::RESERVE,
                    "probe": probe.clone(),
                    "token": token,
                    "componentId": cid,
                });
                let sel = ImageSelection {
                    path,
                    token,
                    name,
                    matches,
                    variant: probe["variant"].as_str().unwrap_or("").to_string(),
                    prediction: probe["prediction"].as_str().unwrap_or("").to_string(),
                    issues: probe["issues"].clone(),
                    size,
                    pad,
                    is_component: true,
                    is_gguf: false,
                };
                self.image_slots.lock().unwrap_or_else(|e| e.into_inner()).insert(slot, sel);
                return Ok(item);
            }
            "register" | "registerLora" => {
                if self.inference_running.load(Ordering::Relaxed) {
                    return Err("生成を停止してから追加してください。".to_string());
                }
                inference::clear_chat_resident(&self.chat_resident);
                return self.run_transfer(false, a);
            }
            "pick" => {
                let slot = a["slot"].as_str().unwrap_or("").to_string();
                let filter = if slot.is_empty() {
                    None
                } else {
                    Some("image")
                };
                let title = if slot.is_empty() {
                    "モデル・LoRAを選択"
                } else {
                    "画像モデルのファイルを選択"
                };
                let Some(path) = platform::pick_open_file(title, filter)? else {
                    return Ok(json!({"cancelled": true}));
                };
                let name = path
                    .file_name()
                    .and_then(|n| n.to_str())
                    .filter(|n| !n.is_empty())
                    .ok_or_else(|| "ファイル名を取得できません。".to_string())?
                    .to_string();
                let size = fs::metadata(&path)
                    .map_err(|_| "ファイル情報を取得できません。".to_string())?
                    .len();
                let free = platform::free_disk_space(&self.data_dir);
                let mut item = json!({
                    "file": name,
                    "size": size,
                    "free": free,
                    "reserve": download::RESERVE,
                });
                if !slot.is_empty() {
                    if !slot.bytes().all(|b| b.is_ascii_lowercase()) || slot.len() > 16 {
                        return Err("選択欄を確認してください。".to_string());
                    }
                    let flexible = a["flexible"].as_bool().unwrap_or(false);
                    let (header, len, is_gguf) = inspect::read_image_header(&path)?;
                    let probe = nagi::image_formats::probe_for(&header, Some(len), flexible)
                        .map_err(|e| e.to_string())?;
                    let mut matches = HashSet::new();
                    if let Some(list) = probe["matches"].as_array() {
                        for entry in list {
                            let f = entry["format"].as_str().unwrap_or("");
                            let r = entry["role"].as_str().unwrap_or("");
                            if !f.is_empty() && !r.is_empty() {
                                matches.insert(format!("{f}:{r}"));
                            }
                        }
                    }
                    if matches.is_empty() {
                        let f = probe["format"].as_str().unwrap_or("");
                        let r = probe["role"].as_str().unwrap_or("");
                        if !f.is_empty() && !r.is_empty() {
                            matches.insert(format!("{f}:{r}"));
                        }
                    }
                    let token = platform::uuid_v4();
                    let pad = if is_gguf {
                        0
                    } else {
                        inspect::safetensors_pad(header.len() as u64)
                    };
                    item["size"] = json!(probe["size"].as_u64().unwrap_or(size));
                    item["pad"] = json!(pad);
                    item["probe"] = probe.clone();
                    item["token"] = json!(token);
                    let sel = ImageSelection {
                        path,
                        token,
                        name,
                        matches,
                        variant: probe["variant"].as_str().unwrap_or("").to_string(),
                        prediction: probe["prediction"].as_str().unwrap_or("").to_string(),
                        issues: probe["issues"].clone(),
                        size: item["size"].as_u64().unwrap_or(size),
                        pad,
                        is_component: false,
                        is_gguf,
                    };
                    self.image_slots.lock().unwrap_or_else(|e| e.into_inner()).insert(slot, sel);
                } else {
                    *self.single_pick.lock().unwrap_or_else(|e| e.into_inner()) = Some(SinglePick { path, name, size });
                }
                return Ok(item);
            }
            "export" => {
                let id = a["id"]
                    .as_str()
                    .ok_or_else(|| "画像を保存できませんでした。".to_string())?;
                if id.len() != 36
                    || !id
                        .bytes()
                        .all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f' | b'-'))
                {
                    return Err("画像を保存できませんでした。".to_string());
                }
                let src = self.data_dir.join(format!("{id}.img"));
                if !src.is_file() {
                    return Err("保存する画像が見つかりませんでした。".to_string());
                }
                let default_name = format!("Nagi-{}.png", &id[..8]);
                let Some(dest) = platform::pick_save_png(&default_name)? else {
                    return Ok(json!({"cancelled": true}));
                };
                fs::copy(&src, &dest)
                    .map_err(|_| "画像を保存できませんでした。".to_string())?;
                return Ok(json!({}));
            }
            "send" => {
                if self.inference_running.load(Ordering::Relaxed) {
                    return Err("生成中です。".to_string());
                }
                let id = platform::uuid_v4();
                let now = SystemTime::now()
                    .duration_since(UNIX_EPOCH)
                    .map(|d| d.as_millis() as u64)
                    .unwrap_or(0);
                a["id"] = json!(id);
                a["time"] = json!(now);

                let disk = self.disk_lock.lock().unwrap_or_else(|e| e.into_inner());
                // Admission and saving the turn must be one operation. A
                // concurrent send must not leave an orphaned history entry.
                if self.inference_running.load(Ordering::SeqCst) {
                    return Err("生成中です。".into());
                }
                if self.transfer_active.load(Ordering::SeqCst) {
                    return Err("ファイルの保存が終わるまでお待ちください。".into());
                }
                let out = self.call_core(a)?;
                if let Some(mut job) = out.get("job").cloned() {
                    self.inference_cancelled.store(false, Ordering::Relaxed);
                    self.inference_running.store(true, Ordering::SeqCst);
                    let chat_id = out["view"]["chat"]["id"]
                        .as_str()
                        .unwrap_or(&id)
                        .to_string();
                    *self.active_job.lock().unwrap_or_else(|e| e.into_inner()) = Some(ActiveJob {
                        id: id.clone(),
                        chat_id,
                        code: 1,
                        text: "モデルを読み込み中".to_string(),
                    });
                    drop(disk);
                    let me = Arc::clone(self);
                    let entry_id = id.clone();
                    let worker = std::thread::Builder::new().spawn(move || {
                        let _sleep_guard = me.sleep.hold();
                        // Pairing can be slow. Wait only after accepting the
                        // turn and releasing the disk lock. Only the private
                        // job copy receives session keys.
                        job["wifi"] = Value::String(me.wifi.lock().unwrap_or_else(|e| e.into_inner()).config());
                        let handles = inference::RunnerHandles {
                            active_child: Arc::clone(&me.inference_child),
                            chat_resident: Arc::clone(&me.chat_resident),
                            cancelled: Arc::clone(&me.inference_cancelled),
                        };
                        inference::run_job(
                            &me.data_dir,
                            &me.exe_dir,
                            &entry_id,
                            job,
                            &me.disk_lock,
                            handles,
                            |eid, code, text| {
                                if let Some(cur) = me.active_job.lock().unwrap_or_else(|e| e.into_inner()).as_mut() {
                                    if cur.id == eid {
                                        cur.code = code;
                                        cur.text = text.to_string();
                                    }
                                }
                                me.hub.emit(
                                    "stream",
                                    json!({"id": eid, "code": code, "text": text}),
                                );
                            },
                            |raw_done| {
                                // Release once. A second clear after run_job
                                // could overwrite the following job's state.
                                *me.active_job.lock().unwrap_or_else(|e| e.into_inner()) = None;
                                me.inference_running.store(false, Ordering::SeqCst);
                                me.hub.emit("done", json!({"raw": raw_done}));
                            },
                        );
                    });
                    if worker.is_err() {
                        let reason = "生成用のスレッドを開始できませんでした。";
                        let _disk = self.disk_lock.lock().unwrap_or_else(|e| e.into_inner());
                        let _ = self.call_core(json!({"op":"finish", "id":id, "reason":reason}));
                        *self.active_job.lock().unwrap_or_else(|e| e.into_inner()) = None;
                        self.inference_running.store(false, Ordering::SeqCst);
                        return Err(reason.into());
                    }
                }
                return Ok(out);
            }
            "menu" | "load" => {
                let mut out = {
                    let _g = self.disk_lock.lock().unwrap_or_else(|e| e.into_inner());
                    self.call_core(a)?
                };
                self.attach_status(&mut out);
                return Ok(out);
            }
            "favorite" | "history" | "rename" | "open" | "new" | "remove" | "settings"
            | "appearance" | "prompts" | "savePrompt" | "deletePrompt"
            | "storage" | "select" => {
                let _g = self.disk_lock.lock().unwrap_or_else(|e| e.into_inner());
                if op == "select" {
                    inference::clear_chat_resident(&self.chat_resident);
                }
                return self.call_core(a);
            }
            "forget" | "renameModel" | "setLoras" | "forgetLora" | "disableBuiltin"
            | "restoreBuiltin" => {
                let _g = self.disk_lock.lock().unwrap_or_else(|e| e.into_inner());
                if self.inference_running.load(Ordering::SeqCst) {
                    return Err("生成を停止してからモデルを管理してください。".to_string());
                }
                // Release any resident worker mmap handles before removing/editing model or LoRA files.
                inference::clear_chat_resident(&self.chat_resident);
                return self.call_core(a);
            }
            _ => return Err("操作を完了できませんでした。".to_string()),
        }
    }

    fn run_transfer(self: &Arc<Self>, download_4b: bool, a: Value) -> Result<Value, String> {
        {
            let _disk = self.disk_lock.lock().unwrap_or_else(|e| e.into_inner());
            if self.inference_running.load(Ordering::SeqCst) {
                return Err("生成中です。".into());
            }
            if self.transfer_active.load(Ordering::SeqCst) {
                return Err("ファイルの保存が終わるまでお待ちください。".into());
            }
            self.transfer_cancelled.store(false, Ordering::Relaxed);
            self.transfer_active.store(true, Ordering::SeqCst);
        }
        let _sleep_guard = self.sleep.hold();
        let op = a["op"].as_str().unwrap_or("");
        let title = if op == "download4B" {
            "Qwen3.5 4B".to_string()
        } else if op == "downloadComponent" {
            let cid = a["id"].as_str().unwrap_or("");
            nagi::image_formats::component_json(cid)
                .ok()
                .and_then(|v| v["label"].as_str().map(|s| s.to_string()))
                .unwrap_or_else(|| "共有部品".to_string())
        } else {
            a["name"].as_str().unwrap_or("").to_string()
        };
        *self.active_transfer.lock().unwrap_or_else(|e| e.into_inner()) = Some(ActiveTransfer {
            download: download_4b,
            title,
            done: 0,
            total: 0,
            verifying: false,
        });
        let res = self.execute_transfer(download_4b, a);
        let raw_event = match &res {
            Ok(v) => v.to_string(),
            Err(msg) => json!({"failure": msg}).to_string(),
        };
        let cancelled = self.transfer_cancelled.load(Ordering::Relaxed);
        {
            let mut last = self.last_transfer.lock().unwrap_or_else(|e| e.into_inner());
            let next_seq = last.as_ref().map(|l| l.seq).unwrap_or(0).saturating_add(1);
            let (outcome, message) = match &res {
                Ok(v) if v.get("failure").is_some() => (
                    if cancelled { "cancelled" } else { "failure" }.to_string(),
                    v["failure"].as_str().unwrap_or("").to_string(),
                ),
                Ok(_) => ("ok".to_string(), String::new()),
                Err(msg) => (
                    if cancelled { "cancelled" } else { "failure" }.to_string(),
                    msg.clone(),
                ),
            };
            *last = Some(LastTransfer {
                seq: next_seq,
                outcome,
                message,
            });
        }
        *self.active_transfer.lock().unwrap_or_else(|e| e.into_inner()) = None;
        self.transfer_active.store(false, Ordering::SeqCst);
        self.hub.emit("transferDone", json!({"raw": raw_event}));
        res
    }

    fn execute_transfer(self: &Arc<Self>, download_4b: bool, mut a: Value) -> Result<Value, String> {
        if download_4b && a["op"].as_str() == Some("downloadComponent") {
            let cid = a["id"].as_str().unwrap_or("").to_string();
            let preset = nagi::image_formats::component_json(&cid).map_err(|e| e.to_string())?;
            let url = preset["url"].as_str().unwrap_or("");
            let bytes = preset["bytes"].as_u64().unwrap_or(0);
            let sha256 = preset["sha256"].as_str().unwrap_or("");
            let target = nagi::image_formats::component_file(&self.data_dir, &cid)
                .map_err(|e| e.to_string())?;
            let part = nagi::image_formats::component_part(&self.data_dir, &cid)
                .map_err(|e| e.to_string())?;
            let mut verified = false;
            if target.is_file() && fs::metadata(&target).map(|m| m.len()).unwrap_or(0) == bytes {
                let me = Arc::clone(self);
                let hash = download::sha256_file(
                    &target,
                    bytes,
                    &self.transfer_cancelled,
                    move |done, total, ver| me.emit_progress(done, total, ver),
                )?;
                if hash == sha256 {
                    verified = true;
                } else {
                    let _ = fs::remove_file(&target);
                }
            }
            if !verified {
                let free = platform::free_disk_space(&self.data_dir);
                let me = Arc::clone(self);
                download::fetch_url(
                    url,
                    bytes,
                    sha256,
                    &part,
                    free,
                    Arc::clone(&self.transfer_cancelled),
                    Arc::clone(&self.transfer_child),
                    move |done, total, ver| me.emit_progress(done, total, ver),
                )?;
                if self.transfer_cancelled.load(Ordering::Relaxed) {
                    return Err("取得を一時停止しました".to_string());
                }
                if target.exists() {
                    let _ = fs::remove_file(&target);
                }
                fs::rename(&part, &target)
                    .map_err(|_| "共有部品を保存できませんでした。".to_string())?;
            }
            let _g = self.disk_lock.lock().unwrap_or_else(|e| e.into_inner());
            return Ok(json!({
                "componentId": cid,
                "componentState": nagi::image_formats::component_status(&self.data_dir),
            }));
        }
        let image = a["type"].as_str() == Some("image");
        let lora = a["op"].as_str() == Some("registerLora");
        let id = platform::uuid_v4();

        if image && !lora && !download_4b {
            return self.install_image_model(a, &id);
        }

        let stage = if download_4b {
            download::partial_path(&self.data_dir)
        } else {
            self.data_dir.join(format!("{id}.importing"))
        };
        let target = self
            .data_dir
            .join(format!("{id}.{}", if lora { "lora" } else { "model" }));
        let mut keep = false;

        let attempt = (|| -> Result<Value, String> {
            let file_name: String;
            if download_4b {
                let free = platform::free_disk_space(&self.data_dir);
                let me = Arc::clone(self);
                download::fetch(
                    &stage,
                    free,
                    Arc::clone(&self.transfer_cancelled),
                    Arc::clone(&self.transfer_child),
                    move |done, total, ver| me.emit_progress(done, total, ver),
                )?;
                a = json!({
                    "op": "register",
                    "name": "Qwen3.5 4B",
                    "type": "chat",
                    "newChat": a["newChat"].as_bool().unwrap_or(true),
                    "downloaded": true,
                });
                file_name = "Qwen3.5-4B-Q4_K_M.gguf".to_string();
            } else {
                let pick = self
                    .single_pick
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .take()
                    .ok_or_else(|| "ファイルを選択してください。".to_string())?;
                let ext = if image { ".safetensors" } else { ".gguf" };
                if !pick.name.to_ascii_lowercase().ends_with(ext) {
                    return Err(format!("{ext} ファイルを選んでください。"));
                }
                let free = platform::free_disk_space(&self.data_dir);
                if image {
                    let (header, len) = inspect::read_safetensors_header(&pick.path)?;
                    let pad = inspect::safetensors_pad(header.len() as u64);
                    let aligned = len
                        .checked_add(pad)
                        .ok_or_else(|| "ファイルサイズが大きすぎます。".to_string())?;
                    download::check_space(free, aligned)?;
                    self.copy_safetensors_aligned(&pick.path, &stage, 0, aligned, len, pad)?;
                } else {
                    download::check_space(free, pick.size)?;
                    self.copy_with_progress(&pick.path, &stage, 0, pick.size, Some(pick.size))?;
                }
                file_name = pick.name;
            }

            if self.transfer_cancelled.load(Ordering::Relaxed) {
                return Err(if download_4b {
                    "取得を一時停止しました"
                } else {
                    "コピーを中止しました"
                }
                .to_string());
            }

            let preferred = inspect::inspect_model_file(&stage, image, lora)?;
            if download_4b && !preferred {
                return Err("Qwen3.5 4B を確認できませんでした。".to_string());
            }
            if self.transfer_cancelled.load(Ordering::Relaxed) {
                return Err(if download_4b {
                    "取得を一時停止しました"
                } else {
                    "コピーを中止しました"
                }
                .to_string());
            }

            let _g = self.disk_lock.lock().unwrap_or_else(|e| e.into_inner());
            fs::rename(&stage, &target)
                .map_err(|_| "ファイルを保存できませんでした。".to_string())?;
            let final_size = fs::metadata(&target).map(|m| m.len()).unwrap_or(0);
            a["id"] = json!(id);
            a["size"] = json!(final_size);
            a["preferred"] = json!(preferred);
            a["fileName"] = json!(file_name);
            let st = self.call_core(a)?;
            keep = st.get("failure").is_none();
            Ok(st)
        })();

        if !keep {
            if target.exists() {
                if !download_4b || fs::rename(&target, &stage).is_err() {
                    let _ = fs::remove_file(&target);
                }
            }
            if !download_4b {
                let _ = fs::remove_file(&stage);
            }
        }
        attempt
    }

    fn install_image_model(self: &Arc<Self>, request: Value, id: &str) -> Result<Value, String> {
        let catalog = nagi::image_formats::catalog();
        let kind = request["imageFormat"]
            .as_str()
            .ok_or_else(|| "画像の方式を選んでください。".to_string())?;
        let format_entry = catalog
            .as_array()
            .and_then(|arr| arr.iter().find(|f| f["id"].as_str() == Some(kind)))
            .ok_or_else(|| "画像の方式を選んでください。".to_string())?;
        let flexible = format_entry["flexible"].as_bool().unwrap_or(false);
        let parts = format_entry["parts"]
            .as_array()
            .ok_or_else(|| "画像の方式を選んでください。".to_string())?;

        let tokens = request["tokens"]
            .as_object()
            .ok_or_else(|| "必要なファイルを選択してください。".to_string())?;

        struct PlannedPart {
            title: String,
            name: String,
            src: PathBuf,
            dst: PathBuf,
            raw_size: u64,
            pad: u64,
            size: u64,
            is_component: bool,
            is_gguf: bool,
        }

        let slots_guard = self.image_slots.lock().unwrap_or_else(|e| e.into_inner());
        let mut meta = serde_json::Map::new();
        let mut total = 0u64;
        let mut copy_bytes = 0u64;
        let mut planned = Vec::with_capacity(parts.len());

        for part in parts {
            let role = part["role"].as_str().unwrap_or("");
            let title = part["title"].as_str().unwrap_or("ファイル");
            let suffix = part["suffix"].as_str().unwrap_or("");
            let optional = part["optional"].as_bool().unwrap_or(false);
            let token_val = tokens.get(role).and_then(|v| v.as_str());
            if optional && token_val.map_or(true, str::is_empty) {
                continue;
            }
            let item = slots_guard
                .get(role)
                .filter(|sel| token_val == Some(sel.token.as_str()))
                .ok_or_else(|| format!("{title}を選択してください。"))?;

            if !flexible {
                if !item.matches.is_empty() && !item.matches.contains(&format!("{kind}:{role}")) {
                    return Err(format!("{title}のファイルが一致しません。"));
                }
                if let Some(msg) = item.issues.get(kind).and_then(|v| v.as_str()) {
                    return Err(msg.to_string());
                }
                if item.matches.is_empty() && role != "base" {
                    return Err(format!("{title}の構成を確認できません。"));
                }
            } else if let Some(msg) = item.issues.get(kind).and_then(|v| v.as_str()) {
                return Err(msg.to_string());
            }
            let aligned_size = item
                .size
                .checked_add(item.pad)
                .ok_or_else(|| "ファイルサイズが大きすぎます。".to_string())?;
            meta.insert(
                role.to_string(),
                json!({"fileName": item.name, "size": aligned_size}),
            );
            total = total
                .checked_add(aligned_size)
                .ok_or_else(|| "ファイルサイズが大きすぎます。".to_string())?;
            if !item.is_component || item.pad > 0 {
                copy_bytes = copy_bytes
                    .checked_add(aligned_size)
                    .ok_or_else(|| "ファイルサイズが大きすぎます。".to_string())?;
            }
            planned.push(PlannedPart {
                title: title.to_string(),
                name: item.name.clone(),
                src: item.path.clone(),
                dst: self.data_dir.join(format!("{id}{suffix}")),
                raw_size: item.size,
                pad: item.pad,
                size: aligned_size,
                is_component: item.is_component,
                is_gguf: item.is_gguf,
            });
        }
        if kind == "flux2klein" {
            if let (Some(base), Some(enc)) = (slots_guard.get("base"), slots_guard.get("encoder")) {
                if !base.variant.is_empty()
                    && !enc.variant.is_empty()
                    && base.variant != enc.variant
                {
                    return Err(if base.variant == "9b" {
                        "FLUX.2 Klein 9B本体にはQwen3 8Bエンコーダが必要です。qwen_3_8b.safetensors 等を選んでください。"
                    } else {
                        "FLUX.2 Klein 4B本体にはQwen3 4Bエンコーダが必要です。qwen_3_4b.safetensors を選んでください。"
                    }
                    .to_string());
                }
            }
        }
        let base_prediction = slots_guard
            .get("base")
            .map(|s| s.prediction.clone())
            .unwrap_or_default();
        drop(slots_guard);

        let free = platform::free_disk_space(&self.data_dir);
        download::check_space(free, copy_bytes)?;

        let marker = self.data_dir.join(format!("{id}.adding"));
        fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&marker)
            .map_err(|_| "保存準備に失敗しました。".to_string())?;

        let mut keep = false;
        let attempt = (|| -> Result<Value, String> {
            let mut copied = 0u64;
            for p in &planned {
                if self.transfer_cancelled.load(Ordering::Relaxed) {
                    return Err("コピーを中止しました".to_string());
                }
                if p.is_component && p.pad == 0 {
                    if fs::hard_link(&p.src, &p.dst).is_ok() {
                        copied += p.size;
                        self.emit_progress(copied, total, false);
                        continue;
                    }
                    let _ = fs::remove_file(&p.dst);
                    let free_now = platform::free_disk_space(&self.data_dir);
                    download::check_space(free_now, p.size)?;
                }
                let copy_res = if p.is_gguf {
                    self.copy_with_progress(&p.src, &p.dst, copied, total, Some(p.raw_size))
                } else {
                    self.copy_safetensors_aligned(&p.src, &p.dst, copied, total, p.raw_size, p.pad)
                };
                match copy_res {
                    Ok(n) => copied += n,
                    Err(e)
                        if e.contains("中止")
                            || e.contains("変更")
                            || e.contains("GGUF")
                            || e.contains("ヘッダー") =>
                    {
                        return Err(e);
                    }
                    Err(e) if e.contains("途中で切れて") => {
                        return Err(format!(
                            "{}（{}）が途中で切れています。ファイルを再取得してください。",
                            p.title, p.name
                        ));
                    }
                    Err(_) => {
                        return Err(format!(
                            "{}（{}）のコピーに失敗しました。元ファイルと空き容量をご確認ください。",
                            p.title, p.name
                        ));
                    }
                }
            }
            if self.transfer_cancelled.load(Ordering::Relaxed) {
                return Err("コピーを中止しました".to_string());
            }
            let base_name = planned
                .first()
                .map(|p| p.name.clone())
                .unwrap_or_default();
            let mut reg = json!({
                "op": "register",
                "id": id,
                "type": "image",
                "imageFormat": kind,
                "files": Value::Object(meta),
                "fileName": base_name,
                "name": request["name"],
                "size": total,
                "newChat": request["newChat"].as_bool().unwrap_or(false),
            });
            if matches!(base_prediction.as_str(), "v" | "edm_v") {
                reg["prediction"] = json!(base_prediction);
            }
            let _g = self.disk_lock.lock().unwrap_or_else(|e| e.into_inner());
            let st = self.call_core(reg)?;
            keep = st.get("failure").is_none();
            if keep {
                self.image_slots.lock().unwrap_or_else(|e| e.into_inner()).clear();
            }
            Ok(st)
        })();

        let mut cleaned = true;
        if !keep {
            for p in &planned {
                if p.dst.exists() && fs::remove_file(&p.dst).is_err() {
                    cleaned = false;
                }
            }
        }
        if cleaned {
            let _ = fs::remove_file(&marker);
        }
        attempt
    }
}

fn copy_safetensors_stream<R: Read, W: Write>(
    input: &mut R,
    out: &mut W,
    raw_expected: u64,
    expected_pad: u64,
    is_cancelled: impl Fn() -> bool,
    mut on_progress: impl FnMut(u64),
) -> Result<u64, String> {
    if expected_pad >= 16 || raw_expected < 10 {
        return Err("ファイルが途中で切れています。再取得してください。".to_string());
    }
    let expected_total = raw_expected
        .checked_add(expected_pad)
        .ok_or_else(|| "ファイルサイズが大きすぎます。".to_string())?;
    if expected_total > MAX_BYTES {
        return Err("ファイルが大きすぎます。".to_string());
    }
    if is_cancelled() {
        return Err("コピーを中止しました".to_string());
    }
    let mut len_buf = [0u8; 8];
    input
        .read_exact(&mut len_buf)
        .map_err(|_| "ファイルが途中で切れています。再取得してください。".to_string())?;
    let hlen = u64::from_le_bytes(len_buf);
    if (hlen as u32) == 0x4655_4747 {
        return Err("ファイルが変更されています。選び直してください。".to_string());
    }
    if !(2..=inspect::SAFETENSORS_MAX_HEADER).contains(&hlen) || hlen >= raw_expected - 8 {
        return Err("Safetensorsのヘッダーが不正か、ファイルが不完全です。".to_string());
    }
    let pad = inspect::safetensors_pad(hlen);
    if pad != expected_pad {
        return Err("ファイルが変更されています。選び直してください。".to_string());
    }
    out.write_all(&(hlen + pad).to_le_bytes())
        .map_err(|_| "ファイルを保存できません。空き容量をご確認ください。".to_string())?;

    let mut copied = 8u64;
    let mut hdr_remaining = hlen;
    let mut padded = pad == 0;
    let mut buf = vec![0u8; download::BLOCK];
    let mut last_report = Instant::now();
    loop {
        if is_cancelled() {
            return Err("コピーを中止しました".to_string());
        }
        let ask = if hdr_remaining > 0 {
            buf.len().min(hdr_remaining as usize)
        } else {
            buf.len()
        };
        let n = input
            .read(&mut buf[..ask])
            .map_err(|_| "ファイルを読み込めませんでした。".to_string())?;
        if n == 0 {
            break;
        }
        let pending_pad = if padded { 0 } else { pad };
        if (n as u64) > expected_total - copied - pending_pad {
            return Err("ファイルのサイズが一致しません。".to_string());
        }
        out.write_all(&buf[..n])
            .map_err(|_| "ファイルを保存できません。空き容量をご確認ください。".to_string())?;
        copied += n as u64;
        if hdr_remaining > 0 {
            hdr_remaining -= n as u64;
            if hdr_remaining == 0 && !padded {
                let spaces = vec![b' '; pad as usize];
                out.write_all(&spaces)
                    .map_err(|_| "ファイルを保存できません。空き容量をご確認ください。".to_string())?;
                copied += pad;
                padded = true;
            }
        }
        if last_report.elapsed().as_millis() >= 120 {
            on_progress(copied);
            last_report = Instant::now();
        }
    }
    out.flush()
        .map_err(|_| "ファイルを保存できません。空き容量をご確認ください。".to_string())?;
    if !padded || copied != expected_total {
        return Err("ファイルが途中で切れています。再取得してください。".to_string());
    }
    Ok(copied)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    #[test]
    fn safetensors_stream_pads_misaligned_and_preserves_aligned() {
        assert_eq!(inspect::safetensors_pad(2), 6);
        assert_eq!(inspect::safetensors_pad(8), 0);
        assert_eq!(inspect::safetensors_pad(404_161), 7);
        assert_eq!(inspect::safetensors_pad(402_436), 4);
        assert_eq!(
            inspect::safetensors_pad(inspect::SAFETENSORS_MAX_HEADER),
            0
        );

        let header = br#"{"a":1}"#; // len 7 -> (8+7)%16=15 -> pad 1
        let payload = [10u8, 20, 30, 40];
        let mut src = Vec::new();
        src.extend_from_slice(&(header.len() as u64).to_le_bytes());
        src.extend_from_slice(header);
        src.extend_from_slice(&payload);

        let pad = inspect::safetensors_pad(header.len() as u64);
        assert_eq!(pad, 1);
        let mut dst = Vec::new();
        let written = copy_safetensors_stream(
            &mut Cursor::new(&src),
            &mut dst,
            src.len() as u64,
            pad,
            || false,
            |_| {},
        )
        .unwrap();
        assert_eq!(written, (src.len() as u64) + pad);
        let new_len = u64::from_le_bytes(dst[..8].try_into().unwrap());
        assert_eq!(new_len, header.len() as u64 + pad);
        assert_eq!((8 + new_len) % 16, 0);
        assert_eq!(dst[8 + header.len()], b' ');
        assert_eq!(&dst[8 + new_len as usize..], &payload);

        // Already-aligned file stays byte-for-byte identical.
        let aligned_header = br#"{"ab":1}"#; // len 8 -> (8+8)%16=0
        let mut asrc = Vec::new();
        asrc.extend_from_slice(&(aligned_header.len() as u64).to_le_bytes());
        asrc.extend_from_slice(aligned_header);
        asrc.extend_from_slice(&payload);
        let mut adst = Vec::new();
        let awritten = copy_safetensors_stream(
            &mut Cursor::new(&asrc),
            &mut adst,
            asrc.len() as u64,
            0,
            || false,
            |_| {},
        )
        .unwrap();
        assert_eq!(awritten, asrc.len() as u64);
        assert_eq!(adst, asrc);

        // Mismatched expected_pad rejects changed file.
        let err = copy_safetensors_stream(
            &mut Cursor::new(&src),
            &mut Vec::new(),
            src.len() as u64,
            0,
            || false,
            |_| {},
        )
        .unwrap_err();
        assert!(err.contains("変更"), "unexpected error: {err}");
    }

    #[test]
    fn startup_recover_ignores_non_uuid_and_non_ascii_markers() {
        let dir = std::env::temp_dir().join(format!(
            "nagi-state-recover-{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir_all(&dir).unwrap();
        // Non-ASCII and non-UUID .adding/.importing filenames must never panic or be deleted.
        let non_ascii = dir.join("あいうえおあいうえおあa.adding");
        let mid_char = dir.join("aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaあ.adding");
        let stray_adding = dir.join("あいうえおあいうえおあい.adding"); // 43 bytes total
        let stray_importing = dir.join("あいうえおあいうえおあいう.importing");
        fs::write(&non_ascii, b"x").unwrap();
        fs::write(&mid_char, b"x").unwrap();
        fs::write(&stray_adding, b"x").unwrap();
        fs::write(&stray_importing, b"x").unwrap();
        let state = Arc::new(AppState::new(dir.clone(), dir.clone(), "tok".to_string()));
        // Must not panic and must not delete non-UUID stray files.
        assert!(stray_adding.exists());
        assert!(non_ascii.exists());
        // Read-only ops must work while transfer_active is true, while mutating ops are rejected.
        state.transfer_active.store(true, Ordering::Relaxed);
        let menu = state.perform(r#"{"op":"menu"}"#);
        assert!(menu["models"].is_array());
        let blocked = state.perform(r#"{"op":"send","text":"hi"}"#);
        assert!(blocked["failure"].as_str().unwrap_or("").contains("保存が終わるまで"));
        let _ = fs::remove_dir_all(&dir);
    }
}
