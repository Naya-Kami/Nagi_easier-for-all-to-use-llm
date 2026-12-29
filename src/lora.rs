use super::{edit, list, pos, s, safe_id, Result};
use serde_json::{json, Value};

// The library owns files. Each base model owns an ordered list of references,
// and each message gets its own immutable copy for provenance.
pub fn register(st: &mut Value, a: &Value) -> Result<()> {
    let (id, name, kind) = (s(a, "id"), s(a, "name"), s(a, "type"));
    if !safe_id(id)
        || pos(st, "loras", id).is_ok()
        || !matches!(kind, "chat" | "image")
        || !matches!(a["size"].as_u64(), Some(1..))
    {
        return Err("LoRAを登録できませんでした。");
    }
    if name.is_empty() || name.chars().count() > 60 || name.chars().any(char::is_control) {
        return Err("表示名は改行を含まない1〜60文字で入力してください。");
    }
    let lower_name = name.to_lowercase();
    if list(st, "loras")
        .iter()
        .any(|v| v["type"] == kind && s(v, "name").to_lowercase() == lower_name)
    {
        return Err("同じ名前のLoRAが登録済みです。");
    }
    edit(st, "loras").push(json!({"id":id,"name":name,"type":kind,"size":a["size"]}));
    let target = s(a, "target");
    if !target.is_empty() {
        let i = pos(st, "models", target)?;
        let mut entries = st["models"][i]["loras"]
            .as_array()
            .cloned()
            .unwrap_or_default();
        entries.push(json!({"id":id,"weight":a["weight"]}));
        assign(st, target, &Value::Array(entries))?;
    }
    Ok(())
}
pub fn assign(st: &mut Value, target: &str, values: &Value) -> Result<()> {
    let i = pos(st, "models", target)?;
    let entries = values.as_array().ok_or("LoRAの設定を確認してください。")?;
    if !entries.is_empty() && !crate::image_formats::accepts_lora(&st["models"][i]) {
        return Err("この画像生成方式にはLoRAを適用できません。");
    }
    if entries.len() > 3 {
        return Err("同時に使えるLoRAは3件までです。");
    }
    let mut refs: Vec<Value> = Vec::new();
    for v in entries {
        let id = s(v, "id");
        let adapter = &st["loras"][pos(st, "loras", id)?];
        let weight = v["weight"].as_f64().unwrap_or_default();
        if adapter["type"] != st["models"][i]["type"] || !safe_id(id) {
            return Err("ベースモデルに合う種類のLoRAを選んでください。");
        }
        if !(0.05..=2.0).contains(&weight) || (weight * 20.0 - (weight * 20.0).round()).abs() > 1e-6
        {
            return Err("LoRAの強さは0.05〜2.00の範囲で指定してください。");
        }
        if refs.iter().any(|r| r["id"] == id) {
            return Err("同じLoRAは複数指定できません。");
        }
        refs.push(json!({"id":id,"weight":v["weight"],"name":adapter["name"]}));
    }
    // A temporary switch-off should not discard a carefully chosen weight.
    for v in &refs {
        st["models"][i]["loraWeights"][s(v, "id")] = v["weight"].clone();
    }
    st["models"][i]["loras"] = Value::Array(refs);
    Ok(())
}
pub fn forget(st: &mut Value, id: &str) -> Result<()> {
    if !safe_id(id) {
        return Err("LoRAの登録情報を確認してください。");
    }
    let i = pos(st, "loras", id)?;
    edit(st, "loras").remove(i);
    for model in edit(st, "models") {
        if let Some(weights) = model["loraWeights"].as_object_mut() {
            weights.remove(id);
        }
        if let Some(entries) = model["loras"].as_array_mut() {
            entries.retain(|e| e["id"] != id);
        }
    }
    Ok(())
}
