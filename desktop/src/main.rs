#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod download;
mod hardware;
mod inference;
mod inspect;
mod platform;
mod state;
mod wifi;

use state::AppState;
use std::collections::HashMap;
use std::fs;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{Shutdown, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;
use std::sync::Arc;
use std::time::{Duration, Instant};

// The default browser can host both editions on 127.0.0.1. Cookies are
// shared across ports, so never replace the preview launcher's session.
const SESSION_COOKIE: &str = "nagi_token";
const INDEX_HTML: &str = include_str!("../../assets/index.html");
const BRIDGE_JS: &[u8] = include_bytes!("bridge.js");
const ICON_SVG: &[u8] = include_bytes!("../icon.svg");

fn embedded_asset(name: &str) -> Option<(&'static str, &'static [u8])> {
    match name {
        "app.js" => Some(("application/javascript; charset=utf-8", include_bytes!("../../assets/app.js"))),
        "reader.js" => Some(("application/javascript; charset=utf-8", include_bytes!("../../assets/reader.js"))),
        "library.js" => Some(("application/javascript; charset=utf-8", include_bytes!("../../assets/library.js"))),
        "images.js" => Some(("application/javascript; charset=utf-8", include_bytes!("../../assets/images.js"))),
        "transfers.js" => Some(("application/javascript; charset=utf-8", include_bytes!("../../assets/transfers.js"))),
        "wifi.js" => Some(("application/javascript; charset=utf-8", include_bytes!("../../assets/wifi.js"))),
        "hardware.js" => Some(("application/javascript; charset=utf-8", include_bytes!("../../assets/hardware.js"))),
        "studio.js" => Some(("application/javascript; charset=utf-8", include_bytes!("../../assets/studio.js"))),
        "lora.js" => Some(("application/javascript; charset=utf-8", include_bytes!("../../assets/lora.js"))),
        "style.css" => Some(("text/css; charset=utf-8", include_bytes!("../../assets/style.css"))),
        "reader.css" => Some(("text/css; charset=utf-8", include_bytes!("../../assets/reader.css"))),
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
    head.push_str("X-Frame-Options: DENY\r\nCross-Origin-Resource-Policy: same-origin\r\nReferrer-Policy: same-origin\r\n");
    for (k, v) in extra_headers {
        head.push_str(&format!("{k}: {v}\r\n"));
    }
    head.push_str("\r\n");
    let _ = stream.write_all(head.as_bytes());
    let _ = stream.write_all(body);
    let _ = stream.flush();
}

// Cookies for the loopback host are shared across ports. Limit browser
// commands including revealing a pairing code to this UI. The authenticated
// local CLI does not send browser metadata.
fn local_post(headers: &HashMap<String, String>, host: &str) -> bool {
    if let Some(origin) = headers.get("origin") {
        if origin.strip_prefix("http://") != Some(host) {
            return false;
        }
    }
    !matches!(headers.get("sec-fetch-site"), Some(site) if site != "same-origin")
}

const HTML_CSP: &str = "default-src 'none'; script-src 'self'; style-src 'self' 'unsafe-inline'; img-src 'self'; connect-src 'self'; base-uri 'none'; form-action 'none'; frame-ancestors 'none'";
const ASSET_CSP: &str = "default-src 'none'; frame-ancestors 'none'";
const MAX_HTTP_LINE: usize = 8 * 1024;
const MAX_HTTP_HEADERS: usize = 64;
const MAX_HTTP_HEADER_BYTES: usize = 32 * 1024;

enum HttpLineError {
    TooLong,
    Io,
}

fn read_http_line<R: BufRead>(
    reader: &mut R,
    max_len: usize,
) -> Result<Option<String>, HttpLineError> {
    let mut out = Vec::new();
    loop {
        let buf = reader.fill_buf().map_err(|_| HttpLineError::Io)?;
        if buf.is_empty() {
            return if out.is_empty() {
                Ok(None)
            } else {
                String::from_utf8(out).map(Some).map_err(|_| HttpLineError::Io)
            };
        }
        if let Some(pos) = buf.iter().position(|&b| b == b'\n') {
            let take = pos + 1;
            if out.len().saturating_add(take) > max_len {
                return Err(HttpLineError::TooLong);
            }
            out.extend_from_slice(&buf[..take]);
            reader.consume(take);
            return String::from_utf8(out).map(Some).map_err(|_| HttpLineError::Io);
        }
        if out.len().saturating_add(buf.len()) > max_len {
            return Err(HttpLineError::TooLong);
        }
        let n = buf.len();
        out.extend_from_slice(buf);
        reader.consume(n);
    }
}

fn handle_client(mut stream: TcpStream, state: Arc<AppState>, port: u16) {
    let _ = stream.set_read_timeout(Some(Duration::from_secs(10)));
    let Ok(cloned) = stream.try_clone() else {
        return;
    };
    let mut reader = BufReader::new(cloned);
    let req_line = match read_http_line(&mut reader, MAX_HTTP_LINE) {
        Ok(Some(line)) => line,
        Ok(None) => return,
        Err(HttpLineError::TooLong) => {
            send_response(&mut stream, "414 URI Too Long", "text/plain; charset=utf-8", &[], b"URI Too Long");
            return;
        }
        Err(HttpLineError::Io) => return,
    };
    let parts: Vec<&str> = req_line.split_whitespace().collect();
    if parts.len() < 2 {
        return;
    }
    let method = parts[0];
    let target = parts[1];

    let mut headers: HashMap<String, String> = HashMap::new();
    let mut header_bytes = 0usize;
    loop {
        let line = match read_http_line(&mut reader, MAX_HTTP_LINE) {
            Ok(Some(l)) => l,
            Ok(None) => break,
            Err(HttpLineError::TooLong) => {
                send_response(
                    &mut stream,
                    "431 Request Header Fields Too Large",
                    "text/plain; charset=utf-8",
                    &[],
                    b"Request Header Fields Too Large",
                );
                return;
            }
            Err(HttpLineError::Io) => return,
        };
        header_bytes = header_bytes.saturating_add(line.len());
        if header_bytes > MAX_HTTP_HEADER_BYTES || headers.len() >= MAX_HTTP_HEADERS {
            send_response(
                &mut stream,
                "431 Request Header Fields Too Large",
                "text/plain; charset=utf-8",
                &[],
                b"Request Header Fields Too Large",
            );
            return;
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
    let host = host.strip_suffix('.').unwrap_or(host);
    let expected_ip = format!("127.0.0.1:{port}");
    let expected_lh = format!("localhost:{port}");
    let expected_v6 = format!("[::1]:{port}");
    if (host != expected_ip && host != expected_lh && host != expected_v6)
        || (method == "POST" && !local_post(&headers, host))
    {
        send_response(&mut stream, "403 Forbidden", "text/plain; charset=utf-8", &[], b"Forbidden");
        return;
    }

    let (path, query) = target.split_once('?').unwrap_or((target, ""));
    let cookies = headers
        .get("cookie")
        .map(|s| parse_cookies(s))
        .unwrap_or_default();
    let cookie_valid = cookies
        .get(SESSION_COOKIE)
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
        let cookie_val = format!("{SESSION_COOKIE}={}; HttpOnly; SameSite=Strict; Path=/", state.auth_token);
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
        send_response(
            &mut stream,
            "200 OK",
            "text/html; charset=utf-8",
            &[("Content-Security-Policy", HTML_CSP)],
            &html,
        );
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

    if method == "GET" && path == "/api/ping" {
        send_response(&mut stream, "200 OK", "application/json; charset=utf-8", &[], br#"{"ok":true}"#);
        return;
    }

    if method == "GET" && path == "/api/status" {
        let body = state.status_json().to_string().into_bytes();
        send_response(&mut stream, "200 OK", "application/json; charset=utf-8", &[], &body);
        return;
    }

    if method == "POST" && path == "/api/quit" {
        state.shutdown();
        remove_server_file_if_owned(&state.data_dir.join("server.json"), &state.auth_token);
        send_response(&mut stream, "200 OK", "application/json; charset=utf-8", &[], br#"{"ok":true}"#);
        std::thread::spawn(|| {
            std::thread::sleep(Duration::from_millis(120));
            std::process::exit(0);
        });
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
            send_response(
                &mut stream,
                "200 OK",
                mime,
                &[("Content-Security-Policy", ASSET_CSP)],
                bytes,
            );
            return;
        }
        if is_uuid_img(rel) {
            let file_path = state.data_dir.join(rel);
            if let Ok(bytes) = fs::read(file_path) {
                if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
                    send_response(
                        &mut stream,
                        "200 OK",
                        "image/png",
                        &[("Content-Security-Policy", ASSET_CSP)],
                        &bytes,
                    );
                    return;
                }
            }
        }
    }

    send_response(&mut stream, "404 Not Found", "text/plain; charset=utf-8", &[], b"Not Found");
}

struct CliArgs {
    data_dir: Option<PathBuf>,
    port: u16,
    no_browser: bool,
    exit_on_close: bool,
    quit: bool,
    show_help: bool,
    show_version: bool,
}

fn parse_args() -> CliArgs {
    let mut out = CliArgs {
        data_dir: None,
        port: 0,
        no_browser: false,
        exit_on_close: false,
        quit: false,
        show_help: false,
        show_version: false,
    };
    let mut it = std::env::args_os().skip(1);
    while let Some(arg) = it.next() {
        match arg.to_string_lossy().as_ref() {
            "--help" | "-h" => out.show_help = true,
            "--version" | "-V" => out.show_version = true,
            "--no-browser" => out.no_browser = true,
            "--keep-alive" => out.exit_on_close = false,
            "--exit-on-close" => out.exit_on_close = true,
            "--quit" => out.quit = true,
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
            other => eprintln!("不明なオプションです: {other}"),
        }
    }
    out
}

fn local_api_request(port: u16, method: &str, path: &str, token: &str) -> bool {
    let addr = std::net::SocketAddr::from(([127, 0, 0, 1], port));
    let Ok(mut stream) = TcpStream::connect_timeout(&addr, Duration::from_millis(500)) else {
        return false;
    };
    let _ = stream.set_read_timeout(Some(Duration::from_millis(1000)));
    let _ = stream.set_write_timeout(Some(Duration::from_millis(1000)));
    let req = format!(
        "{method} {path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nCookie: {SESSION_COOKIE}={token}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
    );
    if stream.write_all(req.as_bytes()).is_err() || stream.flush().is_err() {
        return false;
    }
    let mut buf = [0u8; 256];
    let n = stream.read(&mut buf).unwrap_or(0);
    if n == 0 {
        return false;
    }
    let head = String::from_utf8_lossy(&buf[..n]);
    head.starts_with("HTTP/1.1 200") || head.starts_with("HTTP/1.0 200")
}

fn read_existing_server(path: &Path) -> Option<(u16, String)> {
    let bytes = fs::read(path).ok()?;
    let val: serde_json::Value = serde_json::from_slice(&bytes).ok()?;
    let port = val["port"].as_u64().and_then(|p| u16::try_from(p).ok()).filter(|&p| p > 0)?;
    let token = val["token"].as_str().filter(|s| !s.is_empty())?.to_string();
    Some((port, token))
}

fn remove_server_file_if_owned(path: &Path, token: &str) {
    if let Some((_, existing)) = read_existing_server(path) {
        if existing == token {
            let _ = fs::remove_file(path);
        }
    }
}

fn main() {
    let args = parse_args();
    if args.show_version {
        println!("Nagi Desktop 2.2.0 (build 27)");
        return;
    }
    if args.show_help {
        println!("Nagi Desktop 2.2.0 (build 27)\n  --data-dir <dir>   データの保存先を指定\n  --port <port>      ローカル待受ポートを指定\n  --no-browser       自動でウィンドウを開かない\n  --keep-alive       ウィンドウを閉じても終了しない（既定）\n  --exit-on-close    ウィンドウを閉じたあと自動終了する\n  --quit             バックグラウンドのNagiを終了する");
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

    let server_file = data_dir.join("server.json");
    if let Some((existing_port, existing_token)) = read_existing_server(&server_file) {
        if args.port == 0 || args.port == existing_port {
            if local_api_request(existing_port, "GET", "/api/ping", &existing_token) {
                if args.quit {
                    let _ = local_api_request(existing_port, "POST", "/api/quit", &existing_token);
                    println!("Nagi stopped.");
                    return;
                }
                let start_url = format!("http://127.0.0.1:{existing_port}/start?t={existing_token}");
                println!("NAGI_URL={start_url}");
                let _ = std::io::stdout().flush();
                if !args.no_browser {
                    let profile_dir = data_dir.join(".browser-profile");
                    platform::launch_app_window(&start_url, &profile_dir);
                }
                return;
            }
            let _ = fs::remove_file(&server_file);
        }
    }
    if args.quit {
        println!("Nagi is not running.");
        return;
    }

    let token = platform::random_hex(24);
    let state = Arc::new(AppState::new(data_dir.clone(), exe_dir, token.clone()));

    let listener = TcpListener::bind(("127.0.0.1", args.port)).unwrap_or_else(|e| {
        eprintln!("Failed to bind local server: {e}");
        std::process::exit(1);
    });
    let port = listener.local_addr().unwrap().port();
    let server_meta = serde_json::json!({
        "pid": std::process::id(),
        "port": port,
        "token": token,
    });
    let _ = platform::write_private_file(&server_file, server_meta.to_string().as_bytes());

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

    {
        let watch = Arc::clone(&state);
        std::thread::spawn(move || loop {
            std::thread::sleep(Duration::from_secs(30));
            watch.reap_idle_resident();
        });
    }

    if args.exit_on_close {
        let watch = Arc::clone(&state);
        let sf = server_file.clone();
        let tok = token.clone();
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
                        watch.shutdown();
                        remove_server_file_if_owned(&sf, &tok);
                        std::process::exit(0);
                    }
                    continue;
                }
                if let Some(since) = *watch.hub.last_zero_at.lock().unwrap_or_else(|e| e.into_inner()) {
                    if since.elapsed() > Duration::from_secs(6) {
                        watch.shutdown();
                        remove_server_file_if_owned(&sf, &tok);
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

#[cfg(test)]
mod origin_tests {
    use super::*;

    #[test]
    fn stable_session_coexists_with_preview_cookie() {
        let cookies = parse_cookies("nagi_preview_token=preview; nagi_token=stable");
        assert_eq!(cookies[SESSION_COOKIE], "stable");
        assert!(!parse_cookies("nagi_preview_token=preview").contains_key(SESSION_COOKIE));
    }

    #[test]
    fn browser_commands_are_scoped_to_the_ui_port() {
        let host = "127.0.0.1:3123";
        let mut headers = HashMap::new();
        assert!(local_post(&headers, host));
        for origin in ["null", "http://127.0.0.1:3124", "https://example.org"] {
            headers.insert("origin".into(), origin.into());
            assert!(!local_post(&headers, host));
        }
        headers.insert("origin".into(), format!("http://{host}"));
        headers.insert("sec-fetch-site".into(), "same-origin".into());
        assert!(local_post(&headers, host));
        headers.insert("sec-fetch-site".into(), "same-site".into());
        assert!(!local_post(&headers, host));
    }
}
