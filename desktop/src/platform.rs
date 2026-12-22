use std::path::{Path, PathBuf};
#[cfg(unix)]
use std::process::Child;
use std::process::{Command, Stdio};
use std::sync::Mutex;

pub fn no_window(cmd: &mut Command) {
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = cmd;
    }
}

pub fn write_private_file(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    use std::io::Write;
    let tmp = path.with_extension("tmp");
    let mut opts = std::fs::OpenOptions::new();
    opts.write(true).create(true).truncate(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.mode(0o600);
    }
    let mut file = opts.open(&tmp)?;
    file.write_all(bytes)?;
    let _ = file.sync_all();
    drop(file);
    #[cfg(target_os = "windows")]
    if path.exists() {
        let _ = std::fs::remove_file(path);
    }
    std::fs::rename(&tmp, path)
}

struct InhibitorInner {
    count: usize,
    #[cfg(any(target_os = "macos", all(unix, not(target_os = "macos"))))]
    child: Option<Child>,
    #[cfg(target_os = "windows")]
    tx: Option<std::sync::mpsc::Sender<bool>>,
}

impl InhibitorInner {
    fn new() -> Self {
        Self {
            count: 0,
            #[cfg(any(target_os = "macos", all(unix, not(target_os = "macos"))))]
            child: None,
            #[cfg(target_os = "windows")]
            tx: None,
        }
    }

    fn enable(&mut self) {
        #[cfg(target_os = "windows")]
        {
            if self.tx.is_none() {
                let (tx, rx) = std::sync::mpsc::channel::<bool>();
                std::thread::spawn(move || {
                    #[link(name = "kernel32")]
                    extern "system" {
                        fn SetThreadExecutionState(es_flags: u32) -> u32;
                    }
                    const ES_CONTINUOUS: u32 = 0x8000_0000;
                    const ES_SYSTEM_REQUIRED: u32 = 0x0000_0001;
                    while let Ok(active) = rx.recv() {
                        unsafe {
                            if active {
                                SetThreadExecutionState(ES_CONTINUOUS | ES_SYSTEM_REQUIRED);
                            } else {
                                SetThreadExecutionState(ES_CONTINUOUS);
                            }
                        }
                    }
                    unsafe {
                        SetThreadExecutionState(ES_CONTINUOUS);
                    }
                });
                self.tx = Some(tx);
            }
            if let Some(tx) = &self.tx {
                let _ = tx.send(true);
            }
        }
        #[cfg(target_os = "macos")]
        {
            if self.child.is_none() {
                let pid = std::process::id().to_string();
                let mut cmd = Command::new("caffeinate");
                cmd.args(["-i", "-w", &pid])
                    .stdin(Stdio::null())
                    .stdout(Stdio::null())
                    .stderr(Stdio::null());
                self.child = cmd.spawn().ok();
            }
        }
        #[cfg(all(unix, not(target_os = "macos")))]
        {
            if self.child.is_none() {
                let mut cmd = Command::new("systemd-inhibit");
                cmd.args([
                    "--what=sleep",
                    "--who=Nagi",
                    "--why=Running local inference or download",
                    "--mode=block",
                    "cat",
                ])
                .stdin(Stdio::piped())
                .stdout(Stdio::null())
                .stderr(Stdio::null());
                self.child = cmd.spawn().ok();
            }
        }
    }

    fn disable(&mut self) {
        #[cfg(target_os = "windows")]
        {
            if let Some(tx) = &self.tx {
                let _ = tx.send(false);
            }
        }
        #[cfg(any(target_os = "macos", all(unix, not(target_os = "macos"))))]
        {
            if let Some(mut c) = self.child.take() {
                // Closing stdin lets `cat` exit under systemd-inhibit cleanly.
                drop(c.stdin.take());
                let _ = c.kill();
                let _ = c.wait();
            }
        }
    }
}

impl Drop for InhibitorInner {
    fn drop(&mut self) {
        self.disable();
    }
}

// Reference-counted OS sleep prevention while inference or transfers are active.
// Allows displays to turn off while keeping CPU and network active.
pub struct SleepInhibitor {
    inner: Mutex<InhibitorInner>,
}

pub struct SleepGuard<'a> {
    inhibitor: &'a SleepInhibitor,
}

