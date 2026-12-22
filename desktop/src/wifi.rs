// The helper runs separately from the local web server. Its only control
// channel is a pair of inherited pipes. Parent exit closes stdin.
use crate::{inference, platform};
use std::io::{BufRead, BufReader, Write};
use std::path::Path;
use std::process::{Child, ChildStdout, Command, Stdio};

struct Worker {
    child: Child,
    output: BufReader<ChildStdout>,
}

impl Worker {
    fn launch(dir: &Path) -> Result<Self, String> {
        let mut command = Command::new(inference::find_worker(dir, "nagi-llama")?);
        platform::no_window(&mut command);
        let mut child = command
            .arg("--wifi")
            .env_remove("NAGI_WIFI")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|_| "Wi-Fi 共有を起動できません。")?;
        let output = BufReader::new(child.stdout.take().unwrap());
        Ok(Self { child, output })
    }

    fn exchange(&mut self, line: &str) -> std::io::Result<String> {
        writeln!(self.child.stdin.as_mut().unwrap(), "{line}")?;
        let mut reply = String::new();
        if self.output.read_line(&mut reply)? == 0 {
            return Err(std::io::ErrorKind::UnexpectedEof.into());
        }
        Ok(reply.trim_end().to_owned())
    }
}

impl Drop for Worker {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

#[derive(Default)]
pub struct Wifi(Option<Worker>);

impl Wifi {
    fn send(&mut self, line: &str) -> Result<String, String> {
        match self.0.as_mut().unwrap().exchange(line) {
            Ok(reply) => Ok(reply),
            Err(_) => {
                self.0 = None;
                Err("Wi-Fi 共有が終了しました。".into())
            }
        }
    }

    pub fn config(&mut self) -> String {
        if self.0.is_none() {
            return String::new();
        }
        self.send("config")
            .ok()
            .filter(|s| s != "error")
            .unwrap_or_default()
    }

    pub fn request(&mut self, dir: &Path, line: &str) -> Result<String, String> {
        if line.len() > 96
            || !line.bytes().all(|b| (32..=126).contains(&b))
            || !(matches!(line, "interfaces" | "status" | "peers" | "stop" | "clear")
                || line.starts_with("start ")
                || line.starts_with("add "))
        {
            return Err("共有の操作を確認してください。".into());
        }
        if self.0.is_none() {
            match line {
                "peers" | "clear" => return Ok(String::new()),
                "status" | "stop" => return Ok("off".into()),
                _ => {}
            }
            self.0 = Some(Worker::launch(dir)?);
        }
        self.send(line)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn commands_cannot_read_keys_or_inject_lines() {
        let mut wifi = Wifi::default();
        for command in [
            "config",
            " status\nconfig",
            "stop\rstart",
            "add\0ip",
            "clear ",
            "status extra",
        ] {
            assert!(wifi.request(Path::new("."), command).is_err());
        }
        assert_eq!(wifi.request(Path::new("."), "status").unwrap(), "off");
        assert_eq!(wifi.request(Path::new("."), "peers").unwrap(), "");
        assert!(wifi.0.is_none());
    }
}
