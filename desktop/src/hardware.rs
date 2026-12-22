// Read-only host information for the local UI. Never return raw system reports,
// serial numbers or device IDs, and never put hardware details in chat history.
use crate::{inference, platform};
use serde_json::{json, Value};
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

#[cfg(target_os = "linux")]
fn meminfo(text: &str, field: &str) -> Option<u64> {
    let mut parts = text
        .lines()
        .find_map(|s| s.strip_prefix(field))?
        .split_whitespace();
    let kb = parts.next()?.parse::<u64>().ok()?;
    (parts.next() == Some("kB"))
        .then_some(kb)?
        .checked_mul(1024)
}

pub fn total_ram() -> u64 {
    #[cfg(target_os = "linux")]
    {
        let text = std::fs::read_to_string("/proc/meminfo").unwrap_or_default();
        meminfo(&text, "MemTotal:").unwrap_or(0)
    }
    #[cfg(target_os = "windows")]
    {
        platform::physical_memory().map_or(0, |v| v.0)
    }
    #[cfg(target_os = "macos")]
    {
        static TOTAL: std::sync::OnceLock<u64> = std::sync::OnceLock::new();
        *TOTAL.get_or_init(|| sysctl("hw.memsize").parse().unwrap_or(0))
    }
}

fn memory_sample() -> Option<(u64, u64)> {
    #[cfg(target_os = "linux")]
    let sample = {
        let text = std::fs::read_to_string("/proc/meminfo").unwrap_or_default();
        meminfo(&text, "MemTotal:").zip(meminfo(&text, "MemAvailable:"))
    };
    #[cfg(target_os = "windows")]
    let sample = platform::physical_memory();
    #[cfg(target_os = "macos")]
    let sample = mac_available(&output(Command::new("/usr/bin/vm_stat").env("LC_ALL", "C")))
        .map(|available| (total_ram(), available));

    sample.filter(|&(total, available)| total > 0 && available <= total)
}

pub fn memory() -> Value {
    match memory_sample() {
        Some((total, available)) => json!({ "total": total, "available": available }),
        None => json!({}),
    }
}

// The hardware panel shows the whole host. Inference may have a lower
// memory limit, e.g. in a container or a systemd user slice on Linux.
pub fn inference_available() -> Option<u64> {
    let (_, available) = memory_sample()?;
    #[cfg(target_os = "linux")]
    let available = linux_memory_limit(
        available,
        Path::new("/sys/fs/cgroup"),
        &std::fs::read_to_string("/proc/self/cgroup").unwrap_or_default(),
    );
    Some(available)
}

#[cfg(target_os = "linux")]
fn linux_memory_limit(mut available: u64, root: &Path, membership: &str) -> u64 {
    use std::fs::read_to_string;
    let Some(group) = membership.lines().find_map(|s| s.strip_prefix("0::/")) else {
        return available;
    };
    let group = Path::new(group);
    if group
        .components()
        .any(|c| !matches!(c, std::path::Component::Normal(_)))
    {
        return available;
    }
    for dir in group.ancestors() {
        let read = |name| read_to_string(root.join(dir).join(name)).unwrap_or_default();
        // In cgroup v2 "max" means this level imposes no hard limit.
        let Ok(limit) = read("memory.max").trim().parse::<u64>() else {
            continue;
        };
        let Ok(current) = read("memory.current").trim().parse::<u64>() else {
            continue;
        };
        // File-backed pages can be reclaimed, including previous model loads.
        let inactive = read("memory.stat")
            .lines()
            .find_map(|s| s.strip_prefix("inactive_file "))
            .and_then(|s| s.parse::<u64>().ok())
            .unwrap_or(0);
        available = available.min(limit.saturating_sub(current.saturating_sub(inactive)));
    }
    available
}

pub fn swap_reserve_bytes(avail_bytes: u64) -> u64 {
    const MIB: u64 = 1024 * 1024;
    (avail_bytes / 10).clamp(128 * MIB, 512 * MIB).min(avail_bytes)
}