impl SleepInhibitor {
    pub fn new() -> Self {
        Self {
            inner: Mutex::new(InhibitorInner::new()),
        }
    }

    pub fn hold(&self) -> SleepGuard<'_> {
        let mut g = self.inner.lock().unwrap();
        g.count += 1;
        if g.count == 1 {
            g.enable();
        }
        SleepGuard { inhibitor: self }
    }

    pub fn clear(&self) {
        let mut g = self.inner.lock().unwrap();
        g.count = 0;
        g.disable();
    }
}

impl Drop for SleepGuard<'_> {
    fn drop(&mut self) {
        let mut g = self.inhibitor.inner.lock().unwrap();
        if g.count > 0 {
            g.count -= 1;
            if g.count == 0 {
                g.disable();
            }
        }
    }
}

pub fn default_data_dir(exe_dir: &Path) -> PathBuf {
    let portable = exe_dir.join("data");
    if portable.is_dir() {
        return portable;
    }
    #[cfg(target_os = "windows")]
    {
        if let Some(dir) = std::env::var_os("LOCALAPPDATA") {
            return PathBuf::from(dir).join("Nagi");
        }
        if let Some(dir) = std::env::var_os("APPDATA") {
            return PathBuf::from(dir).join("Nagi");
        }
        return portable;
    }
    #[cfg(target_os = "macos")]
    {
        if let Some(home) = std::env::var_os("HOME") {
            return PathBuf::from(home)
                .join("Library")
                .join("Application Support")
                .join("Nagi");
        }
        return portable;
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        if let Some(xdg) = std::env::var_os("XDG_DATA_HOME").filter(|s| !s.is_empty()) {
            return PathBuf::from(xdg).join("nagi");
        }
        if let Some(home) = std::env::var_os("HOME") {
            return PathBuf::from(home).join(".local").join("share").join("nagi");
        }
        portable
    }
}

pub fn random_bytes(buf: &mut [u8]) -> Result<(), String> {
    #[cfg(unix)]
    {
        use std::fs::File;
        use std::io::Read;
        let mut f = File::open("/dev/urandom").map_err(|_| "乱数を生成できませんでした。".to_string())?;
        f.read_exact(buf)
            .map_err(|_| "乱数を生成できませんでした。".to_string())?;
        Ok(())
    }
    #[cfg(target_os = "windows")]
    {
        #[link(name = "bcrypt")]
        extern "system" {
            fn BCryptGenRandom(
                h_algorithm: *mut core::ffi::c_void,
                pb_buffer: *mut u8,
                cb_buffer: u32,
                dw_flags: u32,
            ) -> i32;
        }
        const BCRYPT_USE_SYSTEM_PREFERRED_RNG: u32 = 0x0000_0002;
        let status = unsafe {
            BCryptGenRandom(
                std::ptr::null_mut(),
                buf.as_mut_ptr(),
                u32::try_from(buf.len()).map_err(|_| "乱数長が不正です。".to_string())?,
                BCRYPT_USE_SYSTEM_PREFERRED_RNG,
            )
        };
        if status == 0 {
            Ok(())
        } else {
            Err("乱数を生成できませんでした。".to_string())
        }
    }
}

pub fn random_hex(n_bytes: usize) -> String {
    let mut bytes = vec![0u8; n_bytes];
    if random_bytes(&mut bytes).is_err() {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        for (i, b) in bytes.iter_mut().enumerate() {
            *b = ((nanos >> ((i % 16) * 4)) as u8) ^ (i as u8).wrapping_mul(31);
        }
    }
    let mut out = String::with_capacity(n_bytes * 2);
    for b in bytes {
        out.push_str(&format!("{b:02x}"));
    }
    out
}

pub fn uuid_v4() -> String {
    let mut b = [0u8; 16];
    if random_bytes(&mut b).is_err() {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        for (i, slot) in b.iter_mut().enumerate() {
            *slot = (nanos >> ((i % 16) * 4)) as u8;
        }
    }
    b[6] = (b[6] & 0x0f) | 0x40;
    b[8] = (b[8] & 0x3f) | 0x80;
    format!(
        "{:02x}{:02x}{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}{:02x}{:02x}{:02x}{:02x}",
        b[0], b[1], b[2], b[3], b[4], b[5], b[6], b[7], b[8], b[9], b[10], b[11], b[12], b[13], b[14], b[15]
    )
}

