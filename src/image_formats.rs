//! The catalog is shared by Android's picker, on-disk validation, the job
//! builder and the UI. All filenames and native option keys originate here.
use crate::tensors::Header;
use crate::{s, Result};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};

struct Part {
    role: &'static str,
    title: &'static str,
    example: &'static str,
    option: &'static str,
    missing: &'static str,
    matches: fn(&Header) -> bool,
    validate: fn(&Header) -> Result<()>,
}

struct Format {
    id: &'static str,
    name: &'static str,
    instructions: &'static str,
    parts: &'static [Part],
    prepare_job: fn(&Format, &mut Value) -> Result<()>,
    lora: bool,
    clip: bool,
    // Name only the variant actually imported and run on Android.
    verified_on: Option<&'static str>,
}

const FORMATS: &[Format] = &[
    Format {
        id: "sd15",
        name: "SD 1.5",
        instructions: "UNet・CLIP・VAEを含む単体のSafetensorsを選びます。",
        prepare_job: stable_diffusion_cpp,
        lora: true,
        clip: true,
        verified_on: Some("単体モデル"),
        parts: &[Part {
            role: "base",
            title: "単体モデル",
            example: "UNet・CLIP・VAEを含む .safetensors",
            option: "model_path",
            missing: "SD 1.5の単体モデルがありません。再登録してください。",
            matches: |h| h.has("model.diffusion_model.input_blocks.0.0.weight"),
            validate: sd15,
        }],
    },
    Format {
        id: "anima",
        name: "Anima",
        instructions: "本体・画像用Qwen3・VAEを選びます。会話用のGGUFは使えません。Aesthetic v1.1は未検証です。",
        prepare_job: stable_diffusion_cpp,
        lora: false,
        clip: false,
        verified_on: Some("Base v1.0"),
        parts: &[
            Part {
                role: "base",
                title: "Anima 本体",
                example: "anima-aesthetic-v1.1.safetensors",
                option: "diffusion_model_path",
                missing: "Anima本体がありません。3ファイルを再登録してください。",
                matches: |h| {
                    h.names()
                        .any(|k| k.ends_with("llm_adapter.blocks.0.cross_attn.q_proj.weight"))
                },
                validate: anima,
            },
            Part {
                role: "encoder",
                title: "テキストエンコーダ",
                example: "qwen_3_06b_base.safetensors",
                option: "llm_path",
                missing:
                    "画像用Qwen3テキストエンコーダがありません。3ファイルを再登録してください。",
                matches: |h| {
                    h.names().any(|k| {
                        k.ends_with("layers.0.self_attn.q_norm.weight")
                            || k.ends_with("embed_tokens.weight")
                    })
                },
                validate: encoder,
            },
            Part {
                role: "vae",
                title: "VAE",
                example: "qwen_image_vae.safetensors",
                option: "vae_path",
                missing: "Qwen Image VAEがありません。3ファイルを再登録してください。",
                matches: |h| {
                    h.names().any(|k| {
                        k.ends_with("decoder.conv1.weight") || k.ends_with("decoder.conv_in.weight")
                    })
                },
                validate: vae,
            },
        ],
    },
];

fn sd15(h: &Header) -> Result<()> {
    match h.shape("model.diffusion_model.input_blocks.0.0.weight") {
        Some([320, 4, 3, 3]) => {}
        Some([320, 9, 3, 3]) => {
            return Err(
                "SD 1.5の修復用モデルには対応していません。通常の画像生成モデルを選んでください。",
            );
        }
        _ => {
            return Err("SD 1.5のUNet入力層を確認できません。UNet・CLIP・VAEを含む単体モデルを選んでください。");
        }
    }
    if h.shape("model.diffusion_model.input_blocks.1.1.transformer_blocks.0.attn2.to_k.weight")
        != Some(&[320, 768])
    {
        return Err("SD 1.5のUNetを確認できません。SD 2系やSDXLは未対応です。");
    }
    if h.shape("cond_stage_model.transformer.text_model.embeddings.token_embedding.weight")
        != Some(&[49408, 768])
        || !(0..12).all(|i| {
            h.shape(&format!(
                "cond_stage_model.transformer.text_model.encoder.layers.{i}.layer_norm1.weight"
            )) == Some(&[768])
        })
    {
        return Err("SD 1.5用のCLIPが不足しています。CLIPを含む単体ファイルを選んでください。");
    }
    if h.shape("first_stage_model.decoder.conv_in.weight") != Some(&[512, 4, 3, 3])
        || h.shape("first_stage_model.encoder.conv_in.weight") != Some(&[128, 3, 3, 3])
        || h.shape("first_stage_model.decoder.conv_out.weight") != Some(&[3, 128, 3, 3])
    {
        return Err("SD 1.5用のVAEが不足しています。VAEを含む単体ファイルを選んでください。");
    }
    if !(0..12).all(|i| h.starts(&format!("model.diffusion_model.output_blocks.{i}.")))
        || h.shape("model.diffusion_model.out.2.weight") != Some(&[4, 320, 3, 3])
        || h.names().count() < 1000
    {
        return Err("SD 1.5の重みが不足しています。完全な単体ファイルを選んでください。");
    }
    Ok(())
}