pub fn safe_ram_limit_bytes() -> Option<u64> {
    let avail = inference_available()?;
    Some(avail.saturating_sub(swap_reserve_bytes(avail)))
}

#[derive(Clone, Debug, Default)]
pub struct WatchSample {
    pub avail_ram: Option<u64>,
    pub worker_rss: Option<u64>,
    pub worker_swap: Option<u64>,
    pub disk_swap_active: bool,
}

#[cfg(any(target_os = "linux", test))]
fn linux_has_disk_swap(swaps_text: &str, sys_block_root: &Path) -> bool {
    for line in swaps_text.lines().skip(1) {
        let Some(dev) = line.split_whitespace().next() else {
            continue;
        };
        let Some(name) = dev.strip_prefix("/dev/zram") else {
            return true;
        };
        if !name.is_empty() && name.bytes().all(|b| b.is_ascii_digit()) {
            let backing = sys_block_root
                .join(format!("zram{name}"))
                .join("backing_dev");
            if let Ok(val) = std::fs::read_to_string(backing) {
                let trimmed = val.trim();
                if !trimmed.is_empty() && trimmed != "none" {
                    return true;
                }
            }
        }
    }
    false
}

#[cfg(target_os = "macos")]
fn mac_worker_footprint(pid: u32) -> Option<u64> {
    use core::ffi::{c_int, c_void};
    extern "C" {
        fn proc_pid_rusage(pid: c_int, flavor: c_int, buffer: *mut c_void) -> c_int;
    }
    const RUSAGE_INFO_V2: c_int = 2;
    let mut buf = [0u64; 48];
    if unsafe { proc_pid_rusage(pid as c_int, RUSAGE_INFO_V2, buf.as_mut_ptr().cast()) } == 0 {
        // rusage_info_v2::ri_phys_footprint is at byte offset 72 (index 9).
        Some(buf[9])
    } else {
        None
    }
}

pub fn sample_watchdog(pid: u32) -> WatchSample {
    let mut sample = WatchSample::default();
    #[cfg(target_os = "linux")]
    {
        let text = std::fs::read_to_string("/proc/meminfo").unwrap_or_default();
        let mut avail = meminfo(&text, "MemAvailable:");
        let cgroup_membership = std::fs::read_to_string("/proc/self/cgroup").unwrap_or_default();
        if let Some(a) = avail {
            avail = Some(linux_memory_limit(
                a,
                Path::new("/sys/fs/cgroup"),
                &cgroup_membership,
            ));
        }
        sample.avail_ram = avail;
        let swap_total = meminfo(&text, "SwapTotal:");
        let status = std::fs::read_to_string(format!("/proc/{pid}/status")).unwrap_or_default();
        sample.worker_rss = meminfo(&status, "VmRSS:");
        sample.worker_swap = meminfo(&status, "VmSwap:");
        if let Ok(swaps) = std::fs::read_to_string("/proc/swaps") {
            sample.disk_swap_active = linux_has_disk_swap(&swaps, Path::new("/sys/block"));
        } else {
            sample.disk_swap_active = swap_total.unwrap_or(0) > 0;
        }
    }
    #[cfg(target_os = "windows")]
    {
        if let Some((total_phys, avail_phys, total_pf, _)) = platform::windows_memory_full() {
            sample.avail_ram = Some(avail_phys);
            sample.disk_swap_active = total_pf > total_phys;
        }
        if let Some((ws, priv_usage)) = platform::windows_process_memory(pid) {
            sample.worker_rss = Some(ws);
            sample.worker_swap = Some(priv_usage.saturating_sub(ws));
        }
    }
    #[cfg(target_os = "macos")]
    {
        sample.worker_rss = mac_worker_footprint(pid);
    }
    sample
}

// Scoped strictly to Nagi's inference worker: ignores unrelated OS/background
// swap and only aborts when this worker exceeds its physical RAM budget or
// starts swapping itself out to disk.
pub struct SwapWatchdog {
    baseline: WatchSample,
    ram_limit: Option<u64>,
}