pub fn free_disk_space(dir: &Path) -> u64 {
    #[cfg(unix)]
    {
        use std::ffi::CString;
        use std::os::unix::ffi::OsStrExt;

        #[repr(C)]
        struct StatVfs {
            f_bsize: std::os::raw::c_ulong,
            f_frsize: std::os::raw::c_ulong,
            f_blocks: u64,
            f_bfree: u64,
            f_bavail: u64,
            _rest: [u64; 16],
        }
        extern "C" {
            fn statvfs(path: *const std::os::raw::c_char, buf: *mut StatVfs) -> std::os::raw::c_int;
        }
        if let Ok(cpath) = CString::new(dir.as_os_str().as_bytes()) {
            let mut st: StatVfs = unsafe { std::mem::zeroed() };
            if unsafe { statvfs(cpath.as_ptr(), &mut st) } == 0 {
                let unit = if st.f_frsize > 0 { st.f_frsize } else { st.f_bsize } as u64;
                return st.f_bavail.saturating_mul(unit);
            }
        }
        0
    }
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::ffi::OsStrExt;
        #[link(name = "kernel32")]
        extern "system" {
            fn GetDiskFreeSpaceExW(
                lp_directory_name: *const u16,
                lp_free_bytes_available_to_caller: *mut u64,
                lp_total_number_of_bytes: *mut u64,
                lp_total_number_of_free_bytes: *mut u64,
            ) -> i32;
        }
        let mut wide: Vec<u16> = dir.as_os_str().encode_wide().collect();
        wide.push(0);
        let mut avail = 0u64;
        let mut total = 0u64;
        let mut free = 0u64;
        let ok = unsafe { GetDiskFreeSpaceExW(wide.as_ptr(), &mut avail, &mut total, &mut free) };
        if ok != 0 {
            avail
        } else {
            0
        }
    }
}

#[cfg(target_os = "windows")]
pub fn windows_memory_full() -> Option<(u64, u64, u64, u64)> {
    #[repr(C)]
    struct MemoryStatusEx {
        dw_length: u32,
        dw_memory_load: u32,
        ull_total_phys: u64,
        ull_avail_phys: u64,
        ull_total_page_file: u64,
        ull_avail_page_file: u64,
        ull_total_virtual: u64,
        ull_avail_virtual: u64,
        ull_avail_extended_virtual: u64,
    }
    #[link(name = "kernel32")]
    extern "system" {
        fn GlobalMemoryStatusEx(lp_buffer: *mut MemoryStatusEx) -> i32;
    }
    let mut status: MemoryStatusEx = unsafe { std::mem::zeroed() };
    status.dw_length = std::mem::size_of::<MemoryStatusEx>() as u32;
    if unsafe { GlobalMemoryStatusEx(&mut status) } != 0 {
        Some((
            status.ull_total_phys,
            status.ull_avail_phys,
            status.ull_total_page_file,
            status.ull_avail_page_file,
        ))
    } else {
        None
    }
}

#[cfg(target_os = "windows")]
pub fn physical_memory() -> Option<(u64, u64)> {
    windows_memory_full().map(|(total, avail, _, _)| (total, avail))
}

#[cfg(target_os = "windows")]
pub fn windows_process_memory(pid: u32) -> Option<(u64, u64)> {
    use core::ffi::c_void;
    #[repr(C)]
    struct ProcessMemoryCountersEx {
        cb: u32,
        page_fault_count: u32,
        peak_working_set_size: usize,
        working_set_size: usize,
        quota_peak_paged_pool_usage: usize,
        quota_paged_pool_usage: usize,
        quota_peak_non_paged_pool_usage: usize,
        quota_non_paged_pool_usage: usize,
        pagefile_usage: usize,
        peak_pagefile_usage: usize,
        private_usage: usize,
    }
    #[link(name = "kernel32")]
    extern "system" {
        fn OpenProcess(access: u32, inherit: i32, pid: u32) -> *mut c_void;
        fn CloseHandle(handle: *mut c_void) -> i32;
        fn K32GetProcessMemoryInfo(
            process: *mut c_void,
            counters: *mut ProcessMemoryCountersEx,
            cb: u32,
        ) -> i32;
    }
    const PROCESS_QUERY_LIMITED_INFORMATION: u32 = 0x1000;
    let handle = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid) };
    if handle.is_null() {
        return None;
    }
    let mut pmc: ProcessMemoryCountersEx = unsafe { std::mem::zeroed() };
    pmc.cb = std::mem::size_of::<ProcessMemoryCountersEx>() as u32;
    let ok = unsafe { K32GetProcessMemoryInfo(handle, &mut pmc, pmc.cb) };
    unsafe { CloseHandle(handle) };
    if ok != 0 {
        Some((pmc.working_set_size as u64, pmc.private_usage as u64))
    } else {
        None
    }
}

