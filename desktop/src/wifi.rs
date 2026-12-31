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
    profile_sent: bool,
}

// Control messages are short text lines, including JSON arrays/objects.
// A crashed helper can close its pipe partway through a reply.
fn read_reply(reader: &mut impl BufRead) -> io::Result<String> {
    let mut reply = String::new();
    reader.take(64 * 1024).read_line(&mut reply)?;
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
        let Some(stdout) = child.stdout.take() else {
            let _ = child.kill();
            let _ = child.wait();
            return Err("端末間の共有を起動できません。".into());
        };
        let mut reader = BufReader::new(stdout);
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
        Ok(Self {
            child,
            output,
            profile_sent: false,
        })
    }

    fn exchange(&mut self, line: &str) -> std::io::Result<String> {
        let stdin = self
            .child
            .stdin
            .as_mut()
            .ok_or_else(|| io::Error::new(io::ErrorKind::BrokenPipe, "stdin"))?;
        writeln!(stdin, "{line}")?;
        // Pairing includes a network connection and a handshake. Querying
        // already-paired devices must also work during local-only inference.
        let seconds = if line.starts_with("add ") { 30 } else { 8 };
        self.output.recv_timeout(Duration::from_secs(seconds)).map_err(|e| {
            match e {
                RecvTimeoutError::Timeout => io::ErrorKind::TimedOut,
                RecvTimeoutError::Disconnected => io::ErrorKind::UnexpectedEof,
            }
            .into()
        })
    }

    fn send_profile(&mut self, profile: &str) -> std::io::Result<()> {
        let clean: String = profile.chars().filter(|c| *c != '\r' && *c != '\n').collect();
        let line = format!("profile {clean}");
        let reply = self.exchange(&line)?;
        if reply == "ok" {
            self.profile_sent = true;
        }
        Ok(())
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
        let Some(active) = worker.as_mut() else {
            return Err("端末間の共有が終了しました。".into());
        };
        match active.exchange(line) {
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
            .filter(|s| s != "error" && !s.starts_with("error:"))
            .unwrap_or_default()
    }

    pub fn shutdown(&mut self) {
        if self.provider.is_some() {
            let _ = Self::send(&mut self.provider, "stop");
            self.provider = None;
        }
        if self.control.is_some() {
            let _ = Self::send(&mut self.control, "clear");
            self.control = None;
        }
    }

    pub fn request(&mut self, dir: &Path, line: &str) -> Result<String, String> {
        let allowed_exact = matches!(
            line,
            "interfaces" | "status" | "code" | "regen" | "kick" | "discover" | "peers" | "stop" | "clear"
        );
        let allowed_prefix = (line.starts_with("start ") && !line["start ".len()..].trim().is_empty())
            || (line.starts_with("add ") && !line["add ".len()..].trim().is_empty())
            || (line.starts_with("remove ") && !line["remove ".len()..].trim().is_empty());
        if line.len() > 128
            || !line.bytes().all(|b| (32..=126).contains(&b))
            || !(allowed_exact || allowed_prefix)
        {
            return Err("共有の操作を確認してください。".into());
        }
        let start = line.starts_with("start ");
        let add = line.starts_with("add ");
        if start
            && self.provider.is_none()
            && self.control.is_some()
            && Self::send(&mut self.control, "peers").ok().as_deref() == Some("[]")
        {
            // Release the idle address-listing process on provider-only devices.
            self.control = None;
        }
        let worker = if start || matches!(line, "status" | "code" | "regen" | "kick" | "stop") {
            &mut self.provider
        } else {
            &mut self.control
        };
        let launch = worker.is_none();
        if launch {
            match line {
                "peers" | "clear" => return Ok("[]".into()),
                "status" | "stop" => return Ok("off".into()),
                "code" | "regen" | "kick" => return Ok("error".into()),
                _ if line.starts_with("remove ") => return Ok("[]".into()),
                _ => {}
            }
            let mode = if start && line.split_ascii_whitespace().nth(3) != Some("cpu") {
                "auto"
            } else {
                "cpu"
            };
            *worker = Some(Worker::launch(dir, mode)?);
        }
        if (start || add) && !worker.as_ref().unwrap().profile_sent {
            let profile = crate::hardware::wifi_profile_json(dir);
            if worker.as_mut().unwrap().send_profile(&profile).is_err() {
                *worker = None;
                return Err("端末間の共有が終了しました。".into());
            }
        }
        let reply = Self::send(worker, line)?;
        if reply == "off"
            || line == "clear"
            || (line.starts_with("remove ") && reply == "[]")
            || (launch && (reply == "error" || reply.starts_with("error:")))
        {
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
        let oversized = format!("{}\n", "x".repeat(64 * 1024));
        assert!(read_reply(&mut oversized.as_bytes()).is_err());
    }

    #[test]
    fn commands_cannot_read_peer_keys_or_inject_lines() {
        let mut wifi = Wifi::default();
        for command in [
            "config",
            "profile {}",
            " status\nconfig",
            "stop\rstart",
            "add\0ip",
            "clear ",
            "status extra",
            "code extra",
            "regen extra",
            "kick extra",
            "discover extra",
            "remove ",
            "code\nconfig",
        ] {
            assert!(wifi.request(Path::new("."), command).is_err(), "{command:?}");
        }
        assert_eq!(wifi.request(Path::new("."), "status").unwrap(), "off");
        assert_eq!(wifi.request(Path::new("."), "stop").unwrap(), "off");
        assert_eq!(wifi.request(Path::new("."), "code").unwrap(), "error");
        assert_eq!(wifi.request(Path::new("."), "regen").unwrap(), "error");
        assert_eq!(wifi.request(Path::new("."), "kick").unwrap(), "error");
        assert_eq!(wifi.request(Path::new("."), "peers").unwrap(), "[]");
        assert_eq!(wifi.request(Path::new("."), "clear").unwrap(), "[]");
        assert_eq!(wifi.request(Path::new("."), "remove 192.168.0.9").unwrap(), "[]");
        assert!(wifi.control.is_none() && wifi.provider.is_none());
    }
}