impl SwapWatchdog {
    pub fn new(baseline: WatchSample, ram_limit: Option<u64>) -> Self {
        Self {
            baseline,
            ram_limit,
        }
    }

    pub fn should_abort(&mut self, now: &WatchSample) -> bool {
        const MIB: u64 = 1024 * 1024;
        if let (Some(limit), Some(rss)) = (self.ram_limit, now.worker_rss) {
            if rss > limit {
                return true;
            }
        }
        if now.disk_swap_active {
            if let (Some(base), Some(cur)) = (self.baseline.worker_swap, now.worker_swap) {
                let delta = cur.saturating_sub(base);
                #[cfg(target_os = "windows")]
                if delta >= 64 * MIB && now.avail_ram.is_some_and(|a| a <= 512 * MIB) {
                    return true;
                }
                #[cfg(not(target_os = "windows"))]
                if delta >= 32 * MIB {
                    return true;
                }
            }
        }
        false
    }
}

// Driver enumeration and OS queries run outside the app. Bound their lifetime,
// including when a graphics driver hangs during initialization.
fn output(command: &mut Command) -> String {
    use std::io::Read;
    platform::no_window(command);
    let Ok(mut child) = command
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .stdout(Stdio::piped())
        .spawn()
    else {
        return String::new();
    };
    let pipe = child.stdout.take().unwrap();
    let reader = std::thread::spawn(move || {
        let mut bytes = Vec::new();
        pipe.take(1024 * 1024).read_to_end(&mut bytes).ok()?;
        String::from_utf8(bytes).ok()
    });
    let start = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(status)) if status.success() => {
                return reader.join().ok().flatten().unwrap_or_default();
            }
            Ok(Some(_)) => return String::new(),
            Ok(None) if start.elapsed() < Duration::from_secs(10) => {
                std::thread::sleep(Duration::from_millis(20));
            }
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return String::new();
            }
        }
    }
}

fn label(raw: &str) -> Option<&str> {
    let s = raw.trim_matches(|c: char| c.is_whitespace() || c == '\0');
    match s.to_ascii_lowercase().as_str() {
        ""
        | "unknown"
        | "not specified"
        | "not available"
        | "not provided"
        | "no module installed"
        | "n/a"
        | "none"
        | "default string"
        | "to be filled by o.e.m."
        | "-" => None,
        _ if s.chars().all(|ch| ch == '0') => None,
        _ => Some(s),
    }
}

fn worker_gpus(text: &str) -> Vec<Value> {
    text.lines()
        .filter_map(|line| {
            let (kind, name) = line.split_once('\t')?;
            if !matches!(kind, "integrated" | "discrete" | "software") {
                return None;
            }
            let name = label(name)?;
            Some(json!({ "kind": kind, "name": name }))
        })
        .collect()
}

fn inference_gpus(dir: &Path) -> Vec<Value> {
    for engine in ["nagi-llama", "nagi-sd"] {
        let bin = if cfg!(target_os = "macos") {
            engine.into()
        } else {
            format!("{engine}-vk")
        };
        if let Ok(path) = inference::find_worker(dir, &bin) {
            let names = worker_gpus(&output(Command::new(path).arg("--devices")));
            if !names.is_empty() {
                return names;
            }
        }
    }
    Vec::new()
}

#[derive(Default)]
struct Models {
    cpu: String,
    gpu_names: Vec<String>,
    ram_parts: Vec<String>,
}

pub fn models(dir: &Path) -> Value {
    let devices = inference_gpus(dir);
    let mut info = combine(host_models(), devices.clone());
    // The OS inventory can also include adapters not exposed to inference.
    info["computeGpus"] = Value::Array(devices);
    info
}

