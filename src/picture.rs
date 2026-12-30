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
           "sampler":"auto","schedule":"auto","clipSkip":0,"negative":"",
           "prediction":"auto","rngType":"auto","samplerRngType":"auto",
           "flowShift":0.0,"eta":0.0,"distilledGuidance":0.0,
           "cfgRescale":0.0,"ztsnr":"auto",
           "cache":"off","weightType":"auto"})
}

pub fn checked(v: &Value) -> Result<Value> {
    let (Some(w), Some(h)) = (v["width"].as_u64(), v["height"].as_u64()) else {
        return Err("幅と高さは256〜1,536の整数で入力してください。");
    };
    if !(256..=1536).contains(&w) || !(256..=1536).contains(&h) {
        return Err("幅と高さは256〜1,536の整数で入力してください。");
    }
    if w * h > 1024 * 1024 {
        return Err("画像サイズは総ピクセル数1,048,576 px（1024×1024相当）以下にしてください。");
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
                | "ays"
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
    let prediction = match v.get("prediction") {
        None | Some(Value::Null) => "auto",
        Some(x) => x.as_str().ok_or("予測方式（Prediction）を確認してください。")?,
    };
    if !matches!(prediction, "auto" | "eps" | "v" | "edm_v" | "flow" | "flux_flow") {
        return Err("予測方式（Prediction）を確認してください。");
    }
    let cache = match v.get("cache") {
        None | Some(Value::Null) => "off",
        Some(x) => x.as_str().ok_or("高速化キャッシュの設定を確認してください。")?,
    };
    if !matches!(cache, "off" | "fast" | "spectrum") {
        return Err("高速化キャッシュの設定を確認してください。");
    }
    let weight_type = match v.get("weightType") {
        None | Some(Value::Null) => "auto",
        Some(x) => x.as_str().ok_or("重みの軽量化設定を確認してください。")?,
    };
    if !matches!(weight_type, "auto" | "none" | "q8_0" | "q4_0") {
        return Err("重みの軽量化設定を確認してください。");
    }
    let rng_type = match v.get("rngType") {
        None | Some(Value::Null) => "auto",
        Some(x) => x.as_str().ok_or("乱数生成器（RNG）を確認してください。")?,
    };
    if !matches!(rng_type, "auto" | "cuda" | "cpu" | "std_default") {
        return Err("乱数生成器（RNG）を確認してください。");
    }
    let flow_shift = match v.get("flowShift") {
        None | Some(Value::Null) => 0.0,
        Some(x) => x.as_f64().ok_or("Flow Shiftは0〜20の数値で入力してください。")?,
    };
    if !flow_shift.is_finite() || !(0.0..=20.0).contains(&flow_shift) {
        return Err("Flow Shiftは0〜20の数値で入力してください。");
    }
    let sampler_rng_type = match v.get("samplerRngType") {
        None | Some(Value::Null) => "auto",
        Some(x) => x.as_str().ok_or("サンプラーRNGを確認してください。")?,
    };
    if !matches!(sampler_rng_type, "auto" | "cuda" | "cpu" | "std_default") {
        return Err("サンプラーRNGを確認してください。");
    }
    let eta = match v.get("eta") {
        None | Some(Value::Null) => 0.0,
        Some(x) => x.as_f64().ok_or("ETAは0〜2の数値で入力してください。")?,
    };
    if !eta.is_finite() || !(0.0..=2.0).contains(&eta) {
        return Err("ETAは0〜2の数値で入力してください。");
    }
    let distilled_guidance = match v.get("distilledGuidance") {
        None | Some(Value::Null) => 0.0,
        Some(x) => x
            .as_f64()
            .ok_or("Distilled Guidanceは0〜15の数値で入力してください。")?,
    };
    if !distilled_guidance.is_finite() || !(0.0..=15.0).contains(&distilled_guidance) {
        return Err("Distilled Guidanceは0〜15の数値で入力してください。");
    }
    let cfg_rescale = match v.get("cfgRescale") {
        None | Some(Value::Null) => 0.0,
        Some(x) => x
            .as_f64()
            .ok_or("CFG Rescaleは0〜1の数値で入力してください。")?,
    };
    if !cfg_rescale.is_finite() || !(0.0..=1.0).contains(&cfg_rescale) {
        return Err("CFG Rescaleは0〜1の数値で入力してください。");
    }
    let ztsnr = match v.get("ztsnr") {
        None | Some(Value::Null) => "auto",
        Some(x) => x
            .as_str()
            .ok_or("Zero Terminal SNRの設定を確認してください。")?,
    };
    if !matches!(ztsnr, "auto" | "on" | "off") {
        return Err("Zero Terminal SNRの設定を確認してください。");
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
               "schedule":v["schedule"],"clipSkip":v["clipSkip"],"negative":s(v,"negative"),
               "prediction":prediction,"rngType":rng_type,"samplerRngType":sampler_rng_type,
               "flowShift":flow_shift,"eta":eta,"distilledGuidance":distilled_guidance,
               "cfgRescale":cfg_rescale,"ztsnr":ztsnr,
               "cache":cache,"weightType":weight_type}),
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