fn has_shape(h: &Header, name: &str, shape: &[u64]) -> bool {
    h.names().any(|key| {
        (key == name
            || key
                .strip_suffix(name)
                .is_some_and(|prefix| prefix.ends_with('.')))
            && h.shape(key) == Some(shape)
    })
}
fn anima(h: &Header) -> Result<()> {
    if !has_shape(
        h,
        "llm_adapter.blocks.0.cross_attn.q_proj.weight",
        &[1024, 1024],
    ) || !has_shape(h, "x_embedder.proj.1.weight", &[2048, 68])
        || !has_shape(h, "final_layer.linear.weight", &[64, 2048])
        || !(0..28).all(|i| {
            has_shape(
                h,
                &format!("blocks.{i}.self_attn.q_proj.weight"),
                &[2048, 2048],
            )
        })
        || !(0..6).all(|i| {
            has_shape(
                h,
                &format!("llm_adapter.blocks.{i}.cross_attn.k_proj.weight"),
                &[1024, 1024],
            )
        })
        || h.names().count() < 500
    {
        return Err(
            "Anima本体の構成が一致しません。anima-aesthetic-v1.1.safetensors を確認してください。",
        );
    }
    Ok(())
}
fn encoder(h: &Header) -> Result<()> {
    if !has_shape(h, "embed_tokens.weight", &[151936, 1024])
        || !has_shape(h, "layers.0.self_attn.q_norm.weight", &[128])
        || !(0..28).all(|i| {
            has_shape(
                h,
                &format!("layers.{i}.self_attn.q_proj.weight"),
                &[2048, 1024],
            ) && has_shape(
                h,
                &format!("layers.{i}.mlp.down_proj.weight"),
                &[1024, 3072],
            )
        })
        || h.names().count() < 300
    {
        return Err("Anima用のQwen3 0.6Bエンコーダではありません。qwen_3_06b_base.safetensors を選んでください。");
    }
    Ok(())
}
fn vae(h: &Header) -> Result<()> {
    if !(has_shape(h, "decoder.conv1.weight", &[384, 16, 3, 3, 3])
        && has_shape(h, "conv2.weight", &[16, 16, 1, 1, 1])
        && has_shape(h, "decoder.head.2.weight", &[3, 96, 3, 3, 3])
        || has_shape(h, "decoder.conv_in.weight", &[384, 16, 3, 3, 3])
            && has_shape(h, "post_quant_conv.weight", &[16, 16, 1, 1, 1])
            && has_shape(h, "decoder.conv_out.weight", &[3, 96, 3, 3, 3]))
        || h.names().count() < 150
    {
        return Err(
            "VAEの構成が一致しません。Anima用の qwen_image_vae.safetensors を選んでください。",
        );
    }
    Ok(())
}

fn format(id: &str) -> Result<&'static Format> {
    FORMATS
        .iter()
        .find(|f| f.id == id)
        .ok_or("この画像生成方式には対応していません。")
}

pub fn id(model: &Value) -> &str {
    // 1.3.x and earlier used only the SD 1.5 single-file layout.
    model["imageFormat"].as_str().unwrap_or("sd15")
}

pub fn catalog() -> Value {
    Value::Array(FORMATS.iter().map(|f|json!({
        "id":f.id, "name":f.name, "instructions":f.instructions, "verifiedOn":f.verified_on,
        "clip":f.clip, "lora":f.lora,
        "parts":f.parts.iter().map(|p|json!({"role":p.role,"title":p.title,"example":p.example,
            "suffix":suffix(p.role)})).collect::<Vec<_>>()
    })).collect())
}

fn unsupported(h: &Header) -> Result<()> {
    if h.starts("conditioner.embedders.1.") || h.starts("text_encoder_2.") {
        return Err("SDXLは未対応です。SD 1.5の単体モデルかAnima本体を選んでください。");
    }
    if h.starts("double_blocks.")
        || h.starts("model.diffusion_model.double_blocks.")
        || h.starts("single_transformer_blocks.")
    {
        return Err("FLUXは未対応です。対応する画像モデルを選んでください。");
    }
    if h.names()
        .any(|k| k.contains(".lora_") || k.contains(".lora.") || k.starts_with("lora_"))
    {
        return Err("LoRAファイルです。「LoRA」から追加してください。");
    }
    Ok(())
}
fn identify(h: &Header) -> Option<(&'static Format, &'static Part)> {
    FORMATS
        .iter()
        .find_map(|f| f.parts.iter().find(|p| (p.matches)(h)).map(|p| (f, p)))
}

pub fn probe(raw: &[u8], length: Option<u64>) -> Result<Value> {
    let h = Header::parse(raw, length)?;
    unsupported(&h)?;
    if let Some((f, p)) = identify(&h) {
        (p.validate)(&h)?;
        Ok(json!({"format":f.id,"role":p.role,"size":h.size}))
    } else {
        // Manual selection never bypasses validation or requires a full copy
        // merely to find out the file is incompatible.
        let mut issues = json!({});
        for f in FORMATS {
            if let Some(base) = f.parts.iter().find(|p| p.role == "base") {
                if let Err(issue) = (base.validate)(&h) {
                    issues[f.id] = json!(issue);
                }
            }
        }
        Ok(json!({"format":"","role":"","size":h.size,"issues":issues}))
    }
}