fn combine(info: Models, mut devices: Vec<Value>) -> Value {
    let os_names: Vec<_> = info.gpu_names.iter().filter_map(|s| label(s)).collect();
    // OS and driver names for the same card may be entirely different. Use
    // one inventory, preferring the engine unless the OS sees more adapters.
    if os_names.len() > devices.len() {
        devices = os_names
            .into_iter()
            .map(|name| {
                devices
                    .iter()
                    .find(|d| {
                        d["name"]
                            .as_str()
                            .is_some_and(|s| s.eq_ignore_ascii_case(name))
                    })
                    .cloned()
                    .unwrap_or_else(|| json!({ "name": name }))
            })
            .collect();
    }
    let mut parts: Vec<_> = info.ram_parts.iter().filter_map(|v| label(v)).collect();
    parts.sort_unstable();
    parts.dedup();
    json!({ "cpu": label(&info.cpu), "gpus": devices, "ramModels": parts })
}

#[cfg(target_os = "linux")]
fn cpu_name(cpuinfo: &str) -> String {
    for key in ["model name", "Hardware", "Processor"] {
        for line in cpuinfo.lines() {
            if let Some((k, value)) = line.split_once(':') {
                if k.trim() == key && label(value).is_some() {
                    return value.trim().into();
                }
            }
        }
    }
    String::new()
}

#[cfg(target_os = "linux")]
fn linux_parts(properties: &str) -> Vec<String> {
    properties
        .lines()
        .filter_map(|line| {
            let (key, value) = line.split_once('=')?;
            let index = key
                .strip_prefix("MEMORY_DEVICE_")?
                .strip_suffix("_PART_NUMBER")?;
            index.parse::<u32>().ok()?;
            Some(label(value)?.to_owned())
        })
        .collect()
}

#[cfg(target_os = "linux")]
fn pci_gpus(text: &str) -> Vec<String> {
    text.lines()
        .filter_map(|line| {
            let mut fields = line.split('"').skip(1).step_by(2);
            match fields.next()? {
                "VGA compatible controller" | "3D controller" | "Display controller" => {
                    Some(format!("{} {}", fields.next()?, fields.next()?))
                }
                _ => None,
            }
        })
        .collect()
}

#[cfg(target_os = "linux")]
fn host_models() -> Models {
    let cpu = cpu_name(&std::fs::read_to_string("/proc/cpuinfo").unwrap_or_default());
    let properties = output(Command::new("udevadm").args([
        "info",
        "--query=property",
        "--path=/sys/devices/virtual/dmi/id",
    ]));
    let pci = output(Command::new("lspci").arg("-mm").env("LC_ALL", "C"));
    Models {
        cpu,
        gpu_names: pci_gpus(&pci),
        ram_parts: linux_parts(&properties),
    }
}

#[cfg(target_os = "windows")]
fn host_models() -> Models {
    // Fixed, local CIM queries only. UTF-8 avoids dependence on the console code page.
    let script = r#"
        [Console]::OutputEncoding = [System.Text.UTF8Encoding]::new($false)
        $ErrorActionPreference = 'SilentlyContinue'
        @{
            cpu = (Get-CimInstance Win32_Processor -Property Name | Select-Object -First 1).Name
            gpus = @(Get-CimInstance Win32_VideoController -Property Name | ForEach-Object { $_.Name })
            parts = @(Get-CimInstance Win32_PhysicalMemory -Property PartNumber | ForEach-Object { $_.PartNumber })
        } | ConvertTo-Json -Compress
    "#;
    let Some(root) = std::env::var_os("SystemRoot") else {
        return Models::default();
    };
    let shell = Path::new(&root).join(r"System32\WindowsPowerShell\v1.0\powershell.exe");
    let raw = output(Command::new(shell).args([
        "-NoLogo",
        "-NoProfile",
        "-NonInteractive",
        "-Command",
        script,
    ]));
    windows_models(&raw)
}