// Cap the worker's private commit charge to available physical RAM on Windows
// so the kernel rejects excess allocations before writing to pagefile.sys.
pub struct WorkerMemoryCap {
    #[cfg(target_os = "windows")]
    job: *mut core::ffi::c_void,
}

#[cfg(target_os = "windows")]
unsafe impl Send for WorkerMemoryCap {}

impl WorkerMemoryCap {
    pub fn attach(child: &std::process::Child, limit_bytes: Option<u64>) -> Self {
        #[cfg(target_os = "windows")]
        {
            use core::ffi::c_void;
            use std::os::windows::io::AsRawHandle;

            #[repr(C)]
            struct JobObjectBasicLimitInformation {
                per_process_user_time_limit: i64,
                per_job_user_time_limit: i64,
                limit_flags: u32,
                minimum_working_set_size: usize,
                maximum_working_set_size: usize,
                active_process_limit: u32,
                affinity: usize,
                priority_class: u32,
                scheduling_class: u32,
            }
            #[repr(C)]
            struct JobObjectExtendedLimitInformation {
                basic_limit_information: JobObjectBasicLimitInformation,
                io_info: [u64; 6],
                process_memory_limit: usize,
                job_memory_limit: usize,
                peak_process_memory_used: usize,
                peak_job_memory_used: usize,
            }
            #[cfg(target_pointer_width = "64")]
            const _: () = assert!(std::mem::size_of::<JobObjectExtendedLimitInformation>() == 144);

            #[link(name = "kernel32")]
            extern "system" {
                fn CreateJobObjectW(attrs: *const c_void, name: *const u16) -> *mut c_void;
                fn SetInformationJobObject(
                    job: *mut c_void,
                    class: u32,
                    info: *const c_void,
                    len: u32,
                ) -> i32;
                fn AssignProcessToJobObject(job: *mut c_void, process: *mut c_void) -> i32;
                fn CloseHandle(handle: *mut c_void) -> i32;
            }
            const JOB_OBJECT_EXTENDED_LIMIT_INFORMATION_CLASS: u32 = 9;
            const JOB_OBJECT_LIMIT_PROCESS_MEMORY: u32 = 0x0000_0100;
            const JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE: u32 = 0x0000_2000;

            let Some(limit) = limit_bytes.filter(|&b| b >= 64 * 1024 * 1024) else {
                return Self {
                    job: std::ptr::null_mut(),
                };
            };
            let Ok(limit_usize) = usize::try_from(limit) else {
                return Self {
                    job: std::ptr::null_mut(),
                };
            };
            let job = unsafe { CreateJobObjectW(std::ptr::null(), std::ptr::null()) };
            if job.is_null() {
                return Self {
                    job: std::ptr::null_mut(),
                };
            }
            let mut info: JobObjectExtendedLimitInformation = unsafe { std::mem::zeroed() };
            info.basic_limit_information.limit_flags =
                JOB_OBJECT_LIMIT_PROCESS_MEMORY | JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
            info.process_memory_limit = limit_usize;
            let set_ok = unsafe {
                SetInformationJobObject(
                    job,
                    JOB_OBJECT_EXTENDED_LIMIT_INFORMATION_CLASS,
                    (&info as *const JobObjectExtendedLimitInformation).cast(),
                    std::mem::size_of::<JobObjectExtendedLimitInformation>() as u32,
                )
            };
            if set_ok == 0
                || unsafe { AssignProcessToJobObject(job, child.as_raw_handle().cast()) } == 0
            {
                unsafe { CloseHandle(job) };
                return Self {
                    job: std::ptr::null_mut(),
                };
            }
            Self { job }
        }
        #[cfg(not(target_os = "windows"))]
        {
            let _ = (child, limit_bytes);
            Self {}
        }
    }
}

