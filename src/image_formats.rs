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
        instructions: "SD 1.4 / 1.5のUNet・CLIP・VAEを含む単体のSafetensorsを選びます。",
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
            matches: is_sd15,
            validate: sd15,
        }],
    },
    Format {
        id: "sd2",
        name: "SD 2.x",
        instructions: "SD 2.0 / 2.1・SD-TurboのUNet・CLIP・VAEを含む単体のSafetensorsを選びます。",
        prepare_job: stable_diffusion_cpp,
        lora: true,
        clip: true,
        verified_on: None,
        parts: &[Part {
            role: "base",
            title: "単体モデル",
            example: "v2-1_512-ema-pruned.safetensors / sd_turbo.safetensors",
            option: "model_path",
            missing: "SD 2.xの単体モデルがありません。再登録してください。",
            matches: is_sd2,
            validate: sd2,
        }],
    },
    Format {
        id: "sdxl",
        name: "SDXL",
        instructions:
            "SDXL 1.0・Turbo・SSD-1B・Vega等の単体Safetensorsを選びます。VAEと2つのCLIPを内蔵したファイルが必要です。",
        prepare_job: stable_diffusion_cpp,
        lora: true,
        clip: true,
        verified_on: None,
        parts: &[Part {
            role: "base",
            title: "単体モデル",
            example: "sd_xl_base_1.0.safetensors",
            option: "model_path",
            missing: "SDXLの単体モデルがありません。再登録してください。",
            matches: is_sdxl,
            validate: sdxl,
        }],
    },
    Format {
        id: "sd3",
        name: "SD 3",
        instructions:
            "CLIPを内蔵したSD 3 / 3.5の単体Safetensorsを選びます。テキストエンコーダが別ファイルの場合は「SD 3.5」を使います。",
        prepare_job: stable_diffusion_cpp,
        lora: true,
        clip: true,
        verified_on: None,
        parts: &[Part {
            role: "base",
            title: "単体モデル",
            example: "sd3_medium_incl_clips_t5xxlfp8.safetensors",
            option: "model_path",
            missing: "SD 3の単体モデルがありません。再登録してください。",
            matches: is_sd3_aio,
            validate: sd3_aio,
        }],
    },
    Format {
        id: "sd35",
        name: "SD 3.5",
        instructions: "SD 3 / 3.5本体とCLIP-L・CLIP-G・T5-XXLの4ファイルを選びます。",
        prepare_job: stable_diffusion_cpp,
        lora: true,
        clip: true,
        verified_on: None,
        parts: &[
            Part {
                role: "base",
                title: "SD 3.5 本体",
                example: "sd3.5_medium.safetensors / sd3.5_large.safetensors",
                option: "model_path",
                missing: "SD 3.5本体がありません。4ファイルを再登録してください。",
                matches: is_sd35_split,
                validate: sd35_base,
            },
            Part {
                role: "clipl",
                title: "CLIP-L",
                example: "clip_l.safetensors",
                option: "clip_l_path",
                missing: "CLIP-Lがありません。4ファイルを再登録してください。",
                matches: is_clip_l,
                validate: clip_l,
            },
            Part {
                role: "clipg",
                title: "CLIP-G",
                example: "clip_g.safetensors",
                option: "clip_g_path",
                missing: "CLIP-Gがありません。4ファイルを再登録してください。",
                matches: is_clip_g,
                validate: clip_g,
            },
            Part {
                role: "txxl",
                title: "T5-XXL",
                example: "t5xxl_fp8_e4m3fn.safetensors",
                option: "t5xxl_path",
                missing: "T5-XXLがありません。4ファイルを再登録してください。",
                matches: is_t5xxl,
                validate: t5xxl,
            },
        ],
    },
    Format {
        id: "flux1",
        name: "FLUX.1",
        instructions:
            "FLUX.1 dev / schnell本体とCLIP-L・T5-XXL・FLUX VAEの4ファイルを選びます。CFG 1.0推奨です。",
        prepare_job: stable_diffusion_cpp,
        lora: true,
        clip: true,
        verified_on: None,
        parts: &[
            Part {
                role: "base",
                title: "FLUX.1 本体",
                example: "flux1-schnell.safetensors / flux1-dev.safetensors",
                option: "diffusion_model_path",
                missing: "FLUX.1本体がありません。4ファイルを再登録してください。",
                matches: is_flux1,
                validate: flux1,
            },
            Part {
                role: "clipl",
                title: "CLIP-L",
                example: "clip_l.safetensors",
                option: "clip_l_path",
                missing: "CLIP-Lがありません。4ファイルを再登録してください。",
                matches: is_clip_l,
                validate: clip_l,
            },
            Part {
                role: "txxl",
                title: "T5-XXL",
                example: "t5xxl_fp8_e4m3fn.safetensors",
                option: "t5xxl_path",
                missing: "T5-XXLがありません。4ファイルを再登録してください。",
                matches: is_t5xxl,
                validate: t5xxl,
            },
            Part {
                role: "vae",
                title: "FLUX VAE",
                example: "ae.safetensors",
                option: "vae_path",
                missing: "FLUX VAEがありません。4ファイルを再登録してください。",
                matches: is_flux_vae,
                validate: flux_vae,
            },
        ],
    },
    Format {
        id: "flux2klein",
        name: "FLUX.2 Klein",
        instructions:
            "FLUX.2 Klein（4B / 9B）本体・対応する画像用Qwen3（4B / 8B）・FLUX.2 VAEを選びます。",
        prepare_job: stable_diffusion_cpp,
        lora: true,
        clip: false,
        verified_on: None,
        parts: &[
            Part {
                role: "base",
                title: "FLUX.2 Klein 本体",
                example: "flux-2-klein-4b.safetensors",
                option: "diffusion_model_path",
                missing: "FLUX.2 Klein本体がありません。3ファイルを再登録してください。",
                matches: is_flux2,
                validate: flux2_klein,
            },
            Part {
                role: "encoder",
                title: "テキストエンコーダ",
                example: "qwen_3_4b.safetensors / qwen_3_8b.safetensors",
                option: "llm_path",
                missing: "画像用Qwen3テキストエンコーダがありません。3ファイルを再登録してください。",
                matches: is_qwen3_4b_or_8b,
                validate: qwen3_4b_or_8b,
            },
            Part {
                role: "vae",
                title: "FLUX.2 VAE",
                example: "flux2_ae.safetensors",
                option: "vae_path",
                missing: "FLUX.2 VAEがありません。3ファイルを再登録してください。",
                matches: is_flux2_vae,
                validate: flux2_vae,
            },
        ],
    },
    Format {
        id: "zimage",
        name: "Z-Image",
        instructions:
            "Z-Image / Turbo本体・画像用Qwen3 4B・FLUX VAEを選びます。会話用GGUFは使えません。",
        prepare_job: stable_diffusion_cpp,
        lora: true,
        clip: false,
        verified_on: None,
        parts: &[
            Part {
                role: "base",
                title: "Z-Image 本体",
                example: "z_image_turbo_bf16.safetensors",
                option: "diffusion_model_path",
                missing: "Z-Image本体がありません。3ファイルを再登録してください。",
                matches: is_zimage,
                validate: zimage,
            },
            Part {
                role: "encoder",
                title: "テキストエンコーダ",
                example: "qwen_3_4b.safetensors",
                option: "llm_path",
                missing: "画像用Qwen3 4Bエンコーダがありません。3ファイルを再登録してください。",
                matches: is_qwen3_4b,
                validate: qwen3_4b,
            },
            Part {
                role: "vae",
                title: "FLUX VAE",
                example: "ae.safetensors",
                option: "vae_path",
                missing: "FLUX VAEがありません。3ファイルを再登録してください。",
                matches: is_flux_vae,
                validate: flux_vae,
            },
        ],
    },
    Format {
        id: "chroma",
        name: "Chroma",
        instructions: "Chroma本体・T5-XXL・FLUX VAEの3ファイルを選びます。",
        prepare_job: stable_diffusion_cpp,
        lora: true,
        clip: false,
        verified_on: None,
        parts: &[
            Part {
                role: "base",
                title: "Chroma 本体",
                example: "chroma-unlocked-v40.safetensors",
                option: "diffusion_model_path",
                missing: "Chroma本体がありません。3ファイルを再登録してください。",
                matches: is_chroma,
                validate: chroma,
            },
            Part {
                role: "txxl",
                title: "T5-XXL",
                example: "t5xxl_fp8_e4m3fn.safetensors",
                option: "t5xxl_path",
                missing: "T5-XXLがありません。3ファイルを再登録してください。",
                matches: is_t5xxl,
                validate: t5xxl,
            },
            Part {
                role: "vae",
                title: "FLUX VAE",
                example: "ae.safetensors",
                option: "vae_path",
                missing: "FLUX VAEがありません。3ファイルを再登録してください。",
                matches: is_flux_vae,
                validate: flux_vae,
            },
        ],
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
                matches: |h| has_key(h, "llm_adapter.blocks.0.cross_attn.q_proj.weight"),
                validate: anima,
            },
            Part {
                role: "encoder",
                title: "テキストエンコーダ",
                example: "qwen_3_06b_base.safetensors",
                option: "llm_path",
                missing:
                    "画像用Qwen3テキストエンコーダがありません。3ファイルを再登録してください。",
                matches: is_anima_encoder,
                validate: encoder,
            },
            Part {
                role: "vae",
                title: "VAE",
                example: "qwen_image_vae.safetensors",
                option: "vae_path",
                missing: "Qwen Image VAEがありません。3ファイルを再登録してください。",
                matches: is_qwen_image_vae,
                validate: vae,
            },
        ],
    },
    Format {
        id: "qwenimage",
        name: "Qwen-Image",
        instructions: "Qwen-Image本体・Qwen2.5-VL 7B・Qwen Image VAEの3ファイルを選びます。",
        prepare_job: stable_diffusion_cpp,
        lora: true,
        clip: false,
        verified_on: None,
        parts: &[
            Part {
                role: "base",
                title: "Qwen-Image 本体",
                example: "qwen_image_fp8_e4m3fn.safetensors",
                option: "diffusion_model_path",
                missing: "Qwen-Image本体がありません。3ファイルを再登録してください。",
                matches: is_qwen_image,
                validate: qwen_image,
            },
            Part {
                role: "encoder",
                title: "テキストエンコーダ",
                example: "qwen_2.5_vl_7b_fp8_scaled.safetensors",
                option: "llm_path",
                missing: "Qwen2.5-VL 7Bエンコーダがありません。3ファイルを再登録してください。",
                matches: is_qwen25_vl_7b,
                validate: qwen25_vl_7b,
            },
            Part {
                role: "vae",
                title: "VAE",
                example: "qwen_image_vae.safetensors",
                option: "vae_path",
                missing: "Qwen Image VAEがありません。3ファイルを再登録してください。",
                matches: is_qwen_image_vae,
                validate: vae,
            },
        ],
    },
];