#[cfg(any(target_os = "windows", test))]
fn windows_models(raw: &str) -> Models {
    let data: Value = serde_json::from_str(raw.trim_start_matches('\u{feff}')).unwrap_or_default();
    let strings = |key: &str| {
        data[key]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|v| v.as_str().map(str::to_owned))
            .collect()
    };
    Models {
        cpu: data["cpu"].as_str().unwrap_or_default().to_owned(),
        gpu_names: strings("gpus"),
        ram_parts: strings("parts"),
    }
}

#[cfg(target_os = "macos")]
fn sysctl(key: &str) -> String {
    output(Command::new("/usr/sbin/sysctl").args(["-n", key]))
        .trim()
        .to_owned()
}

#[cfg(any(target_os = "macos", test))]
fn mac_available(stats: &str) -> Option<u64> {
    // vm_stat already includes speculative pages in the free count.
    let page_size = stats
        .lines()
        .next()?
        .split_once("page size of ")?
        .1
        .split_whitespace()
        .next()?
        .parse::<u64>()
        .ok()?;
    if page_size == 0 {
        return None;
    }
    let pages = |prefix: &str| {
        stats
            .lines()
            .find_map(|s| s.strip_prefix(prefix))?
            .trim()
            .trim_end_matches('.')
            .parse::<u64>()
            .ok()
    };
    pages("Pages free:")?
        .checked_add(pages("Pages inactive:")?)?
        .checked_mul(page_size)
}

#[cfg(target_os = "macos")]
fn host_models() -> Models {
    let report = output(Command::new("/usr/sbin/system_profiler").args([
        "SPDisplaysDataType",
        "SPMemoryDataType",
        "-json",
    ]));
    let mut info = mac_models(&report);
    info.cpu = sysctl("machdep.cpu.brand_string");
    info
}

#[cfg(any(target_os = "macos", test))]
fn mac_part_number(value: &str) -> Option<String> {
    // Some Intel Macs report the padded ASCII field as hex bytes.
    let Some(hex) = value.strip_prefix("0x") else {
        return Some(value.to_owned());
    };
    if hex.len() % 2 != 0 || !hex.is_ascii() {
        return None;
    }
    let bytes: Vec<_> = (0..hex.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&hex[i..i + 2], 16).ok())
        .collect::<Option<_>>()?;
    let text = String::from_utf8(bytes).ok()?;
    let name = label(&text)?;
    name.chars()
        .all(|c| !c.is_control())
        .then(|| name.to_owned())
}