impl Drop for WorkerMemoryCap {
    fn drop(&mut self) {
        #[cfg(target_os = "windows")]
        if !self.job.is_null() {
            #[link(name = "kernel32")]
            extern "system" {
                fn CloseHandle(handle: *mut core::ffi::c_void) -> i32;
            }
            unsafe { CloseHandle(self.job) };
            self.job = std::ptr::null_mut();
        }
    }
}

#[cfg(target_os = "windows")]
mod win_dialog {
    use core::ffi::c_void;
    use std::path::PathBuf;

    #[repr(C)]
    struct OpenFileNameW {
        l_struct_size: u32,
        hwnd_owner: *mut c_void,
        h_instance: *mut c_void,
        lpstr_filter: *const u16,
        lpstr_custom_filter: *mut u16,
        n_max_cust_filter: u32,
        n_filter_index: u32,
        lpstr_file: *mut u16,
        n_max_file: u32,
        lpstr_file_title: *mut u16,
        n_max_file_title: u32,
        lpstr_initial_dir: *const u16,
        lpstr_title: *const u16,
        flags: u32,
        n_file_offset: u16,
        n_file_extension: u16,
        lpstr_def_ext: *const u16,
        l_cust_data: isize,
        lpfn_hook: *const c_void,
        lp_template_name: *const u16,
        pv_reserved: *mut c_void,
        dw_reserved: u32,
        flags_ex: u32,
    }

    const _: () = assert!(std::mem::size_of::<OpenFileNameW>() == 152);

    #[link(name = "comdlg32")]
    extern "system" {
        fn GetOpenFileNameW(lpofn: *mut OpenFileNameW) -> i32;
        fn GetSaveFileNameW(lpofn: *mut OpenFileNameW) -> i32;
    }

    fn utf16_nul(s: &str) -> Vec<u16> {
        let mut v: Vec<u16> = s.encode_utf16().collect();
        v.push(0);
        v
    }

    pub fn open_file(title: &str, filter_ext: Option<&str>) -> Result<Option<PathBuf>, String> {
        let filter_str = match filter_ext {
            Some("safetensors") => "Safetensors (*.safetensors)\0*.safetensors\0すべてのファイル (*.*)\0*.*\0\0",
            Some("gguf") => "GGUF (*.gguf)\0*.gguf\0すべてのファイル (*.*)\0*.*\0\0",
            _ => "モデル・LoRA (*.gguf;*.safetensors)\0*.gguf;*.safetensors\0すべてのファイル (*.*)\0*.*\0\0",
        };
        let filter: Vec<u16> = filter_str.encode_utf16().collect();
        let title_w = utf16_nul(title);
        let mut file_buf = vec![0u16; 32768];
        let mut ofn: OpenFileNameW = unsafe { std::mem::zeroed() };
        ofn.l_struct_size = std::mem::size_of::<OpenFileNameW>() as u32;
        ofn.lpstr_filter = filter.as_ptr();
        ofn.n_filter_index = 1;
        ofn.lpstr_file = file_buf.as_mut_ptr();
        ofn.n_max_file = file_buf.len() as u32;
        ofn.lpstr_title = title_w.as_ptr();
        ofn.flags = 0x0000_1808; // OFN_NOCHANGEDIR | OFN_PATHMUSTEXIST | OFN_FILEMUSTEXIST
        if unsafe { GetOpenFileNameW(&mut ofn) } != 0 {
            let end = file_buf.iter().position(|&c| c == 0).unwrap_or(file_buf.len());
            let path = String::from_utf16(&file_buf[..end])
                .map_err(|_| "ファイルパスを読み取れませんでした。".to_string())?;
            Ok(Some(PathBuf::from(path)))
        } else {
            Ok(None)
        }
    }