fn matches_suffix(key: &str, name: &str) -> bool {
    key == name
        || key
            .strip_suffix(name)
            .is_some_and(|prefix| prefix.ends_with('.'))
}

fn has_key(h: &Header, name: &str) -> bool {
    h.names().any(|key| matches_suffix(key, name))
}

fn find_shape<'a>(h: &'a Header, name: &str) -> Option<&'a [u64]> {
    h.names()
        .find(|key| matches_suffix(key, name))
        .and_then(|key| h.shape(key))
}

fn has_shape(h: &Header, name: &str, shape: &[u64]) -> bool {
    h.names()
        .any(|key| matches_suffix(key, name) && h.shape(key) == Some(shape))
}

fn is_base_checkpoint(h: &Header) -> bool {
    h.starts("model.diffusion_model.")
        || h.starts("diffusion_model.")
        || h.starts("unet.")
        || h.starts("conditioner.embedders.1.")
        || h.starts("cond_stage_model.1.")
        || h.starts("text_encoder_2.")
        || has_key(h, "joint_blocks.0.context_block.attn.qkv.weight")
        || h.names().any(|k| {
            k.contains("joint_blocks.")
                || k.contains("double_blocks.")
                || k.contains("single_transformer_blocks.")
        })
        || has_key(h, "llm_adapter.blocks.0.cross_attn.q_proj.weight")
        || has_key(h, "cap_embedder.0.weight")
        || has_key(h, "transformer_blocks.0.img_mod.1.weight")
        || has_key(h, "double_stream_modulation_img.lin.weight")
}

