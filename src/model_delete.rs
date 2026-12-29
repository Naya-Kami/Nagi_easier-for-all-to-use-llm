//! A split model is one registration. Stage its files in the same filesystem
//! so a failed rename or an interrupted delete cannot strand half a model.
use crate::{pos, safe_id, Result, IO};
use serde_json::Value;
use std::{
    fs,
    io::ErrorKind,
    path::{Path, PathBuf},
};

const STAGING: &str = ".pending-model-delete";
const ERROR: &str = "モデルのファイルを削除できませんでした。";

// The app's serial disk executor runs this before exposing or changing the
// index. The atomic replacement of nagi.json is the only commit point.
pub fn recover(dir: &Path, index: &Value) -> Result<()> {
    let staging = dir.join(STAGING);
    let contents = match fs::read_dir(&staging) {
        Ok(items) => items,
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(()),
        Err(_) => return Err(IO),
    };
    for entry in contents {
        let entry = entry.map_err(|_| IO)?;
        let name = entry.file_name().into_string().map_err(|_| IO)?;
        let (id, suffix) = name.split_once('.').ok_or(IO)?;
        if !entry.file_type().map_err(|_| IO)?.is_file() {
            return Err(IO);
        }
        let still_registered = if id == "qwen" && matches!(suffix, "model" | "tmp") {
            pos(index, "models", "qwen").is_ok()
        } else if safe_id(id) && suffix == "lora" {
            pos(index, "loras", id).is_ok()
        } else if safe_id(id) && crate::image_formats::is_model_suffix(suffix) {
            pos(index, "models", id).is_ok()
        } else {
            return Err(IO);
        };
        if still_registered {
            let original = dir.join(name);
            if original.try_exists().map_err(|_| IO)? {
                return Err(IO);
            }
            fs::rename(entry.path(), original).map_err(|_| IO)?;
        } else {
            fs::remove_file(entry.path()).map_err(|_| ERROR)?;
        }
    }
    fs::remove_dir(staging).map_err(|_| IO)
}

pub fn commit(dir: &Path, paths: &[PathBuf], next: &Value) -> Result<()> {
    let staging = dir.join(STAGING);
    fs::create_dir(&staging).map_err(|_| ERROR)?;
    let attempt = || -> Result<()> {
        for path in paths {
            match fs::symlink_metadata(path) {
                Err(e) if e.kind() == ErrorKind::NotFound => continue,
                Ok(m) if m.is_file() => {}
                _ => return Err(ERROR),
            }
            fs::rename(path, staging.join(path.file_name().ok_or(IO)?)).map_err(|_| ERROR)?;
        }
        fs::rename(dir.join("nagi.tmp"), dir.join("nagi.json")).map_err(|_| IO)
    };
    if let Err(message) = attempt() {
        // Restore immediately. If the process dies, recover() does the same
        // on the next request because the old index is still authoritative.
        for path in paths {
            let staged = staging.join(path.file_name().ok_or(IO)?);
            if staged.is_file() && !path.try_exists().map_err(|_| IO)? {
                fs::rename(staged, path).map_err(|_| IO)?;
            }
        }
        fs::remove_dir(staging).map_err(|_| IO)?;
        return Err(message);
    }
    recover(dir, next)
}