    pub fn save_png(default_name: &str) -> Result<Option<PathBuf>, String> {
        let filter: Vec<u16> = "PNG 画像 (*.png)\0*.png\0すべてのファイル (*.*)\0*.*\0\0"
            .encode_utf16()
            .collect();
        let title_w = utf16_nul("画像を保存");
        let def_ext = utf16_nul("png");
        let mut file_buf = vec![0u16; 32768];
        let initial: Vec<u16> = default_name.encode_utf16().collect();
        let copy_len = initial.len().min(file_buf.len() - 1);
        file_buf[..copy_len].copy_from_slice(&initial[..copy_len]);
        let mut ofn: OpenFileNameW = unsafe { std::mem::zeroed() };
        ofn.l_struct_size = std::mem::size_of::<OpenFileNameW>() as u32;
        ofn.lpstr_filter = filter.as_ptr();
        ofn.n_filter_index = 1;
        ofn.lpstr_file = file_buf.as_mut_ptr();
        ofn.n_max_file = file_buf.len() as u32;
        ofn.lpstr_title = title_w.as_ptr();
        ofn.lpstr_def_ext = def_ext.as_ptr();
        ofn.flags = 0x0000_000A; // OFN_OVERWRITEPROMPT | OFN_NOCHANGEDIR
        if unsafe { GetSaveFileNameW(&mut ofn) } != 0 {
            let end = file_buf.iter().position(|&c| c == 0).unwrap_or(file_buf.len());
            let path = String::from_utf16(&file_buf[..end])
                .map_err(|_| "保存先パスを読み取れませんでした。".to_string())?;
            Ok(Some(PathBuf::from(path)))
        } else {
            Ok(None)
        }
    }
}

pub fn pick_open_file(title: &str, filter_ext: Option<&str>) -> Result<Option<PathBuf>, String> {
    #[cfg(target_os = "windows")]
    {
        win_dialog::open_file(title, filter_ext)
    }
    #[cfg(target_os = "macos")]
    {
        let _ = filter_ext;
        let script = format!(
            "POSIX path of (choose file with prompt \"{}\")",
            title.replace('\\', "\\\\").replace('"', "\\\"")
        );
        let out = Command::new("osascript")
            .args(["-e", &script])
            .output()
            .map_err(|_| "ファイル選択ダイアログを開けませんでした。".to_string())?;
        if out.status.success() {
            let p = String::from_utf8_lossy(&out.stdout).trim().to_string();
            Ok(if p.is_empty() { None } else { Some(PathBuf::from(p)) })
        } else {
            Ok(None)
        }
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        let mut attempts: Vec<(&str, Vec<String>)> = Vec::new();
        let mut zenity = vec![
            "--file-selection".to_string(),
            format!("--title={title}"),
        ];
        if let Some(ext) = filter_ext {
            zenity.push(format!("--file-filter=*.{ext}"));
            zenity.push("--file-filter=すべてのファイル | *".to_string());
        }
        attempts.push(("zenity", zenity));

        let kdialog_filter = match filter_ext {
            Some(ext) => format!("*.{ext} (*)|*.{ext} *"),
            None => "*.gguf *.safetensors (*)|*.gguf *.safetensors *".to_string(),
        };
        attempts.push((
            "kdialog",
            vec![
                "--getopenfilename".to_string(),
                ".".to_string(),
                kdialog_filter,
                "--title".to_string(),
                title.to_string(),
            ],
        ));
        attempts.push((
            "yad",
            vec!["--file".to_string(), format!("--title={title}")],
        ));

        for (cmd, args) in attempts {
            match Command::new(cmd).args(&args).output() {
                Ok(out) => {
                    if out.status.success() {
                        let p = String::from_utf8_lossy(&out.stdout).trim().to_string();
                        return Ok(if p.is_empty() { None } else { Some(PathBuf::from(p)) });
                    }
                    return Ok(None);
                }
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => continue,
                Err(_) => return Ok(None),
            }
        }
        Err("ファイル選択ダイアログが見つかりません（zenity または kdialog をインストールしてください）。".to_string())
    }
}