// --- Family matchers ---

fn is_sdxl(h: &Header) -> bool {
    h.starts("conditioner.embedders.1.")
        || h.starts("cond_stage_model.1.")
        || h.starts("text_encoder_2.")
        || (h.has("model.diffusion_model.input_blocks.0.0.weight")
            && h.has("model.diffusion_model.label_emb.0.0.weight"))
}

fn is_sd2(h: &Header) -> bool {
    !is_sdxl(h)
        && h.has("model.diffusion_model.input_blocks.0.0.weight")
        && (h.shape("model.diffusion_model.input_blocks.1.1.transformer_blocks.0.attn2.to_k.weight")
            == Some(&[320, 1024])
            || h.shape("cond_stage_model.model.token_embedding.weight") == Some(&[49408, 1024])
            || h.shape("cond_stage_model.transformer.text_model.embeddings.token_embedding.weight")
                == Some(&[49408, 1024]))
}

fn is_sd15(h: &Header) -> bool {
    !is_sdxl(h) && !is_sd2(h) && h.has("model.diffusion_model.input_blocks.0.0.weight")
}

fn has_sd3_joint_blocks(h: &Header) -> bool {
    h.names().any(|k| k.contains("joint_blocks."))
}

fn is_sd3_aio(h: &Header) -> bool {
    has_sd3_joint_blocks(h)
        && (h.starts("text_encoders.clip_l.") || h.starts("text_encoders.clip_g."))
}

fn is_sd35_split(h: &Header) -> bool {
    has_sd3_joint_blocks(h) && !is_sd3_aio(h)
}

fn is_flux2(h: &Header) -> bool {
    has_key(h, "double_stream_modulation_img.lin.weight")
}

fn is_chroma(h: &Header) -> bool {
    !is_flux2(h)
        && h.names().any(|k| k.contains("double_blocks."))
        && has_key(h, "distilled_guidance_layer.in_proj.weight")
}

fn is_flux1(h: &Header) -> bool {
    !is_flux2(h)
        && !is_chroma(h)
        && h.names()
            .any(|k| k.contains("double_blocks.") || k.contains("single_transformer_blocks."))
}

fn is_zimage(h: &Header) -> bool {
    has_key(h, "cap_embedder.0.weight") && has_key(h, "x_pad_token")
}

fn is_qwen_image(h: &Header) -> bool {
    has_key(h, "transformer_blocks.0.img_mod.1.weight")
        && !has_key(h, "txt_in.text_norm.weight")
        && !has_key(h, "addition_t_embedding.weight")
        && !matches!(find_shape(h, "img_in.weight"), Some([_, 128]))
}

// --- Auxiliary component matchers ---

fn is_clip_l(h: &Header) -> bool {
    !is_base_checkpoint(h) && has_shape(h, "token_embedding.weight", &[49408, 768])
}

fn is_clip_g(h: &Header) -> bool {
    !is_base_checkpoint(h) && has_shape(h, "token_embedding.weight", &[49408, 1280])
}

fn is_t5xxl(h: &Header) -> bool {
    !is_base_checkpoint(h) && has_key(h, "encoder.block.0.layer.0.SelfAttention.q.weight")
}

fn is_qwen3_4b(h: &Header) -> bool {
    !is_base_checkpoint(h)
        && has_shape(h, "embed_tokens.weight", &[151936, 2560])
        && has_key(h, "layers.0.self_attn.q_norm.weight")
}