fn suffix(role: &str) -> String {
    if role == "base" {
        ".model".into()
    } else {
        format!(".model.{role}")
    }
}
pub(crate) fn is_model_suffix(name: &str) -> bool {
    FORMATS
        .iter()
        .flat_map(|f| f.parts)
        .any(|p| suffix(p.role).strip_prefix('.') == Some(name))
}
pub fn paths(dir: &Path, model: &Value) -> Result<Vec<PathBuf>> {
    let name = s(model, "id");
    Ok(format(id(model))?
        .parts
        .iter()
        .map(|p| dir.join(format!("{name}{}", suffix(p.role))))
        .collect())
}

// The storage sheet needs only metadata, never the multi-GB payloads.
pub(crate) fn inventory(dir: &Path, model: &Value) -> Result<(u64, Vec<&'static str>)> {
    let mut used = 0u64;
    let mut problems = Vec::new();
    for (p, path) in format(id(model))?.parts.iter().zip(paths(dir, model)?) {
        let size = path
            .metadata()
            .ok()
            .filter(|m| m.is_file())
            .map(|m| m.len());
        let expected = model["files"][p.role]["size"].as_u64();
        if size.is_none() || (expected.is_some() && size != expected) {
            problems.push(p.title);
        }
        used = used.saturating_add(size.unwrap_or_default());
    }
    Ok((used, problems))
}
pub fn accepts_lora(model: &Value) -> bool {
    model["type"] != "image" || format(id(model)).is_ok_and(|f| f.lora)
}

// Validate both when installing and before writing a new generation request.
// Unrecognized headers may be assigned a format manually, but still have to
// satisfy all of its structural checks.
pub fn check(dir: &Path, model: &Value) -> Result<()> {
    let f = format(id(model))?;
    let mut total = 0u64;
    for (p, path) in f.parts.iter().zip(paths(dir, model)?) {
        if !path.is_file() {
            return Err(p.missing);
        }
        let h = Header::read(&path)?;
        unsupported(&h)?;
        if let Some((found, part)) = identify(&h) {
            if found.id != f.id || part.role != p.role {
                return Err("画像の方式またはファイルの役割が一致しません。本体・エンコーダ・VAEを確認してください。");
            }
        }
        (p.validate)(&h)?;
        if let Some(saved) = model["files"][p.role]["size"].as_u64() {
            if saved != h.size {
                return Err("登録時とファイルサイズが変わっています。再登録してください。");
            }
        }
        total = total
            .checked_add(h.size)
            .ok_or("モデルサイズが大きすぎます。")?;
    }
    if model["size"] != total {
        return Err("画像モデルの合計サイズが登録情報と一致しません。");
    }
    Ok(())
}

pub fn register(model: &mut Value, a: &Value) -> Result<()> {
    let f = format(id(a))?;
    model["imageFormat"] = json!(f.id);
    if a.get("files").is_none() && f.id == "sd15" {
        return Ok(());
    }
    let files = a["files"]
        .as_object()
        .ok_or("画像モデルに必要なファイルが未選択です。")?;
    let mut total = 0_u64;
    for p in f.parts {
        let file = files.get(p.role).ok_or(p.missing)?;
        let size = file["size"].as_u64().filter(|&n| n > 0).ok_or(p.missing)?;
        if s(file, "fileName").is_empty() {
            return Err(p.missing);
        }
        total = total
            .checked_add(size)
            .ok_or("モデルサイズが大きすぎます。")?;
        model["files"][p.role] = json!({"fileName":file["fileName"],"size":size});
    }
    if total != model["size"] || files.len() != f.parts.len() {
        return Err("ファイルの構成と合計サイズを確認してください。");
    }
    Ok(())
}

pub fn apply_settings(model: &Value, settings: &mut Value) -> Result<()> {
    if !format(id(model))?.clip {
        settings["clipSkip"] = json!(0);
    }
    Ok(())
}
pub fn bind(job: &mut Value, model: &Value) -> Result<()> {
    let f = format(id(model))?;
    if !f.lora && job["loras"].as_array().is_some_and(|a| !a.is_empty()) {
        return Err("この画像生成方式にはSD 1.5用のLoRAを適用できません。");
    }
    job["imageFormat"] = json!(f.name);
    (f.prepare_job)(f, job)
}

// Both current families use the same C API with different input bindings.
// A format can supply a different builder without changing the picker or history.
fn stable_diffusion_cpp(f: &Format, job: &mut Value) -> Result<()> {
    job["imageBackend"] = json!("stable-diffusion.cpp");
    job["imageInputs"] = Value::Array(
        f.parts
            .iter()
            .map(|p| {
                json!({
                    "option":p.option,"suffix":suffix(p.role),"title":p.title
                })
            })
            .collect(),
    );
    Ok(())
}
