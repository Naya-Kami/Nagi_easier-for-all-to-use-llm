// Line-delimited host adapter for the UI tests, never packaged in Android builds.
use std::io::{self, BufRead};
use std::path::Path;
fn main() {
    let dir = std::env::args().nth(1).unwrap();
    for line in io::stdin().lock().lines() {
        let cmd = serde_json::from_str(&line.unwrap()).unwrap();
        println!(
            "{}",
            nagi::execute(Path::new(&dir), cmd)
                .unwrap_or_else(|msg| serde_json::json!({"failure":msg}))
        );
    }
}