fn is_qwen3_8b(h: &Header) -> bool {
    !is_base_checkpoint(h)
        && has_shape(h, "embed_tokens.weight", &[151936, 4096])
        && has_key(h, "layers.0.self_attn.q_norm.weight")
}

fn is_qwen3_4b_or_8b(h: &Header) -> bool {
    is_qwen3_4b(h) || is_qwen3_8b(h)
}

fn is_qwen25_vl_7b(h: &Header) -> bool {
    !is_base_checkpoint(h) && has_shape(h, "embed_tokens.weight", &[152064, 3584])
}

fn is_anima_encoder(h: &Header) -> bool {
    !is_base_checkpoint(h)
        && !is_qwen3_4b(h)
        && !is_qwen3_8b(h)
        && !is_qwen25_vl_7b(h)
        && (has_key(h, "layers.0.self_attn.q_norm.weight") || has_key(h, "embed_tokens.weight"))
}

fn is_flux_vae(h: &Header) -> bool {
    !is_base_checkpoint(h) && has_shape(h, "decoder.conv_in.weight", &[512, 16, 3, 3])
}

fn is_flux2_vae(h: &Header) -> bool {
    !is_base_checkpoint(h)
        && matches!(
            find_shape(h, "decoder.conv_in.weight"),
            Some([c4, 32, 3, 3]) if *c4 > 0 && c4 % 4 == 0
        )
}

fn is_qwen_image_vae(h: &Header) -> bool {
    !is_base_checkpoint(h)
        && !is_flux_vae(h)
        && !is_flux2_vae(h)
        && (has_key(h, "decoder.conv1.weight") || has_key(h, "decoder.conv_in.weight"))
}

// --- Shared structural checks ---

fn has_sd_vae_4ch(h: &Header) -> bool {
    h.shape("first_stage_model.decoder.conv_in.weight") == Some(&[512, 4, 3, 3])
        && h.shape("first_stage_model.encoder.conv_in.weight") == Some(&[128, 3, 3, 3])
        && h.shape("first_stage_model.decoder.conv_out.weight") == Some(&[3, 128, 3, 3])
}

fn has_sd_vae_16ch(h: &Header) -> bool {
    h.shape("first_stage_model.decoder.conv_in.weight") == Some(&[512, 16, 3, 3])
        && h.shape("first_stage_model.decoder.conv_out.weight") == Some(&[3, 128, 3, 3])
}

fn has_hf_clip(h: &Header, prefix: &str, dim: u64, layers: usize) -> bool {
    h.shape(&format!(
        "{prefix}embeddings.token_embedding.weight"
    )) == Some(&[49408, dim])
        && (0..layers).all(|i| {
            h.shape(&format!("{prefix}encoder.layers.{i}.layer_norm1.weight")) == Some(&[dim])
        })
}

fn has_open_clip(h: &Header, prefix: &str, dim: u64, layers: usize) -> bool {
    h.shape(&format!("{prefix}token_embedding.weight")) == Some(&[49408, dim])
        && (0..layers).all(|i| {
            h.shape(&format!("{prefix}transformer.resblocks.{i}.ln_1.weight")) == Some(&[dim])
        })
}

fn check_mmdit(h: &Header) -> Result<()> {
    let hidden = match find_shape(h, "x_embedder.proj.weight") {
        Some(&[hidden, 16, 2, 2]) if hidden >= 1024 => hidden,
        _ => return Err("SD 3 / 3.5のMMDiT入力層を確認できません。"),
    };
    if !has_shape(h, "y_embedder.mlp.0.weight", &[hidden, 2048])
        || !has_shape(h, "context_embedder.weight", &[hidden, 4096])
        || !has_shape(h, "final_layer.linear.weight", &[64, hidden])
    {
        return Err("SD 3 / 3.5のMMDiT構成が一致しません。");
    }
    if !(0..24).all(|i| {
        let needle = format!("joint_blocks.{i}.");
        h.names().any(|k| k.contains(&needle))
    }) {
        return Err("SD 3 / 3.5のMMDiTブロックが不足しています。完全なファイルを選んでください。");
    }
    if !has_sd_vae_16ch(h) {
        return Err("SD 3 / 3.5用のVAEが不足しています。VAEを含むファイルを選んでください。");
    }
    Ok(())
}

// --- Format validators ---

