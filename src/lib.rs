pub mod image_formats;
mod lora;
mod model_delete;
mod picture;
mod prompts;
pub mod tensors;
use serde_json::{json, Value};
use std::{fs, path::Path};

type Result<T> = std::result::Result<T, &'static str>;
const IO: &str = "保存できませんでした。端末の空き容量をご確認ください。";
fn s<'a>(v: &'a Value, k: &str) -> &'a str {
    v[k].as_str().unwrap_or("").trim()
}
fn list<'a>(v: &'a Value, k: &str) -> &'a Vec<Value> {
    v[k].as_array().unwrap()
}
fn edit<'a>(v: &'a mut Value, k: &str) -> &'a mut Vec<Value> {
    v[k].as_array_mut().unwrap()
}
fn pos(v: &Value, k: &str, id: &str) -> Result<usize> {
    list(v, k)
        .iter()
        .position(|a| s(a, "id") == id)
        .ok_or("対象が見つかりません。")
}
fn model_name_taken(st: &Value, a: &Value, candidate: &str, except: &str) -> bool {
    let name = candidate.to_lowercase();
    list(st, "models")
        .iter()
        .any(|m| s(m, "id") != except && s(m, "name").to_lowercase() == name)
        || (except != "qwen"
            && a["lite"] != true
            && a["fourB"] != true
            && name == s(&builtin(), "name").to_lowercase())
}
fn checked_name(name: &str) -> Result<()> {
    if name.is_empty() || name.chars().count() > 60 || name.chars().any(char::is_control) {
        return Err("表示名は改行を含まない1〜60文字で入力してください。");
    }
    Ok(())
}
fn builtin() -> Value {
    json!({"id":"qwen","name":"Qwen3 0.6B","type":"chat","size":396705472,"builtin":true})
}
fn initial(lite: bool) -> Value {
    if lite {
        return json!({"models":[],"active":"","current":"","chats":[],"budget":512,"resolution":384});
    }
    json!({"models":[builtin()],"active":"qwen","current":"","chats":[],"budget":512,"resolution":384})
}
// Old indexes carry no favorite flag. They remain valid without migration.
fn summary(chat: &Value) -> Value {
    json!({"id":chat["id"],"name":chat["name"],"time":chat["time"],
           "image":chat["image"]==true,"favorite":chat["favorite"]==true})
}

fn history_page<'a>(mut chats: impl Iterator<Item = &'a Value>) -> Value {
    let rows = chats.by_ref().take(20).map(summary).collect();
    let mut page = json!({"more": chats.next().is_some()});
    page["rows"] = Value::Array(rows);
    page
}

fn shortcuts(state: &Value) -> Value {
    let chats = list(state, "chats");
    let mut favorites = Vec::new();
    let mut count = 0;
    for chat in chats.iter().filter(|c| c["favorite"] == true) {
        count += 1;
        if favorites.len() < 3 {
            favorites.push(summary(chat));
        }
    }
    let last = chats
        .iter()
        .find(|c| c["id"] == state["current"])
        .or_else(|| chats.first());
    json!({"favorites":favorites,"count":count,"last":last.map(summary)})
}
fn compute_mode(state: &Value) -> Option<&str> {
    match s(state, "compute") {
        mode @ ("auto" | "integrated" | "discrete" | "cpu") => Some(mode),
        mode => {
            let mut parts = mode.splitn(3, ':');
            let kind = parts.next()?;
            let index = parts.next()?;
            let name = parts.next()?;
            (matches!(kind, "integrated" | "discrete")
                && index.parse::<u8>().ok()?.to_string() == index
                && !name.trim().is_empty()
                && name.len() <= 256
                && !name.chars().any(char::is_control))
            .then_some(mode)
        }
    }
}

