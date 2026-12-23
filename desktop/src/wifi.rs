// The helper runs separately from the local web server. Its only control
// channel is a pair of inherited pipes. Parent exit closes stdin.
use crate::{inference, platform};
use std::io::{self, BufRead, BufReader, Read, Write};
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::AtomicBool;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError};
use std::time::Duration;

struct Worker {
    child: Child,
    output: Receiver<String>,
}

// Control messages are short text lines, including an empty line for no peers.
// A crashed helper can close its pipe partway through a code or a peer list.
fn read_reply(reader: &mut impl BufRead) -> io::Result<String> {
    let mut reply = String::new();
    reader.take(16 * 1024).read_line(&mut reply)?;
    if !reply.ends_with('\n') {
        return Err(io::ErrorKind::InvalidData.into());
    }
    reply.truncate(reply.trim_end().len());
    Ok(reply)
}

impl Worker {
    fn launch(dir: &Path, mode: &str) -> Result<Self, String> {
        let path = inference::select_worker(dir, "nagi-llama", mode, &AtomicBool::new(false))?;
        let mut command = Command::new(path);
        let threads = std::thread::available_parallelism().map_or(0, |n| n.get());
        platform::no_window(&mut command);
        let mut child = command
            .arg("--wifi")
            .env_remove("NAGI_WIFI")
            .env("NAGI_CPU_THREADS", threads.to_string())
            .env("NAGI_PERFORMANCE_THREADS", "0")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|_| "端末間の共有を起動できません。")?;
        // Never hold the Wi-Fi mutex indefinitely waiting for a hung driver
        // or helper. Dropping the worker closes both sides of the reader.
        let mut reader = BufReader::new(child.stdout.take().unwrap());
        let (tx, output) = mpsc::sync_channel(0);
        let pump = std::thread::Builder::new().spawn(move || {
            while let Ok(reply) = read_reply(&mut reader) {
                if tx.send(reply).is_err() {
                    break;
                }
            }
        });
        if pump.is_err() {
            let _ = child.kill();
            let _ = child.wait();
            return Err("端末間の共有を起動できません。".into());
        }
        Ok(Self { child, output })
    }

    fn exchange(&mut self, line: &str) -> std::io::Result<String> {
        writeln!(self.child.stdin.as_mut().unwrap(), "{line}")?;
        // Pairing includes a network connection and a handshake. Querying
        // already-paired devices must also work during local-only inference.
        let seconds = if line.starts_with("add ") { 30 } else { 8 };
        self.output.recv_timeout(Duration::from_secs(seconds)).map_err(|e| {
            match e {
                RecvTimeoutError::Timeout => io::ErrorKind::TimedOut,
                RecvTimeoutError::Disconnected => io::ErrorKind::UnexpectedEof,
            }.into()
        })
    }
}

impl Drop for Worker {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

// Listing addresses and pairing must not start a GPU probe. Keep pairing
// keys independent of the optional provider and its graphics driver.
#[derive(Default)]
pub struct Wifi {
    control: Option<Worker>,
    provider: Option<Worker>,
}

impl Wifi {
    fn send(worker: &mut Option<Worker>, line: &str) -> Result<String, String> {
        match worker.as_mut().unwrap().exchange(line) {
            Ok(reply) => Ok(reply),
            Err(_) => {
                *worker = None;
                Err("端末間の共有が終了しました。".into())
            }
        }
    }

    pub fn config(&mut self) -> String {
        if self.control.is_none() {
            return String::new();
        }
        Self::send(&mut self.control, "config")
            .ok()
            .filter(|s| s != "error")
            .unwrap_or_default()
    }

    pub fn request(&mut self, dir: &Path, line: &str) -> Result<String, String> {
        if line.len() > 128
            || !line.bytes().all(|b| (32..=126).contains(&b))
            || !(matches!(line, "interfaces" | "status" | "code" | "peers" | "stop" | "clear")
                || line.starts_with("start ")
                || line.starts_with("add "))
        {
            return Err("共有の操作を確認してください。".into());
        }
        let start = line.starts_with("start ");
        if start && self.provider.is_none() && self.control.is_some()
            && Self::send(&mut self.control, "peers")?.is_empty()
        {
            // Release the idle address-listing process on provider-only devices.
            self.control = None;
        }
        let worker = if start || matches!(line, "status" | "code" | "stop") {
            &mut self.provider
        } else {
            &mut self.control
        };
        let launch = worker.is_none();
        if launch {
            match line {
                "peers" | "clear" => return Ok(String::new()),
                "status" | "stop" => return Ok("off".into()),
                "code" => return Ok("error".into()),
                _ => {}
            }
            let mode = if start && line.split_ascii_whitespace().nth(3) != Some("cpu") {
                "auto"
            } else {
                "cpu"
            };
            *worker = Some(Worker::launch(dir, mode)?);
        }
        let reply = Self::send(worker, line)?;
        if reply == "off" || (launch && reply == "error") || line == "clear" {
            *worker = None;
        }
        Ok(reply)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn control_requires_a_complete_bounded_reply() {
        let mut reader = &b"\noff\r\npartial"[..];
        assert_eq!(read_reply(&mut reader).unwrap(), "");
        assert_eq!(read_reply(&mut reader).unwrap(), "off");
        assert!(read_reply(&mut reader).is_err());
        let oversized = format!("{}\n", "x".repeat(16 * 1024));
        assert!(read_reply(&mut oversized.as_bytes()).is_err());
    }

    #[test]
    fn commands_cannot_read_peer_keys_or_inject_lines() {
        let mut wifi = Wifi::default();
        for command in [
            "config",
            " status\nconfig",
            "stop\rstart",
            "add\0ip",
            "clear ",
            "status extra",
            "code extra",
            "code\nconfig",
        ] {
            assert!(wifi.request(Path::new("."), command).is_err());
        }
        assert_eq!(wifi.request(Path::new("."), "status").unwrap(), "off");
        assert_eq!(wifi.request(Path::new("."), "code").unwrap(), "error");
        assert_eq!(wifi.request(Path::new("."), "peers").unwrap(), "");
        assert!(wifi.control.is_none() && wifi.provider.is_none());
    }
}
