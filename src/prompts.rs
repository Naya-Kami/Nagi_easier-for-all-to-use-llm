//! Explicitly saved prompts live outside the conversation index. They are
//! only read on demand, including on devices with a large chat history.
use super::{atomic, s, Result, Value, IO};
use serde::{Deserialize, Serialize};
use std::{fs, path::Path};

const READ_ERROR: &str = "保存したプロンプトを読み込めません。";
const CONFLICT: &str = "保存内容が変わりました。プロンプト一覧を開き直してください。";

#[derive(Serialize, Deserialize)]
struct Prompt {
    title: String,
    text: String,
    #[serde(rename = "type")]
    kind: String,
}

#[derive(Default, Serialize, Deserialize)]
struct Library {
    revision: u64,
    items: Vec<Prompt>,
}

pub(super) fn execute(dir: &Path, a: &Value) -> Result<Value> {
    let file = dir.join("prompts.json");
    let mut library: Library = match fs::read(&file) {
        Ok(bytes) => serde_json::from_slice(&bytes).map_err(|_| READ_ERROR)?,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Library::default(),
        Err(_) => return Err(READ_ERROR),
    };
    let op = s(a, "op");
    if op == "prompts" {
        return serde_json::to_value(library).map_err(|_| READ_ERROR);
    }
    // An index is only meaningful for the revision the user saw. A stale
    // desktop window must never update or delete a different prompt.
    if a["revision"].as_u64() != Some(library.revision) {
        return Err(CONFLICT);
    }
    let items = &mut library.items;
    let index = if a.get("index").is_some() {
        Some(
            a["index"]
                .as_u64()
                .filter(|i| *i < items.len() as u64)
                .ok_or(CONFLICT)? as usize,
        )
    } else {
        None
    };
    if op == "deletePrompt" {
        items.remove(index.ok_or(CONFLICT)?);
    } else {
        let title = s(a, "title");
        let text = s(a, "text");
        let kind = s(a, "type");
        if !matches!(kind, "chat" | "image")
            || title.is_empty()
            || title.chars().count() > 60
            || title.chars().any(char::is_control)
            || text.is_empty()
            || text.contains('\0')
            || text.chars().count() > 12000
        {
            return Err("プロンプトの名前と本文を確認してください。");
        }
        if kind == "chat" && (text.len() > 16000 || text.chars().count() > 8192) {
            return Err("チャット用のプロンプトが長すぎます。");
        }
        if let Some(i) = index {
            items.remove(i);
        } else if items.len() >= 60 {
            return Err("プロンプトは60件まで保存できます。");
        }
        items.insert(
            0,
            Prompt {
                title: title.into(),
                text: text.into(),
                kind: kind.into(),
            },
        );
    }
    library.revision = library.revision.checked_add(1).ok_or(IO)?;
    let out = serde_json::to_value(library).map_err(|_| IO)?;
    atomic(&file, &out)?;
    Ok(out)
}