fn view(state: &Value) -> Value {
    let models = &state["models"];
    let chat = pos(state, "chats", s(state, "current"))
        .ok()
        .map(|i| &state["chats"][i]);
    json!({"models":models,"loras":state["loras"],"active":state["active"],"chat":chat,"budget":state["budget"],
           "thinking":state["thinking"] == true,
           "appearance":state["appearance"],
           "compute":compute_mode(state).unwrap_or("auto"),"highPerformance":state["highPerformance"] == true,
           "imageFormats":image_formats::catalog(),
           "imageComponents":image_formats::component_catalog(),
           "resolution":state["resolution"],"imageSettings":state["imageSettings"],"shortcuts":shortcuts(state)})
}
fn job(model: &Value, chat: &Value, st: &Value) -> Value {
    let entries = list(chat, "entries");
    let mut messages = vec![];
    if model["type"] == "image" {
        messages.push(entries.last().unwrap()["text"].clone());
    } else {
        // The engine accepts at most 16 KiB before tokenization. Bound the
        // Binder payload as well, keeping only complete user/assistant pairs.
        let newest = entries.last().unwrap();
        let mut bytes = s(newest, "text").len();
        messages.push(newest["text"].clone());
        for e in entries
            .iter()
            .rev()
            .skip(1)
            .take_while(|e| e["modelId"] == model["id"])
            .take(15)
        {
            if e["error"] == true {
                continue;
            }
            let Some(reply) = e["reply"].as_str() else {
                continue;
            };
            bytes += s(e, "text").len() + reply.len();
            if bytes > 16000 {
                break;
            }
            messages.push(json!(reply));
            messages.push(e["text"].clone());
        }
        messages.reverse();
    }
    json!({"model":model["id"],"loras":model["loras"].as_array().cloned().unwrap_or_default(),"turns":messages,"image":model["type"]=="image","budget":st["budget"],
           "thinking":st["thinking"] == true,
           "compute":compute_mode(st).unwrap_or("auto"),"highPerformance":st["highPerformance"] == true,
           "imageSettings":entries.last().unwrap()["imageSettings"]})
}
fn safe_id(id: &str) -> bool {
    id.len() == 36 && id.bytes().all(|c| c.is_ascii_hexdigit() || c == b'-')
}
fn apply(st: &mut Value, a: &Value) -> Result<Value> {
    let id = s(a, "id");
    let op = s(a, "op");
    let name = s(a, "name");
    let now = a["time"].as_u64().unwrap_or(0);
    match op {
        "load" => {}
        "registerLora" => lora::register(st, a)?,
        "setLoras" => lora::assign(st, id, &a["loras"])?,
        "forgetLora" => lora::forget(st, id)?,
        "favorite" => {
            let i = pos(st, "chats", id)?;
            let favorite = a["value"]
                .as_bool()
                .ok_or("お気に入りの設定を確認してください。")?;
            st["chats"][i]["favorite"] = json!(favorite);
            return Ok(json!({"item":summary(&st["chats"][i]),"shortcuts":shortcuts(st)}));
        }
        "history" => {
            let start = a["start"].as_u64().unwrap_or(0).min(list(st, "chats").len() as u64) as usize;
            let q = s(a, "query").to_lowercase();
            let favorites = a["favoritesOnly"] == true;
            let chats = list(st, "chats");
            // Unfiltered pages can jump directly to the requested offset.
            if !favorites && q.is_empty() {
                return Ok(history_page(chats.iter().skip(start)));
            }
            let matches = chats.iter().filter(|c| {
                (!favorites || c["favorite"] == true)
                    && (q.is_empty() || s(c, "name").to_lowercase().contains(&q))
            });
            return Ok(history_page(matches.skip(start)));
        }
        "new" => st["current"] = json!(""),
        "open" => {
            let i = pos(st, "chats", id)?;
            st["current"] = json!(id);
            let last = list(&st["chats"][i], "entries").last().ok_or(IO)?;
            let models = list(st, "models");
            // Never turn a text question into an image (or vice versa) when
            // the model used in an old conversation has been removed.
            st["active"] = models
                .iter()
                .find(|m| m["id"] == last["modelId"])
                .or_else(|| models.iter().find(|m| m["type"] == last["type"]))
                .map(|m| m["id"].clone())
                .unwrap_or(json!(""));
        }
        "remove" => {
            let i = pos(st, "chats", id)?;
            edit(st, "chats").remove(i);
            if st["current"] == id {
                st["current"] = json!("")
            }
        }
        "rename" => {
            if name.is_empty() || name.chars().count() > 80 || name.chars().any(char::is_control) {
                return Err("名前は改行を含まない1〜80文字で入力してください。");
            }
            let i = pos(st, "chats", id)?;
            st["chats"][i]["name"] = json!(name);
        }
        "select" => {
            pos(st, "models", id)?;
            st["active"] = json!(id);
            if a["newChat"] == true {
                st["current"] = json!("");
            }
        }
        "forget" | "disableBuiltin" => {
            let i = pos(st, "models", id)?;
            if op == "disableBuiltin" {
                if a["lite"] == true || id != "qwen" || st["models"][i]["builtin"] != true {
                    return Err("内蔵モデルを確認してください。");
                }
            } else if !safe_id(id) || st["models"][i]["builtin"] == true {
                return Err("このモデルは削除できません。");
            }
            let model = edit(st, "models").remove(i);
            if st["active"] == id {
                let remaining = list(st, "models");
                st["active"] = remaining
                    .iter()
                    .find(|m| m["type"] == model["type"])
                    .map(|m| m["id"].clone())
                    .unwrap_or(json!(""));
            }
        }
        "restoreBuiltin" => {
            if a["lite"] == true || a["fourB"] == true || pos(st, "models", "qwen").is_ok() {
                return Err("内蔵モデルを戻せません。");
            }
            edit(st, "models").insert(0, builtin());
            if s(st, "active").is_empty() {
                st["active"] = json!("qwen")
            }
        }
        "settings" => {
            let target_model = s(a, "modelId");
            if a["clearModelSettings"] == true {
                if target_model.is_empty() {
                    return Err("設定値をご確認ください。");
                }
                let idx = pos(st, "models", target_model)?;
                if st["models"][idx]["type"] != "image" {
                    return Err("画像モデルを選んでください。");
                }
                if let Some(obj) = st["models"][idx].as_object_mut() {
                    obj.remove("imageSettings");
                }
            } else {
                if !matches!(a["budget"].as_u64(), Some(256 | 512 | 1024)) {
                    return Err("設定値をご確認ください。");
                }
                if let Some(mode) = a.get("compute") {
                    if compute_mode(a).is_none() {
                        return Err("処理デバイスを選んでください。");
                    }
                    st["compute"] = mode.clone();
                }
                if let Some(value) = a.get("highPerformance") {
                    if !value.is_boolean() {
                        return Err("設定値をご確認ください。");
                    }
                    st["highPerformance"] = value.clone();
                }
                if let Some(value) = a.get("thinking") {
                    if !value.is_boolean() {
                        return Err("設定値をご確認ください。");
                    }
                    st["thinking"] = value.clone();
                }
                let options = if a.get("imageSettings").is_some() {
                    picture::checked(&a["imageSettings"])?
                } else if matches!(a["resolution"].as_u64(), Some(256 | 384 | 512)) {
                    picture::defaults(&a["resolution"])
                } else {
                    return Err("画像設定をご確認ください。");
                };
                if !target_model.is_empty() {
                    let idx = pos(st, "models", target_model)?;
                    if st["models"][idx]["type"] != "image" {
                        return Err("画像モデルを選んでください。");
                    }
                    st["models"][idx]["imageSettings"] = options;
                } else {
                    // Retain a valid square fallback for earlier indexes and tools.
                    if options["width"] == options["height"]
                        && matches!(options["width"].as_u64(), Some(256 | 384 | 512))
                    {
                        st["resolution"] = options["width"].clone();
                    }
                    st["imageSettings"] = options;
                }
                st["budget"] = a["budget"].clone();
            }
        }
        "renameModel" => {
            let index = pos(st, "models", id)?;
            checked_name(name)?;
            if model_name_taken(st, a, name, id) {
                return Err("同じ表示名のモデルがあります。");
            }
            st["models"][index]["name"] = json!(name);
            return Ok(json!({"models":st["models"]}));
        }
        "register" => {
            if !safe_id(id) || pos(st, "models", id).is_ok() {
                return Err("登録できませんでした。");
            }
            checked_name(name)?;
            let taken = |candidate: &str| model_name_taken(st, a, candidate, "");
            let mut name = name.to_owned();
            if a["downloaded"] == true && a["fourB"] == true {
                if list(st, "models").iter().any(|m| m["downloaded"] == true) {
                    return Err("このモデルはすでに登録されています。");
                }
                let mut index = 2;
                while taken(&name) {
                    name = format!("Qwen3.5 4B ({index})");
                    index += 1;
                }
            } else if taken(&name) {
                return Err("同じ表示名のモデルがあります。");
            }
            if !matches!(s(a, "type"), "chat" | "image") {
                return Err("種類を選んでください。");
            }
            let mut model = json!({"id":id,"name":name,"type":a["type"],"size":a["size"],"preferred":a["preferred"]==true,"downloaded":a["downloaded"]==true});
            if let Some(original) = a["fileName"].as_str() {
                model["fileName"] = json!(original);
            }
            if model["type"] == "image" {
                image_formats::register(&mut model, a)?;
                if let Some(pred) = a["prediction"].as_str() {
                    if matches!(pred, "v" | "edm_v") {
                        model["detectedPrediction"] = json!(pred);
                    }
                }
                image_formats::seed_default_settings(&mut model, &st["imageSettings"])?;
            }
            if a["preferred"] == true {
                edit(st, "models").insert(0, model);
            } else {
                edit(st, "models").push(model);
            }
            st["active"] = json!(id);
            if a["newChat"] == true {
                st["current"] = json!("");
            }
        }
        "send" => {
            let text = s(a, "text");
            if text.is_empty() || text.contains('\0') || text.chars().count() > 12000 {
                return Err("メッセージは1〜12,000文字で入力してください。");
            }
            let m = st["models"][pos(st, "models", s(st, "active"))?].clone();
            if m["type"] == "chat" && (text.len() > 16000 || text.chars().count() > 8192) {
                return Err("入力が長すぎます。文章を分けて送信してください。");
            }
            let mut chat = match pos(st, "chats", s(st, "current")) {
                Ok(i) => edit(st, "chats").remove(i),
                Err(_) => {
                    json!({"id":id,"name":text.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(30).collect::<String>(),"entries":[]})
                }
            };
            chat["time"] = json!(now);
            chat["image"] = json!(m["type"] == "image");
            if !safe_id(id) {
                return Err("入力を確認してください。");
            }
            let mut e = json!({"id":id,"text":text,"modelId":m["id"],"name":m["name"],"type":m["type"],"error":true});
            if m["loras"].is_array() {
                e["loras"] = m["loras"].clone();
            }
            if m["type"] == "image" {
                let source = if m["imageSettings"].is_object() {
                    &m["imageSettings"]
                } else {
                    &st["imageSettings"]
                };
                e["imageSettings"] = picture::snapshot(source, id)?;
                e["imageFormat"] = json!(image_formats::id(&m));
                image_formats::apply_settings(&m, &mut e["imageSettings"])?;
            }
            edit(&mut chat, "entries").push(e);
            st["current"] = chat["id"].clone();
            edit(st, "chats").insert(0, chat);
            let mut request = job(&m, &st["chats"][0], st);
            if m["type"] == "image" {
                image_formats::bind(&mut request, &m)?;
            }
            return Ok(json!({"job":request,"view":view(st)}));
        }
        "finish" => {
            let last = edit(st, "chats")
                .iter_mut()
                .find_map(|c| {
                    c["entries"]
                        .as_array_mut()?
                        .last_mut()
                        .filter(|e| e["id"] == id)
                })
                .ok_or("履歴が変更されました。")?;
            if !safe_id(id) {
                return Err("保存できませんでした。");
            }
            if let Some(message) = a["reason"].as_str() {
                last["reason"] = json!(message);
            } else {
                if last["type"] == "image" {
                    last["file"] = json!(id)
                } else {
                    let reply = a["reply"].as_str().unwrap_or("");
                    if reply.len() > 256 * 1024 {
                        return Err("返答を保存できませんでした。");
                    }
                    last["reply"] = json!(reply);
                }
                last["error"] = json!(false);
                last["status"] = a["status"].clone();
            }
        }
        _ => return Err("未対応の操作です。"),
    }
    Ok(view(st))
}
// The index contains titles and model settings. Only the active thread or
// the one being deleted needs its message bodies read from storage.
fn payload(dir: &Path, chat: &Value) -> Result<std::path::PathBuf> {
    let key = s(chat, "id");
    if !safe_id(key) {
        return Err(IO);
    }
    Ok(dir.join(format!(
        "{}-{}.json",
        key,
        chat["revision"].as_u64().unwrap_or_default()
    )))
}
fn hydrate(dir: &Path, st: &mut Value, id: &str) -> Result<()> {
    let index = pos(st, "chats", id)?;
    let chat = &mut st["chats"][index];
    if !chat["entries"].is_array() {
        let bytes = fs::read(payload(dir, chat)?).map_err(|_| IO)?;
        chat["entries"] = serde_json::from_slice(&bytes).map_err(|_| IO)?;
    }
    let entries = chat["entries"].as_array().ok_or(IO)?;
    if entries.is_empty() || entries.iter().any(|e| !safe_id(s(e, "id"))) {
        return Err("この会話を読み込めません。");
    }
    Ok(())
}
fn atomic(path: &Path, value: &Value) -> Result<()> {
    use std::io::Write;
    let tmp = path.with_extension("tmp");
    let bytes = serde_json::to_vec(value).map_err(|_| IO)?;
    let write_res = (|| -> std::io::Result<()> {
        let mut f = fs::File::create(&tmp)?;
        f.write_all(&bytes)?;
        f.sync_all()?;
        Ok(())
    })();
    if write_res.is_err() {
        let _ = fs::remove_file(&tmp);
        return Err(IO);
    }
    fs::rename(&tmp, path).map_err(|_| {
        let _ = fs::remove_file(&tmp);
        IO
    })
}
fn model_files(dir: &Path, model: &Value) -> Result<Vec<std::path::PathBuf>> {
    let id = s(model, "id");
    if id == "qwen" {
        Ok(vec![dir.join("qwen.tmp"), dir.join("qwen.model")])
    } else if safe_id(id) && model["type"] == "image" {
        image_formats::paths(dir, model)
    } else if safe_id(id) {
        Ok(vec![dir.join(format!("{id}.model"))])
    } else {
        Err("モデルの登録情報を確認してください。")
    }
}