pub fn pick_save_png(default_name: &str) -> Result<Option<PathBuf>, String> {
    #[cfg(target_os = "windows")]
    {
        win_dialog::save_png(default_name)
    }
    #[cfg(target_os = "macos")]
    {
        let script = format!(
            "POSIX path of (choose file name with prompt \"画像を保存\" default name \"{}\")",
            default_name.replace('\\', "\\\\").replace('"', "\\\"")
        );
        let out = Command::new("osascript")
            .args(["-e", &script])
            .output()
            .map_err(|_| "保存先ダイアログを開けませんでした。".to_string())?;
        if out.status.success() {
            let p = String::from_utf8_lossy(&out.stdout).trim().to_string();
            Ok(if p.is_empty() { None } else { Some(PathBuf::from(p)) })
        } else {
            Ok(None)
        }
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        let attempts: Vec<(&str, Vec<String>)> = vec![
            (
                "zenity",
                vec![
                    "--file-selection".to_string(),
                    "--save".to_string(),
                    "--confirm-overwrite".to_string(),
                    "--title=画像を保存".to_string(),
                    format!("--filename={default_name}"),
                ],
            ),
            (
                "kdialog",
                vec![
                    "--getsavefilename".to_string(),
                    default_name.to_string(),
                    "*.png".to_string(),
                ],
            ),
            (
                "yad",
                vec![
                    "--file".to_string(),
                    "--save".to_string(),
                    "--confirm-overwrite".to_string(),
                    format!("--filename={default_name}"),
                ],
            ),
        ];
        for (cmd, args) in attempts {
            match Command::new(cmd).args(&args).output() {
                Ok(out) => {
                    if out.status.success() {
                        let p = String::from_utf8_lossy(&out.stdout).trim().to_string();
                        return Ok(if p.is_empty() { None } else { Some(PathBuf::from(p)) });
                    }
                    return Ok(None);
                }
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => continue,
                Err(_) => return Ok(None),
            }
        }
        Err("保存先ダイアログが見つかりません（zenity または kdialog をインストールしてください）。".to_string())
    }
}

pub fn launch_app_window(url: &str, profile_dir: &Path) {
    let _ = std::fs::create_dir_all(profile_dir);
    let app_arg = format!("--app={url}");
    let profile_arg = format!("--user-data-dir={}", profile_dir.display());
    let common_args = [
        app_arg.as_str(),
        "--window-size=1080,760",
        profile_arg.as_str(),
        "--no-first-run",
        "--no-default-browser-check",
    ];

    #[cfg(target_os = "windows")]
    {
        let mut candidates = Vec::new();
        for env_key in ["ProgramFiles(x86)", "ProgramFiles", "LOCALAPPDATA"] {
            if let Some(base) = std::env::var_os(env_key) {
                let p = PathBuf::from(base);
                candidates.push(p.join("Microsoft").join("Edge").join("Application").join("msedge.exe"));
                candidates.push(p.join("Google").join("Chrome").join("Application").join("chrome.exe"));
            }
        }
        for bin in candidates {
            if bin.is_file() {
                if Command::new(&bin)
                    .args(common_args)
                    .stdin(Stdio::null())
                    .stdout(Stdio::null())
                    .stderr(Stdio::null())
                    .spawn()
                    .is_ok()
                {
                    return;
                }
            }
        }
        let mut cmd = Command::new("cmd");
        no_window(&mut cmd);
        let _ = cmd
            .args(["/c", "start", "", url])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn();
    }

    #[cfg(target_os = "macos")]
    {
        let candidates = [
            "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome",
            "/Applications/Microsoft Edge.app/Contents/MacOS/Microsoft Edge",
            "/Applications/Brave Browser.app/Contents/MacOS/Brave Browser",
            "/Applications/Chromium.app/Contents/MacOS/Chromium",
        ];
        for bin in candidates {
            if Path::new(bin).is_file() {
                if Command::new(bin)
                    .args(common_args)
                    .stdin(Stdio::null())
                    .stdout(Stdio::null())
                    .stderr(Stdio::null())
                    .spawn()
                    .is_ok()
                {
                    return;
                }
            }
        }
        let _ = Command::new("open")
            .arg(url)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn();
    }

    #[cfg(all(unix, not(target_os = "macos")))]
    {
        let candidates = [
            "google-chrome",
            "chromium",
            "chromium-browser",
            "microsoft-edge",
            "brave-browser",
        ];
        for bin in candidates {
            if Command::new(bin)
                .args(common_args)
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn()
                .is_ok()
            {
                return;
            }
        }
        let _ = Command::new("xdg-open")
            .arg(url)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn();
    }
}
