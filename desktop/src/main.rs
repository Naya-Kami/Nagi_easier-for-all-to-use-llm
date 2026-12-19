#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod download;
mod inference;
mod inspect;
mod platform;
mod state;

use state::AppState;
use std::collections::HashMap;
use std::fs;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{Shutdown, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;
use std::sync::Arc;
use std::time::{Duration, Instant};

const INDEX_HTML: &str = include_str!("../../assets/index.html");
const BRIDGE_JS: &[u8] = include_bytes!("bridge.js");
const ICON_SVG: &[u8] = include_bytes!("../icon.svg");

fn embedded_asset(name: &str) -> Option<(&'static str, &'static [u8])> {
    match name {
        "app.js" => Some(("application/javascript; charset=utf-8", include_bytes!("../../assets/app.js"))),
        "images.js" => Some(("application/javascript; charset=utf-8", include_bytes!("../../assets/images.js"))),
        "transfers.js" => Some(("application/javascript; charset=utf-8", include_bytes!("../../assets/transfers.js"))),
        "studio.js" => Some(("application/javascript; charset=utf-8", include_bytes!("../../assets/studio.js"))),
        "lora.js" => Some(("application/javascript; charset=utf-8", include_bytes!("../../assets/lora.js"))),
        "style.css" => Some(("text/css; charset=utf-8", include_bytes!("../../assets/style.css"))),
        "studio.css" => Some(("text/css; charset=utf-8", include_bytes!("../../assets/studio.css"))),
        "images.css" => Some(("text/css; charset=utf-8", include_bytes!("../../assets/images.css"))),
        "desktop.css" => Some(("text/css; charset=utf-8", include_bytes!("desktop.css"))),
        "nagi.webp" => Some(("image/webp", include_bytes!("../../assets/nagi.webp"))),
        "licenses.txt" => Some(("text/plain; charset=utf-8", include_bytes!("../../assets/licenses.txt"))),
        "desktop-bridge.js" => Some(("application/javascript; charset=utf-8", BRIDGE_JS)),
        "icon.svg" => Some(("image/svg+xml; charset=utf-8", ICON_SVG)),
        _ => None,
    }
}

fn is_uuid_img(name: &str) -> bool {
    name.len() == 40
        && name.ends_with(".img")
        && name[..36]
            .bytes()
            .all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f' | b'-'))
}

fn render_index_html() -> Vec<u8> {
    let head_injected = INDEX_HTML.replacen(
        "</head>",
        "<link rel=\"icon\" href=\"icon.svg\" />\n    <link rel=\"stylesheet\" href=\"desktop.css\" />\n  </head>",
        1,
    );
    head_injected
        .replacen(
            "<script src=\"studio.js\"></script>",
            "<script src=\"desktop-bridge.js\"></script>\n    <script src=\"studio.js\"></script>",
            1,
        )
        .into_bytes()
}

fn parse_cookies(cookie_hdr: &str) -> HashMap<String, String> {
    let mut map = HashMap::new();
    for part in cookie_hdr.split(';') {
        if let Some((k, v)) = part.split_once('=') {
            map.insert(k.trim().to_string(), v.trim().to_string());
        }
    }
    map
}

fn send_response(
    stream: &mut TcpStream,
    status: &str,
    content_type: &str,
    extra_headers: &[(&str, &str)],
    body: &[u8],
) {
    let mut head = format!(
        "HTTP/1.1 {status}\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\nCache-Control: no-store\r\nX-Content-Type-Options: nosniff\r\nConnection: close\r\n",
        body.len()
    );
    for (k, v) in extra_headers {
        head.push_str(&format!("{k}: {v}\r\n"));
    }
    head.push_str("\r\n");
    let _ = stream.write_all(head.as_bytes());
    let _ = stream.write_all(body);
    let _ = stream.flush();
}

fn handle_client(mut stream: TcpStream, state: Arc<AppState>, port: u16) {
    let _ = stream.set_read_timeout(Some(Duration::from_secs(10)));
    let Ok(cloned) = stream.try_clone() else {
        return;
    };
    let mut reader = BufReader::new(cloned);
    let mut req_line = String::new();
    if reader.read_line(&mut req_line).unwrap_or(0) == 0 {
        return;
    }
    let parts: Vec<&str> = req_line.split_whitespace().collect();
    if parts.len() < 2 {
        return;
    }
    let method = parts[0];
    let target = parts[1];

    let mut headers: HashMap<String, String> = HashMap::new();
    loop {
        let mut line = String::new();
        if reader.read_line(&mut line).unwrap_or(0) == 0 {
            break;
        }
        let trimmed = line.trim_end_matches(&['\r', '\n'][..]);
        if trimmed.is_empty() {
            break;
        }
        if let Some((k, v)) = trimmed.split_once(':') {
            headers.insert(k.trim().to_ascii_lowercase(), v.trim().to_string());
        }
    }

    let host = headers.get("host").map(|s| s.as_str()).unwrap_or("");
    let expected_ip = format!("127.0.0.1:{port}");
    let expected_lh = format!("localhost:{port}");
    if host != expected_ip && host != expected_lh {
        send_response(&mut stream, "403 Forbidden", "text/plain; charset=utf-8", &[], b"Forbidden");
        return;
    }

    let (path, query) = target.split_once('?').unwrap_or((target, ""));
    let cookies = headers
        .get("cookie")
        .map(|s| parse_cookies(s))
        .unwrap_or_default();
    let cookie_valid = cookies
        .get("nagi_token")
        .map(|v| v == &state.auth_token)
        .unwrap_or(false);

    if method == "GET" && path == "/start" {
        let token_param = query
            .split('&')
            .filter_map(|kv| kv.split_once('='))
            .find(|(k, _)| *k == "t")
            .map(|(_, v)| v)
            .unwrap_or("");
        if token_param != state.auth_token {
            send_response(&mut stream, "403 Forbidden", "text/plain; charset=utf-8", &[], b"Forbidden");
            return;
        }
        let cookie_val = format!("nagi_token={}; HttpOnly; SameSite=Strict; Path=/", state.auth_token);
        send_response(
            &mut stream,
            "302 Found",
            "text/plain; charset=utf-8",
            &[("Location", "/"), ("Set-Cookie", &cookie_val)],
            b"",
        );
        return;
    }

    if !cookie_valid {
        send_response(
            &mut stream,
            "403 Forbidden",
            "text/plain; charset=utf-8",
            &[],
            b"Open Nagi from the application launcher.",
        );
        return;
    }

    if method == "GET" && (path == "/" || path == "/index.html") {
        let html = render_index_html();
        send_response(&mut stream, "200 OK", "text/html; charset=utf-8", &[], &html);
        return;
    }

    if method == "GET" && path == "/api/events" {
        let _ = stream.set_read_timeout(None);
        let head = b"HTTP/1.1 200 OK\r\nContent-Type: text/event-stream; charset=utf-8\r\nCache-Control: no-cache\r\nConnection: keep-alive\r\nX-Content-Type-Options: nosniff\r\n\r\n: ok\n\n";
        if stream.write_all(head).is_err() || stream.flush().is_err() {
            return;
        }
        let (rx, _n) = state.hub.subscribe();
        loop {
            match rx.recv_timeout(Duration::from_secs(15)) {
                Ok(event) => {
                    if stream.write_all(event.as_bytes()).is_err() || stream.flush().is_err() {
                        break;
                    }
                }
                Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {
                    if stream.write_all(b": ping\n\n").is_err() || stream.flush().is_err() {
                        break;
                    }
                }
                Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => break,
            }
        }
        state.hub.disconnect();
        let _ = stream.shutdown(Shutdown::Both);
        return;
    }

    if method == "POST" && path == "/api/cancel-transfer" {
        state.cancel_transfer();
        send_response(&mut stream, "200 OK", "application/json; charset=utf-8", &[], b"{}");
        return;
    }

    if method == "POST" && path == "/api/perform" {
        let len: usize = headers
            .get("content-length")
            .and_then(|s| s.parse().ok())
            .unwrap_or(0);
        if len == 0 || len > 2 * 1024 * 1024 {
            send_response(&mut stream, "400 Bad Request", "application/json; charset=utf-8", &[], r#"{"failure":"不正なリクエストです。"}"#.as_bytes());
            return;
        }
        let mut body = vec![0u8; len];
        if reader.read_exact(&mut body).is_err() {
            send_response(&mut stream, "400 Bad Request", "application/json; charset=utf-8", &[], r#"{"failure":"リクエストを読み込めませんでした。"}"#.as_bytes());
            return;
        }
        let payload: serde_json::Value = match serde_json::from_slice(&body) {
            Ok(v) => v,
            Err(_) => {
                send_response(&mut stream, "400 Bad Request", "application/json; charset=utf-8", &[], r#"{"failure":"形式を確認してください。"}"#.as_bytes());
                return;
            }
        };
        let raw = payload["raw"].as_str().unwrap_or("");
        let result = state.perform(raw);
        let resp_bytes = result.to_string().into_bytes();
        send_response(&mut stream, "200 OK", "application/json; charset=utf-8", &[], &resp_bytes);
        return;
    }

    if method == "GET" {
        let rel = path.trim_start_matches('/');
        if let Some((mime, bytes)) = embedded_asset(rel) {
            send_response(&mut stream, "200 OK", mime, &[], bytes);
            return;
        }
        if is_uuid_img(rel) {
            let file_path = state.data_dir.join(rel);
            if let Ok(bytes) = fs::read(file_path) {
                send_response(&mut stream, "200 OK", "image/png", &[], &bytes);
                return;
            }
        }
    }

    send_response(&mut stream, "404 Not Found", "text/plain; charset=utf-8", &[], b"Not Found");
}

struct CliArgs {
    data_dir: Option<PathBuf>,
    port: u16,
    no_browser: bool,
    keep_alive: bool,
    show_help: bool,
    show_version: bool,
}

fn parse_args() -> CliArgs {
    let mut out = CliArgs {
        data_dir: None,
        port: 0,
        no_browser: false,
        keep_alive: false,
        show_help: false,
        show_version: false,
    };
    let mut it = std::env::args_os().skip(1);
    while let Some(arg) = it.next() {
        match arg.to_string_lossy().as_ref() {
            "--help" | "-h" => out.show_help = true,
            "--version" | "-V" => out.show_version = true,
            "--no-browser" => out.no_browser = true,
            "--keep-alive" => out.keep_alive = true,
            "--data-dir" => {
                if let Some(v) = it.next() {
                    out.data_dir = Some(PathBuf::from(v));
                }
            }
            "--port" => {
                if let Some(v) = it.next() {
                    if let Ok(p) = v.to_string_lossy().parse::<u16>() {
                        out.port = p;
                    }
                }
            }
            _ => {}
        }
    }
    out
}

fn main() {
    let args = parse_args();
    if args.show_version {
        println!("Nagi Desktop 1.5.2");
        return;
    }
    if args.show_help {
        println!("Nagi Desktop 1.5.2\n  --data-dir <dir>   データの保存先を指定\n  --port <port>      ローカル待受ポートを指定\n  --no-browser       自動でウィンドウを開かない\n  --keep-alive       ウィンドウを閉じても終了しない");
        return;
    }

    let exe_path = std::env::current_exe().unwrap_or_else(|_| PathBuf::from("nagi"));
    let exe_dir = exe_path.parent().unwrap_or_else(|| Path::new(".")).to_path_buf();
    let data_dir = args
        .data_dir
        .unwrap_or_else(|| platform::default_data_dir(&exe_dir));
    if fs::create_dir_all(&data_dir).is_err() {
        eprintln!("Failed to initialize data directory: {}", data_dir.display());
        std::process::exit(1);
    }

    let token = platform::random_hex(24);
    let state = Arc::new(AppState::new(data_dir.clone(), exe_dir, token.clone()));

    let listener = TcpListener::bind(("127.0.0.1", args.port)).unwrap_or_else(|e| {
        eprintln!("Failed to bind local server: {e}");
        std::process::exit(1);
    });
    let port = listener.local_addr().unwrap().port();
    let start_url = format!("http://127.0.0.1:{port}/start?t={token}");
    println!("NAGI_URL={start_url}");
    let _ = std::io::stdout().flush();

    if !args.no_browser {
        let profile_dir = data_dir.join(".browser-profile");
        let url_clone = start_url.clone();
        std::thread::spawn(move || {
            platform::launch_app_window(&url_clone, &profile_dir);
        });
    }

    if !args.keep_alive {
        let watch = Arc::clone(&state);
        std::thread::spawn(move || {
            let boot = Instant::now();
            loop {
                std::thread::sleep(Duration::from_secs(1));
                let ever = watch.hub.ever_connected.load(Ordering::Relaxed);
                let active = watch.hub.active_count.load(Ordering::Relaxed);
                if active > 0 || watch.busy() {
                    continue;
                }
                if !ever {
                    if boot.elapsed() > Duration::from_secs(45) {
                        std::process::exit(0);
                    }
                    continue;
                }
                if let Some(since) = *watch.hub.last_zero_at.lock().unwrap() {
                    if since.elapsed() > Duration::from_secs(6) {
                        std::process::exit(0);
                    }
                }
            }
        });
    }

    for conn in listener.incoming() {
        if let Ok(stream) = conn {
            let st = Arc::clone(&state);
            std::thread::spawn(move || handle_client(stream, st, port));
        }
    }
}