fn storage(dir: &Path, st: &Value, a: &Value) -> Result<Value> {
    let mut models = st["models"].clone();
    let mut bytes = 0;
    for m in models.as_array_mut().unwrap() {
        let used = if m["type"] == "image" {
            let (size, problems) = image_formats::inventory(dir, m)?;
            m["fileProblems"] = json!(problems);
            size
        } else {
            model_files(dir, m)?
                .iter()
                .filter_map(|p| fs::metadata(p).ok())
                .filter(|f| f.is_file())
                .map(|f| f.len())
                .sum::<u64>()
        };
        m["used"] = json!(used);
        bytes += used;
    }
    let mut loras = st["loras"].clone();
    let mut lora_bytes = 0u64;
    for v in loras.as_array_mut().unwrap() {
        let id = s(v, "id");
        if !safe_id(id) {
            return Err(IO);
        }
        let used = fs::metadata(dir.join(format!("{id}.lora")))
            .ok()
            .filter(|f| f.is_file())
            .map(|f| f.len())
            .unwrap_or(0);
        v["used"] = json!(used);
        lora_bytes += used;
    }
    Ok(
        json!({"models":models,"active":st["active"],"used":bytes,"loras":loras,"loraBytes":lora_bytes,
         "setup":a["setup"],"free":a["free"],"canRestore":a["lite"]!=true && a["fourB"]!=true && pos(st,"models","qwen").is_err()}),
    )
}

