//! Settings are saved per installation. A snapshot including the resolved seed
//! goes into the image's message, so a later settings change cannot rewrite it.
use super::{s, Result};
use serde_json::{json, Value};

pub fn defaults(side: &Value) -> Value {
    let size = match side.as_u64() {
        Some(n @ (256 | 384 | 512)) => n,
        _ => 384,
    };
    json!({"width":size, "height":size, "steps":16, "cfg":7, "seed":null,
           "sampler":"auto","schedule":"auto","clipSkip":0,"negative":""})
}

pub fn checked(v: &Value) -> Result<Value> {
    if !matches!(v["width"].as_u64(), Some(256..=1024))
        || !matches!(v["height"].as_u64(), Some(256..=1024))
    {
        return Err("幅と高さは256〜1,024の整数で入力してください。");
    }
    if !matches!(v["steps"].as_u64(), Some(1..=100)) {
        return Err("ステップ数は1〜100の整数で入力してください。");
    }
    let cfg = v["cfg"].as_f64().unwrap_or_default();
    if !(1.0..=15.0).contains(&cfg) || (cfg * 2.0).fract() != 0.0 {
        return Err("プロンプトの強さは1〜15の範囲で0.5刻みにしてください。");
    }
    if !v["seed"].is_null() && !matches!(v["seed"].as_u64(), Some(0..=2147483647)) {
        return Err("シードは0〜2,147,483,647の整数で入力してください。");
    }
    if !matches!(
        v["sampler"].as_str(),
        Some(
            "auto"
                | "euler_a"
                | "euler"
                | "dpm++2m"
                | "dpm++2mv2"
                | "dpm++2m_sde"
                | "dpm++2m_sde_bt"
                | "dpm++2s_a"
                | "dpm2"
                | "heun"
                | "res_multistep"
                | "res_2s"
                | "er_sde"
                | "euler_a_cfg_pp"
                | "euler_cfg_pp"
                | "euler_ge"
                | "lcm"
                | "tcd"
                | "ddim_trailing"
                | "ipndm"
                | "ipndm_v"
                | "lms"
        )
    ) || !matches!(
        v["schedule"].as_str(),
        Some(
            "auto"
                | "discrete"
                | "karras"
                | "exponential"
                | "simple"
                | "sgm_uniform"
                | "beta"
                | "smoothstep"
                | "kl_optimal"
                | "bong_tangent"
                | "gits"
                | "lcm"
                | "flux"
                | "flux2"
                | "logit_normal"
        )
    ) || !matches!(v["clipSkip"].as_u64(), Some(0..=2))
    {
        return Err("サンプラー、スケジューラー、CLIPスキップを確認してください。");
    }
    let negative = v["negative"]
        .as_str()
        .ok_or("除外する内容を確認してください。")?;
    if negative.chars().count() > 600 || negative.contains('\0') {
        return Err("除外する内容は600文字以内で入力してください。");
    }
    Ok(
        json!({"width":v["width"], "height":v["height"],"steps":v["steps"],
               "cfg":v["cfg"],"seed":v["seed"],"sampler":v["sampler"],
               "schedule":v["schedule"],"clipSkip":v["clipSkip"],"negative":s(v,"negative")}),
    )
}

pub fn snapshot(settings: &Value, id: &str) -> Result<Value> {
    let mut values = checked(settings)?;
    if values["seed"].is_null() {
        // The message ID comes from Java UUID.randomUUID(). The low bits
        // contain no UUID version or variant bits.
        let low =
            u32::from_str_radix(&id[28..], 16).map_err(|_| "シードを作成できませんでした。")?;
        values["seed"] = json!(low & 0x7fff_ffff);
    }
    Ok(values)
}