#[cfg(any(target_os = "macos", test))]
fn mac_models(report: &str) -> Models {
    let data: Value = serde_json::from_str(report).unwrap_or_default();
    let mut result = Models::default();
    for card in data["SPDisplaysDataType"].as_array().into_iter().flatten() {
        if let Some(name) = card["sppci_model"]
            .as_str()
            .or_else(|| card["_name"].as_str())
        {
            result.gpu_names.push(name.into());
        }
    }
    for bank in data["SPMemoryDataType"].as_array().into_iter().flatten() {
        for dimm in bank["_items"].as_array().into_iter().flatten() {
            if let Some(part) = dimm["dimm_part_number"].as_str().and_then(mac_part_number) {
                result.ram_parts.push(part);
            }
        }
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn worker_lists_only_known_devices_without_loading_a_model() {
        let devices = worker_gpus(
            "driver log\ncpu\tRyzen\nintegrated\tIris Xe\n\
            discrete\tGeForce RTX 4060\nsoftware\tllvmpipe (LLVM)\nintegrated\tunknown\n",
        );
        assert_eq!(
            devices,
            vec![
                json!({"kind":"integrated", "name":"Iris Xe"}),
                json!({"kind":"discrete", "name":"GeForce RTX 4060"}),
                json!({"kind":"software", "name":"llvmpipe (LLVM)"}),
            ]
        );
        let host = Models {
            gpu_names: vec!["Intel Graphics".into(), "NVIDIA".into()],
            ..Models::default()
        };
        assert_eq!(combine(host, devices.clone())["gpus"], json!(devices));
    }

    #[test]
    fn windows_includes_adapters_without_driver_support_and_unique_part_numbers() {
        let report = r#"{"cpu":" CPU model ", "gpus":["Intel GPU","Radeon"], "serial":"secret",
            "parts":["A1 ","A1",null,"000","Unknown","N/A","Default string","B2"]}"#;
        let info = windows_models(&format!("\u{feff}{report}"));
        assert_eq!(
            combine(info, worker_gpus("integrated\tIntel GPU\n")),
            json!({"cpu":"CPU model","gpus":[{"kind":"integrated","name":"Intel GPU"},
                    {"name":"Radeon"}], "ramModels":["A1","B2"]})
        );
        assert_eq!(
            combine(windows_models(""), vec![]),
            json!({"cpu":null,"gpus":[],"ramModels":[]})
        );
    }

    #[test]
    fn mac_uses_only_models_and_decodes_hex_part_numbers() {
        let report = r#"{"SPDisplaysDataType":[{"_name":"Display","sppci_model":"Apple M1"}],
          "SPMemoryDataType":[{"_items":[{"dimm_part_number":"0x4D543136202000",
          "dimm_serial_number":"secret"},{"dimm_part_number":"ABC-12"},
          {"dimm_part_number":"0xFFFF"},{"dimm_part_number":"0x0000"}]}]}"#;
        assert_eq!(
            combine(mac_models(report), vec![]),
            json!({"cpu":null, "gpus":[{"name":"Apple M1"}], "ramModels":["ABC-12","MT16"]})
        );
        assert!(
            mac_models(r#"{"SPMemoryDataType":[{"dimm_type":"LPDDR5"}]}"#)
                .ram_parts
                .is_empty()
        );
    }

    #[test]
    fn mac_available_uses_host_page_size_and_excludes_missing_samples() {
        for size in [4096, 16384] {
            let stats = format!(
                "Mach Virtual Memory Statistics: (page size of {size} bytes)\n\
                Pages free: 20.\nPages inactive: 14.\nPages speculative: 10.\n"
            );
            assert_eq!(mac_available(&stats), Some(34 * size));
        }
        assert_eq!(
            mac_available("(page size of 4096 bytes)\nPages free: 4."),
            None
        );
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn linux_memory_reads_kib_and_never_guesses_missing_available() {
        let text = "MemTotal: 8192 kB\nMemFree: 400 kB\nMemAvailable: 2048 kB\n";
        assert_eq!(meminfo(text, "MemTotal:"), Some(8192 * 1024));
        assert_eq!(meminfo(text, "MemAvailable:"), Some(2048 * 1024));
        assert_eq!(meminfo("MemFree: 1 kB", "MemAvailable:"), None);
        assert_eq!(meminfo("MemTotal: 500 B", "MemTotal:"), None);
        assert_eq!(
            meminfo("MemTotal: 18446744073709551615 kB", "MemTotal:"),
            None
        );
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn linux_inference_respects_parent_limits_and_reclaimable_cache() {
        use std::fs;
        let root = std::env::temp_dir().join(format!("nagi-limits-{}", std::process::id()));
        let child = root.join("jobs/worker");
        fs::create_dir_all(&child).unwrap();
        let available = || linux_memory_limit(1000, &root, "0::/jobs/worker\n");
        fs::write(root.join("memory.max"), "max\n").unwrap();
        fs::write(root.join("jobs/memory.max"), "900\n").unwrap();
        fs::write(root.join("jobs/memory.current"), "500\n").unwrap();
        fs::write(
            root.join("jobs/memory.stat"),
            "anon 200\ninactive_file 100\n",
        )
        .unwrap();
        assert_eq!(available(), 500);
        fs::write(child.join("memory.max"), "250").unwrap();
        fs::write(child.join("memory.current"), "300").unwrap();
        assert_eq!(available(), 0);
        assert_eq!(linux_memory_limit(1000, &root, "1:memory:/jobs"), 1000);
        assert_eq!(linux_memory_limit(300, &root, "0::/jobs"), 300);
        fs::remove_dir_all(root).unwrap();
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn linux_filters_cpu_dmi_and_pci_reports() {
        assert_eq!(
            cpu_name("processor: 0\nmodel name\t: AMD Ryzen\n"),
            "AMD Ryzen"
        );
        assert_eq!(cpu_name("processor: 0\nHardware : RK3588\n"), "RK3588");
        let properties =
            "MEMORY_DEVICE_0_SERIAL_NUMBER=secret\nMEMORY_DEVICE_0_PART_NUMBER=MT62  \n\
            MEMORY_DEVICE_1_PART_NUMBER=Not Specified\nMEMORY_DEVICE_X_PART_NUMBER=other\n";
        assert_eq!(linux_parts(properties), ["MT62"]);
        let pci = r#"00:00.0 "Host bridge" "Intel" "Bridge"
            00:02.0 "VGA compatible controller" "Intel" "Iris Xe" -r0c
            01:00.0 "3D controller" "NVIDIA" "RTX 4060" -ra1
            01:00.1 "Audio device" "NVIDIA" "Audio""#;
        assert_eq!(pci_gpus(pci), ["Intel Iris Xe", "NVIDIA RTX 4060"]);
    }

    #[test]
    fn swap_reserve_and_watchdog_detect_swap_without_false_positives() {
        const MIB: u64 = 1024 * 1024;
        assert_eq!(swap_reserve_bytes(100 * MIB), 100 * MIB);
        assert_eq!(swap_reserve_bytes(2560 * MIB), 256 * MIB);
        assert_eq!(swap_reserve_bytes(8192 * MIB), 512 * MIB);

        let root = std::env::temp_dir().join(format!("nagi-swaps-{}", std::process::id()));
        std::fs::create_dir_all(root.join("zram0")).unwrap();
        std::fs::create_dir_all(root.join("zram1")).unwrap();
        std::fs::write(root.join("zram0/backing_dev"), "none\n").unwrap();
        std::fs::write(root.join("zram1/backing_dev"), "/dev/nvme0n1p2\n").unwrap();
        assert!(!linux_has_disk_swap(
            "Filename\tType\tSize\tUsed\tPriority\n/dev/zram0 partition 4096 0 100\n",
            &root,
        ));
        assert!(linux_has_disk_swap(
            "Filename\tType\tSize\tUsed\tPriority\n/dev/zram1 partition 4096 0 100\n",
            &root,
        ));
        assert!(linux_has_disk_swap(
            "Filename\tType\tSize\tUsed\tPriority\n/swapfile file 8388608 0 -2\n",
            &root,
        ));
        std::fs::remove_dir_all(&root).unwrap();

        let base = WatchSample {
            avail_ram: Some(4096 * MIB),
            worker_rss: Some(100 * MIB),
            worker_swap: Some(0),
            disk_swap_active: true,
        };

        // System-wide RAM dips alone never abort while the worker stays in budget and unswapped.
        let mut wd = SwapWatchdog::new(base.clone(), Some(3500 * MIB));
        let ok = WatchSample {
            avail_ram: Some(100 * MIB),
            worker_rss: Some(1500 * MIB),
            ..base.clone()
        };
        assert!(!wd.should_abort(&ok));
        assert!(!wd.should_abort(&ok));
        let over_rss = WatchSample {
            worker_rss: Some(3600 * MIB),
            ..ok
        };
        assert!(wd.should_abort(&over_rss));

        // This worker's own swap growth aborts on disk swap, but not on RAM-only zram.
        let mut wd_swap = SwapWatchdog::new(base.clone(), None);
        let zram_only = WatchSample {
            disk_swap_active: false,
            worker_swap: Some(128 * MIB),
            ..base.clone()
        };
        assert!(!wd_swap.should_abort(&zram_only));
        let swapped = WatchSample {
            avail_ram: Some(400 * MIB),
            worker_swap: Some(64 * MIB),
            ..base.clone()
        };
        assert!(wd_swap.should_abort(&swapped));
    }
}