pub fn execute(dir: &Path, a: Value) -> Result<Value> {
    if matches!(s(&a, "op"), "prompts" | "savePrompt" | "deletePrompt") {
        return prompts::execute(dir, &a);
    }
    if a["op"] == "imageCatalog" {
        return Ok(image_formats::catalog());
    }
    if a["op"] == "imageComponents" {
        return Ok(image_formats::component_catalog());
    }
    if a["op"] == "componentStatus" {
        return Ok(image_formats::component_status(dir));
    }
    if a["op"] == "discardComponent" {
        image_formats::discard_component(dir, s(&a, "id"))?;
        return Ok(json!({"componentState": image_formats::component_status(dir)}));
    }
    let file = dir.join("nagi.json");
    let mut st = match fs::read(&file) {
        Ok(bytes) => serde_json::from_slice(&bytes).map_err(|_| "保存データを読み込めません。")?,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            initial(a["lite"] == true || a["fourB"] == true)
        }
        Err(_) => return Err(IO),
    };
    let op = s(&a, "op");
    let id = s(&a, "id");
    if !st["models"].is_array()
        || !st["chats"].is_array()
        || list(&st, "chats").iter().any(|c| !safe_id(s(c, "id")))
        || list(&st, "models")
            .iter()
            .any(|m| s(m, "id") != "qwen" && !safe_id(s(m, "id")))
    {
        return Err("保存データを読み込めません。");
    }
    model_delete::recover(dir, &st)?;
    if a["fourB"] == true
        && fs::metadata(dir.join("qwen.model")).map(|f| f.len()).ok() != Some(396705472)
        && pos(&st, "models", "qwen").is_ok()
    {
        apply(&mut st, &json!({"op":"disableBuiltin","id":"qwen"}))?;
    }
    if st["loras"].is_null() {
        st["loras"] = json!([]);
    }
    if !st["loras"].is_array() || list(&st, "loras").iter().any(|m| !safe_id(s(m, "id"))) {
        return Err(IO);
    }
    let backfill_image_settings = |obj: &mut serde_json::Map<String, Value>| {
        obj.entry("prediction").or_insert_with(|| json!("auto"));
        obj.entry("rngType").or_insert_with(|| json!("auto"));
        obj.entry("samplerRngType").or_insert_with(|| json!("auto"));
        obj.entry("flowShift").or_insert_with(|| json!(0.0));
        obj.entry("eta").or_insert_with(|| json!(0.0));
        obj.entry("distilledGuidance").or_insert_with(|| json!(0.0));
        obj.entry("cfgRescale").or_insert_with(|| json!(0.0));
        obj.entry("ztsnr").or_insert_with(|| json!("auto"));
        obj.entry("cache").or_insert_with(|| json!("off"));
        obj.entry("weightType").or_insert_with(|| json!("auto"));
    };
    if st["imageSettings"].is_null() {
        st["imageSettings"] = picture::defaults(&st["resolution"]);
    } else if let Some(obj) = st["imageSettings"].as_object_mut() {
        backfill_image_settings(obj);
    }
    if let Some(models) = st["models"].as_array_mut() {
        for m in models {
            if let Some(obj) = m.get_mut("imageSettings").and_then(Value::as_object_mut) {
                backfill_image_settings(obj);
            }
        }
    }
    if op == "storage" {
        let mut out = storage(dir, &st, &a)?;
        out["imageComponents"] = image_formats::component_catalog();
        out["componentState"] = image_formats::component_status(dir);
        return Ok(out);
    }
    // The launch screen and favorites need only the small index.
    if op == "menu" {
        let mut result = view(&st);
        result["chat"] = Value::Null;
        result["setup"] = a["setup"].clone();
        result["componentState"] = image_formats::component_status(dir);
        return Ok(result);
    }
    if op == "appearance" {
        let theme = s(&a, "theme");
        let font = a["font"].as_u64();
        if !matches!(theme, "system" | "light" | "dark")
            || !matches!(font, Some(15 | 16 | 18 | 20))
            || !a["enterSends"].is_boolean()
        {
            return Err("表示と入力の設定を確認してください。");
        }
        st["appearance"] = json!({"theme":theme,"font":font,"enterSends":a["enterSends"]});
        atomic(&file, &st)?;
        return Ok(st["appearance"].take());
    }
    if matches!(op, "favorite" | "renameModel") {
        let value = apply(&mut st, &a)?;
        atomic(&file, &st)?;
        return Ok(value);
    }
    if op == "history" {
        return apply(&mut st, &a);
    }
    let current = s(&st, "current").to_string();
    if op == "open" {
        hydrate(dir, &mut st, id)?
    } else if !current.is_empty()
        && op != "new"
        && !(matches!(op, "select" | "register") && a["newChat"] == true)
    {
        hydrate(dir, &mut st, &current)?
    }
    let mut removed = vec![];
    if op == "remove" {
        hydrate(dir, &mut st, id)?;
        let chat = &st["chats"][pos(&st, "chats", id)?];
        removed.push(payload(dir, chat)?);
        for e in list(chat, "entries") {
            let f = s(e, "file");
            if safe_id(f) {
                removed.push(dir.join(format!("{f}.img")));
            }
        }
    }
    let deleting = if matches!(op, "forget" | "disableBuiltin") {
        model_files(dir, &st["models"][pos(&st, "models", id)?])?
    } else {
        vec![]
    };
    // Real Android jobs cannot opt out. Host UI tests run with stand-in weights.
    let verify = cfg!(target_os = "android") || a["verifyFiles"] == true;
    if verify && op == "send" {
        let m = &st["models"][pos(&st, "models", s(&st, "active"))?];
        if m["type"] == "image" {
            image_formats::check(dir, m)?;
        }
    }
    let mut value = apply(&mut st, &a)?;
    if verify && op == "register" && a["type"] == "image" {
        image_formats::check(dir, &st["models"][pos(&st, "models", id)?])?;
    }
    if op == "load" {
        value["componentState"] = image_formats::component_status(dir);
        return Ok(value);
    }
    // Publish a fresh message file first. A failed index write leaves the
    // previous revision intact and usable on restart.
    for chat in edit(&mut st, "chats") {
        let Some(entries) = chat.as_object_mut().unwrap().remove("entries") else {
            continue;
        };
        if !matches!(op, "send" | "finish") && chat["revision"].is_number() {
            continue;
        }
        let n = chat["revision"].as_u64().unwrap_or(0);
        if n > 0 {
            removed.push(payload(dir, chat)?)
        }
        chat["revision"] = json!(n.checked_add(1).ok_or(IO)?);
        atomic(&payload(dir, chat)?, &entries)?;
    }
    if matches!(op, "forget" | "disableBuiltin" | "forgetLora") {
        // Prepare the new index before freeing a possibly large model.
        // Staging ensures a crash or denied unlink cannot strand an orphaned registration.
        use std::io::Write;
        let tmp = file.with_extension("tmp");
        let bytes = serde_json::to_vec(&st).map_err(|_| IO)?;
        let write_res = (|| -> std::io::Result<()> {
            let mut f = fs::File::create(&tmp)?;
            f.write_all(&bytes)?;
            f.sync_all()?;
            Ok(())
        })();
        if write_res.is_err() {
            let _ = fs::remove_file(&tmp);
            return Err(IO);
        }
        let paths = if op == "forgetLora" {
            vec![dir.join(format!("{id}.lora"))]
        } else {
            deleting
        };
        if let Err(err) = model_delete::commit(dir, &paths, &st) {
            let _ = fs::remove_file(&tmp);
            return Err(err);
        }
    } else {
        atomic(&file, &st)?;
    }
    for f in removed {
        let _ = fs::remove_file(f);
    }
    Ok(value)
}