fn sd15(h: &Header) -> Result<()> {
    match h.shape("model.diffusion_model.input_blocks.0.0.weight") {
        Some([320, 4, 3, 3]) => {}
        Some([320, 9, 3, 3]) => {
            return Err(
                "SD 1.5の修復用モデルには対応していません。通常の画像生成モデルを選んでください。",
            );
        }
        Some([320, 8, 3, 3]) => {
            return Err(
                "SD 1.5の編集用モデル（Instruct-Pix2Pix）には対応していません。通常の画像生成モデルを選んでください。",
            );
        }
        _ => {
            return Err("SD 1.5のUNet入力層を確認できません。UNet・CLIP・VAEを含む単体モデルを選んでください。");
        }
    }
    if h.shape("model.diffusion_model.input_blocks.1.1.transformer_blocks.0.attn2.to_k.weight")
        != Some(&[320, 768])
    {
        return Err("SD 1.5のUNetを確認できません。SD 2.xやSDXLは対応する方式を選んでください。");
    }
    if !has_hf_clip(h, "cond_stage_model.transformer.text_model.", 768, 12) {
        return Err("SD 1.5用のCLIPが不足しています。CLIPを含む単体ファイルを選んでください。");
    }
    if !has_sd_vae_4ch(h) {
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

fn sd2(h: &Header) -> Result<()> {
    match h.shape("model.diffusion_model.input_blocks.0.0.weight") {
        Some([320, 4, 3, 3]) => {}
        Some([320, 9, 3, 3]) => {
            return Err(
                "SD 2.xの修復用モデルには対応していません。通常の画像生成モデルを選んでください。",
            );
        }
        _ => {
            return Err("SD 2.xのUNet入力層を確認できません。UNet・CLIP・VAEを含む単体モデルを選んでください。");
        }
    }
    if h.shape("model.diffusion_model.input_blocks.1.1.transformer_blocks.0.attn2.to_k.weight")
        != Some(&[320, 1024])
    {
        return Err("SD 2.xのUNet（1024次元）を確認できません。SD 2.0 / 2.1・SD-Turboの単体モデルを選んでください。");
    }
    let has_te = has_open_clip(h, "cond_stage_model.model.", 1024, 23)
        || has_hf_clip(h, "cond_stage_model.transformer.text_model.", 1024, 23);
    if !has_te {
        return Err("SD 2.x用のOpenCLIPが不足しています。CLIPを含む単体ファイルを選んでください。");
    }
    if !has_sd_vae_4ch(h) {
        return Err("SD 2.x用のVAEが不足しています。VAEを含む単体ファイルを選んでください。");
    }
    if !(0..12).all(|i| h.starts(&format!("model.diffusion_model.output_blocks.{i}.")))
        || h.shape("model.diffusion_model.out.2.weight") != Some(&[4, 320, 3, 3])
        || h.names().count() < 1000
    {
        return Err("SD 2.xの重みが不足しています。完全な単体ファイルを選んでください。");
    }
    Ok(())
}

fn sdxl(h: &Header) -> Result<()> {
    match h.shape("model.diffusion_model.input_blocks.0.0.weight") {
        Some([320, 4, 3, 3]) => {}
        Some([320, 9, 3, 3]) => {
            return Err(
                "SDXLの修復用モデルには対応していません。通常の画像生成モデルを選んでください。",
            );
        }
        Some([320, 8, 3, 3]) => {
            return Err(
                "SDXLの編集用モデル（Instruct-Pix2Pix）には対応していません。通常の画像生成モデルを選んでください。",
            );
        }
        _ => {
            return Err("SDXLのUNet入力層を確認できません。UNet・CLIP・VAEを含む単体モデルを選んでください。");
        }
    }
    match h.shape("model.diffusion_model.label_emb.0.0.weight") {
        Some([1280, 2816]) => {}
        Some([1280, 2560]) => {
            return Err("SDXL Refiner単体では生成できません。SDXL Base系の単体モデルを選んでください。");
        }
        _ => {
            return Err("SDXLのUNet構成を確認できません。SDXL単体モデルを選んでください。");
        }
    }
    let has_ctx_2048 = h.names().any(|k| {
        k.starts_with("model.diffusion_model.")
            && k.ends_with("attn2.to_k.weight")
            && matches!(h.shape(k), Some([_, 2048]))
    });
    if !has_ctx_2048 {
        return Err("SDXLのUNet（2048次元）を確認できません。SDXL単体モデルを選んでください。");
    }
    let has_clip_l =
        has_hf_clip(h, "conditioner.embedders.0.transformer.text_model.", 768, 12)
            || has_hf_clip(h, "cond_stage_model.transformer.text_model.", 768, 12);
    let has_clip_g = has_open_clip(h, "conditioner.embedders.1.model.", 1280, 31)
        || has_hf_clip(
            h,
            "conditioner.embedders.1.transformer.text_model.",
            1280,
            31,
        )
        || has_open_clip(h, "cond_stage_model.1.model.", 1280, 31)
        || has_hf_clip(h, "cond_stage_model.1.transformer.text_model.", 1280, 31);
    if !has_clip_l || !has_clip_g {
        return Err("SDXL用のCLIP（CLIP-L / CLIP-G）が不足しています。CLIPを含む単体ファイルを選んでください。");
    }
    if !has_sd_vae_4ch(h) {
        return Err("SDXL用のVAEが不足しています。VAEを含む単体ファイルを選んでください。");
    }
    if !(0..9).all(|i| h.starts(&format!("model.diffusion_model.output_blocks.{i}.")))
        || h.shape("model.diffusion_model.out.2.weight") != Some(&[4, 320, 3, 3])
        || h.names().count() < 1000
    {
        return Err("SDXLの重みが不足しています。完全な単体ファイルを選んでください。");
    }
    Ok(())
}

fn sd3_aio(h: &Header) -> Result<()> {
    check_mmdit(h)?;
    let has_l = has_hf_clip(h, "text_encoders.clip_l.transformer.text_model.", 768, 12);
    let has_g = has_hf_clip(h, "text_encoders.clip_g.transformer.text_model.", 1280, 31)
        || has_open_clip(h, "text_encoders.clip_g.model.", 1280, 31);
    if !has_l || !has_g {
        return Err("SD 3単体モデルにCLIP-L / CLIP-Gが含まれていません。分割構成の場合は「SD 3.5」を選んでください。");
    }
    if h.names().count() < 500 {
        return Err("SD 3単体モデルの重みが不足しています。完全なファイルを選んでください。");
    }
    Ok(())
}

fn sd35_base(h: &Header) -> Result<()> {
    if is_sd3_aio(h) {
        return Err("CLIPを内蔵したSD 3単体モデルです。「SD 3」を選んでください。");
    }
    check_mmdit(h)?;
    if h.names().count() < 350 {
        return Err("SD 3.5本体の重みが不足しています。完全なファイルを選んでください。");
    }
    Ok(())
}

fn clip_l(h: &Header) -> Result<()> {
    if !has_shape(h, "token_embedding.weight", &[49408, 768])
        || !(0..12).all(|i| has_shape(h, &format!("encoder.layers.{i}.layer_norm1.weight"), &[768]))
        || h.names().count() < 150
    {
        return Err("CLIP-Lの構成が一致しません。clip_l.safetensors を選んでください。");
    }
    Ok(())
}

fn clip_g(h: &Header) -> Result<()> {
    let hf = (0..31).all(|i| {
        has_shape(
            h,
            &format!("encoder.layers.{i}.layer_norm1.weight"),
            &[1280],
        )
    });
    let open = (0..31).all(|i| has_shape(h, &format!("resblocks.{i}.ln_1.weight"), &[1280]));
    if !has_shape(h, "token_embedding.weight", &[49408, 1280])
        || (!hf && !open)
        || h.names().count() < 300
    {
        return Err("CLIP-Gの構成が一致しません。clip_g.safetensors を選んでください。");
    }
    Ok(())
}

fn t5xxl(h: &Header) -> Result<()> {
    let embed = has_shape(h, "shared.weight", &[32128, 4096])
        || has_shape(h, "encoder.embed_tokens.weight", &[32128, 4096]);
    if !embed
        || !(0..24).all(|i| {
            has_shape(
                h,
                &format!("encoder.block.{i}.layer.0.SelfAttention.q.weight"),
                &[4096, 4096],
            )
        })
        || !has_shape(
            h,
            "encoder.block.0.layer.1.DenseReluDense.wi_0.weight",
            &[10240, 4096],
        )
        || h.names().count() < 200
    {
        return Err("T5-XXLの構成が一致しません。t5xxl_fp8_e4m3fn.safetensors 等を選んでください。");
    }
    Ok(())
}

fn flux1(h: &Header) -> Result<()> {
    if has_key(h, "double_blocks.0.img_mlp.gate_proj.weight") {
        return Err("Ovis-Imageは未対応です。FLUX.1 dev / schnell本体を選んでください。");
    }
    if matches!(
        find_shape(h, "txt_in.weight").or_else(|| find_shape(h, "context_embedder.weight")),
        Some([_, 3584])
    ) {
        return Err("LongCat-Imageは未対応です。FLUX.1 dev / schnell本体を選んでください。");
    }
    let img_in = find_shape(h, "img_in.weight").or_else(|| find_shape(h, "x_embedder.weight"));
    match img_in {
        Some([3072, 64]) => {}
        Some([_, 384]) => {
            return Err("FLUX Fill（修復用）には対応していません。FLUX.1 dev / schnell本体を選んでください。");
        }
        Some([_, 128]) => {
            return Err("FLUX Controlモデルには対応していません。FLUX.1 dev / schnell本体を選んでください。");
        }
        Some([_, 196]) => {
            return Err("Flex.2には対応していません。FLUX.1 dev / schnell本体を選んでください。");
        }
        _ => {
            return Err("FLUX.1本体の入力層を確認できません。flux1-schnell.safetensors 等を選んでください。");
        }
    }
    let txt_ok = has_shape(h, "txt_in.weight", &[3072, 4096])
        || has_shape(h, "context_embedder.weight", &[3072, 4096]);
    let vec_ok = has_shape(h, "vector_in.in_layer.weight", &[3072, 768])
        || has_shape(
            h,
            "time_text_embed.text_embedder.linear_1.weight",
            &[3072, 768],
        );
    let out_ok = has_shape(h, "final_layer.linear.weight", &[64, 3072])
        || has_shape(h, "proj_out.weight", &[64, 3072]);
    let bfl = (0..19).all(|i| {
        has_shape(
            h,
            &format!("double_blocks.{i}.img_attn.qkv.weight"),
            &[9216, 3072],
        )
    }) && (0..38).all(|i| {
        has_shape(
            h,
            &format!("single_blocks.{i}.linear1.weight"),
            &[21504, 3072],
        )
    });
    let diffusers = (0..19).all(|i| {
        has_shape(
            h,
            &format!("transformer_blocks.{i}.attn.to_q.weight"),
            &[3072, 3072],
        )
    }) && (0..38).all(|i| {
        has_shape(
            h,
            &format!("single_transformer_blocks.{i}.attn.to_q.weight"),
            &[3072, 3072],
        )
    });
    if !txt_ok || !vec_ok || !out_ok || (!bfl && !diffusers) || h.names().count() < 400 {
        return Err("FLUX.1本体の構成が一致しません。flux1-dev / flux1-schnell の完全なファイルを選んでください。");
    }
    Ok(())
}

fn flux2_klein(h: &Header) -> Result<()> {
    if has_key(h, "single_blocks.47.linear1.weight") {
        return Err("FLUX.2 dev（Mistral 24B構成）は未対応です。FLUX.2 Klein（4B / 9B）を選んでください。");
    }
    if !has_key(h, "double_stream_modulation_img.lin.weight") {
        return Err("FLUX.2 Klein本体の構成が一致しません。flux-2-klein-4b.safetensors 等を選んでください。");
    }
    let (hidden, txt_dim, double_n, single_n) = match find_shape(h, "img_in.weight") {
        Some([3072, 128]) => (3072u64, 7680u64, 5usize, 20usize),
        Some([4096, 128]) => (4096u64, 12288u64, 8usize, 24usize),
        _ => {
            return Err("FLUX.2 Klein本体の構成が一致しません。4Bまたは9Bの本体を選んでください。");
        }
    };
    if !has_shape(h, "txt_in.weight", &[hidden, txt_dim])
        || !has_shape(h, "final_layer.linear.weight", &[128, hidden])
        || !(0..double_n).all(|i| {
            let needle = format!("double_blocks.{i}.");
            h.names().any(|k| k.contains(&needle))
        })
        || !(0..single_n).all(|i| {
            let needle = format!("single_blocks.{i}.");
            h.names().any(|k| k.contains(&needle))
        })
        || h.names().count() < 200
    {
        return Err("FLUX.2 Klein本体の重みが不足しています。完全なファイルを選んでください。");
    }
    Ok(())
}

fn zimage(h: &Header) -> Result<()> {
    if has_key(h, "local_decoder.out_conv.weight") {
        return Err("Z-Image L2Pは未対応です。通常のZ-Image / Z-Image-Turbo本体を選んでください。");
    }
    let x_ok = has_shape(h, "x_embedder.weight", &[3840, 64])
        || has_shape(h, "all_x_embedder.2-1.weight", &[3840, 64]);
    let out_ok = has_shape(h, "final_layer.linear.weight", &[64, 3840])
        || has_shape(h, "all_final_layer.2-1.linear.weight", &[64, 3840]);
    let blocks_ok = (0..30).all(|i| {
        has_shape(h, &format!("layers.{i}.attention.q_norm.weight"), &[128])
            || has_shape(h, &format!("layers.{i}.attention.norm_q.weight"), &[128])
    });
    if !x_ok
        || !out_ok
        || !has_key(h, "x_pad_token")
        || !has_shape(h, "cap_embedder.1.weight", &[3840, 2560])
        || !blocks_ok
        || h.names().count() < 300
    {
        return Err("Z-Image本体の構成が一致しません。z_image_turbo_bf16.safetensors 等を選んでください。");
    }
    Ok(())
}

fn chroma(h: &Header) -> Result<()> {
    if has_key(h, "nerf_final_layer_conv.weight")
        || h.names().any(|k| k.contains("nerf_final_layer_conv."))
    {
        return Err("Chroma Radianceは未対応です。通常のChroma本体を選んでください。");
    }
    if !has_key(h, "distilled_guidance_layer.in_proj.weight")
        || !has_shape(h, "img_in.weight", &[3072, 64])
        || !has_shape(h, "txt_in.weight", &[3072, 4096])
        || !has_shape(h, "final_layer.linear.weight", &[64, 3072])
        || !(0..19).all(|i| {
            has_shape(
                h,
                &format!("double_blocks.{i}.img_attn.qkv.weight"),
                &[9216, 3072],
            )
        })
        || !(0..38).all(|i| {
            has_shape(
                h,
                &format!("single_blocks.{i}.linear1.weight"),
                &[21504, 3072],
            )
        })
        || h.names().count() < 400
    {
        return Err("Chroma本体の構成が一致しません。chroma-unlocked 等の完全な本体を選んでください。");
    }
    Ok(())
}

fn qwen_image(h: &Header) -> Result<()> {
    if !has_shape(h, "img_in.weight", &[3072, 64])
        || !has_shape(h, "txt_in.weight", &[3072, 3584])
        || !has_shape(h, "proj_out.weight", &[64, 3072])
        || !(0..60).all(|i| has_key(h, &format!("transformer_blocks.{i}.img_mod.1.weight")))
        || h.names().count() < 500
    {
        return Err("Qwen-Image本体の構成が一致しません。qwen_image_fp8_e4m3fn.safetensors 等を選んでください。");
    }
    Ok(())
}

fn qwen3_4b(h: &Header) -> Result<()> {
    if !has_shape(h, "embed_tokens.weight", &[151936, 2560])
        || !has_shape(h, "layers.0.self_attn.q_norm.weight", &[128])
        || !(0..36).all(|i| {
            has_shape(
                h,
                &format!("layers.{i}.self_attn.q_proj.weight"),
                &[4096, 2560],
            ) && has_shape(
                h,
                &format!("layers.{i}.mlp.down_proj.weight"),
                &[2560, 9728],
            )
        })
        || h.names().count() < 350
    {
        return Err("画像用Qwen3 4Bエンコーダではありません。qwen_3_4b.safetensors を選んでください。");
    }
    Ok(())
}

fn qwen3_8b(h: &Header) -> Result<()> {
    if !has_shape(h, "embed_tokens.weight", &[151936, 4096])
        || !has_shape(h, "layers.0.self_attn.q_norm.weight", &[128])
        || !(0..36).all(|i| {
            has_shape(
                h,
                &format!("layers.{i}.self_attn.q_proj.weight"),
                &[4096, 4096],
            ) && has_shape(
                h,
                &format!("layers.{i}.mlp.down_proj.weight"),
                &[4096, 12288],
            )
        })
        || h.names().count() < 350
    {
        return Err("画像用Qwen3 8Bエンコーダではありません。qwen_3_8b.safetensors を選んでください。");
    }
    Ok(())
}

fn qwen3_4b_or_8b(h: &Header) -> Result<()> {
    if is_qwen3_8b(h) {
        qwen3_8b(h)
    } else if is_qwen3_4b(h) {
        qwen3_4b(h)
    } else {
        Err("FLUX.2 Klein用のQwen3 4B / 8Bエンコーダではありません。qwen_3_4b.safetensors または qwen_3_8b.safetensors を選んでください。")
    }
}

fn qwen25_vl_7b(h: &Header) -> Result<()> {
    if !has_shape(h, "embed_tokens.weight", &[152064, 3584])
        || !(0..28).all(|i| {
            has_shape(
                h,
                &format!("layers.{i}.self_attn.q_proj.weight"),
                &[3584, 3584],
            ) && has_shape(
                h,
                &format!("layers.{i}.mlp.down_proj.weight"),
                &[3584, 18944],
            )
        })
        || h.names().count() < 300
    {
        return Err("Qwen-Image用のQwen2.5-VL 7Bエンコーダではありません。qwen_2.5_vl_7b_fp8_scaled.safetensors 等を選んでください。");
    }
    Ok(())
}

fn flux_vae(h: &Header) -> Result<()> {
    if !has_shape(h, "decoder.conv_in.weight", &[512, 16, 3, 3])
        || !has_shape(h, "decoder.conv_out.weight", &[3, 128, 3, 3])
        || !has_shape(h, "encoder.conv_in.weight", &[128, 3, 3, 3])
        || h.names().count() < 150
    {
        return Err("FLUX VAEの構成が一致しません。ae.safetensors を選んでください。");
    }
    Ok(())
}

fn flux2_vae(h: &Header) -> Result<()> {
    let ch = match find_shape(h, "decoder.conv_in.weight") {
        Some(&[c4, 32, 3, 3]) if c4 > 0 && c4 % 4 == 0 => c4 / 4,
        _ => return Err("FLUX.2 VAEの構成が一致しません。flux2_ae.safetensors を選んでください。"),
    };
    if !has_shape(h, "decoder.conv_out.weight", &[3, ch, 3, 3])
        || !has_shape(h, "post_quant_conv.weight", &[32, 32, 1, 1])
        || h.names().count() < 100
    {
        return Err("FLUX.2 VAEの構成が一致しません。flux2_ae.safetensors を選んでください。");
    }
    Ok(())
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
            "VAEの構成が一致しません。Qwen Image VAE（qwen_image_vae.safetensors）を選んでください。",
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
    if h.names()
        .any(|k| k.contains(".lora_") || k.contains(".lora.") || k.starts_with("lora_"))
    {
        return Err("LoRAファイルです。「LoRA」から追加してください。");
    }
    if has_key(h, "input_blocks.8.0.time_mixer.mix_factor")
        || has_key(h, "blocks.0.cross_attn.norm_k.weight")
        || has_key(
            h,
            "txt_in.individual_token_refiner.blocks.0.adaLN_modulation.1.weight",
        )
        || has_key(h, "audio_patchify_proj.weight")
        || has_key(h, "patch_embedder.weight")
    {
        return Err("動画生成モデルには対応していません。画像生成モデルを選んでください。");
    }
    Ok(())
}

fn identify_all(h: &Header) -> Vec<(&'static Format, &'static Part)> {
    let mut found = Vec::new();
    for f in FORMATS {
        for p in f.parts {
            if (p.matches)(h) {
                found.push((f, p));
            }
        }
    }
    found
}

pub fn probe(raw: &[u8], length: Option<u64>) -> Result<Value> {
    let h = Header::parse(raw, length)?;
    unsupported(&h)?;
    let candidates = identify_all(&h);
    if !candidates.is_empty() {
        let mut valid = Vec::new();
        let mut first_err = None;
        for (f, p) in candidates {
            match (p.validate)(&h) {
                Ok(()) => valid.push((f, p)),
                Err(e) if first_err.is_none() => first_err = Some(e),
                Err(_) => {}
            }
        }
        if valid.is_empty() {
            return Err(first_err.unwrap());
        }
        let (first_f, first_p) = valid[0];
        let matches: Vec<Value> = valid
            .iter()
            .map(|(f, p)| json!({"format": f.id, "role": p.role}))
            .collect();
        Ok(json!({
            "format": first_f.id,
            "role": first_p.role,
            "matches": matches,
            "size": h.size
        }))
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
        Ok(json!({"format":"","role":"","matches":[],"size":h.size,"issues":issues}))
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
        let candidates = identify_all(&h);
        if !candidates.is_empty()
            && !candidates
                .iter()
                .any(|(found, part)| found.id == f.id && part.role == p.role)
        {
            return Err("画像の方式またはファイルの役割が一致しません。本体・エンコーダ・VAEを確認してください。");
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
        return Err("この画像生成方式にはLoRAを適用できません。");
    }
    job["imageFormat"] = json!(f.name);
    (f.prepare_job)(f, job)
}

// All current families use the same C API with different input bindings.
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