#[cfg(target_os = "android")]
#[no_mangle]
pub extern "system" fn Java_jp_nagi_chat_Main_probeImage(
    env: jni::JNIEnv,
    cls: jni::objects::JClass,
    data: jni::objects::JByteArray,
    length: jni::sys::jlong,
) -> jni::sys::jstring {
    Java_jp_nagi_chat_Main_probeImageFor(env, cls, data, length, 0)
}

#[cfg(target_os = "android")]
#[no_mangle]
pub extern "system" fn Java_jp_nagi_chat_Main_probeImageFor(
    env: jni::JNIEnv,
    _: jni::objects::JClass,
    data: jni::objects::JByteArray,
    length: jni::sys::jlong,
    flexible: jni::sys::jboolean,
) -> jni::sys::jstring {
    let result = std::panic::catch_unwind(|| {
        let header = env
            .convert_byte_array(&data)
            .map_err(|_| "ヘッダーを読み込めません。")?;
        image_formats::probe_for(&header, u64::try_from(length).ok(), flexible != 0)
    })
    .unwrap_or(Err("ファイルの種類を判定できません。"))
    .unwrap_or_else(|e| json!({"failure":e}));
    env.new_string(result.to_string())
        .map(|s| s.into_raw())
        .unwrap_or(std::ptr::null_mut())
}

#[cfg(target_os = "android")]
#[no_mangle]
pub extern "system" fn Java_jp_nagi_chat_Main_core(
    mut env: jni::JNIEnv,
    _: jni::objects::JClass,
    path: jni::objects::JString,
    raw: jni::objects::JString,
) -> jni::sys::jstring {
    let (path, raw) = match (env.get_string(&path), env.get_string(&raw)) {
        (Ok(p), Ok(r)) => (String::from(p), String::from(r)),
        _ => {
            let err = json!({"failure":"入力の読み込みに失敗しました。"}).to_string();
            return env.new_string(err).map(|s| s.into_raw()).unwrap_or(std::ptr::null_mut());
        }
    };
    let result = std::panic::catch_unwind(|| {
        execute(
            Path::new(&path),
            serde_json::from_str(&raw).unwrap_or_default(),
        )
    })
    .unwrap_or(Err("処理に失敗しました。"))
    .unwrap_or_else(|e| json!({"failure":e}));
    env.new_string(result.to_string())
        .map(|s| s.into_raw())
        .unwrap_or(std::ptr::null_mut())
}
