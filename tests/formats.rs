use nagi::{execute, image_formats};
use serde_json::{json, Value};
use std::{
    fs::{self, File},
    io::Write,
    path::{Path, PathBuf},
};

const ID: &str = "37764a75-c32a-49c0-8cb3-b87abc25e9fa";
const E: &str = "37764a75-c32a-49c0-8cb3-b87abc25e9fb";
const SD: &str = "model.diffusion_model.input_blocks.0.0.weight";
fn header(entries: &[(&str, &[u64])], filler: usize) -> (Vec<u8>, u64) {
    let mut offset = 0;
    let mut data = json!({"__metadata__":{"hint":"no filenames are used"}});
    let mut tensor = |name: &str, dimensions: &[u64]| {
        let length = dimensions.iter().product::<u64>() * 2;
        data[name] =
            json!({"dtype":"F16","shape":dimensions,"data_offsets":[offset,offset+length]});
        offset += length;
    };
    for (key, dims) in entries {
        tensor(key, dims);
    }
    // Generate intermediate blocks as well as the first and last anchors.
    match entries[0].0 {
        SD if entries.len() > 1 => {
            for i in 0..11 {
                tensor(&format!("cond_stage_model.transformer.text_model.encoder.layers.{i}.layer_norm1.weight"), &[768]);
                tensor(
                    &format!("model.diffusion_model.output_blocks.{i}.0.in_layers.0.weight"),
                    &[320],
                );
            }
        }
        "llm_adapter.blocks.0.cross_attn.q_proj.weight" => {
            for i in 0..27 {
                tensor(
                    &format!("blocks.{i}.self_attn.q_proj.weight"),
                    &[2048, 2048],
                );
            }
            for i in 0..5 {
                tensor(
                    &format!("llm_adapter.blocks.{i}.cross_attn.k_proj.weight"),
                    &[1024, 1024],
                );
            }
        }
        "model.embed_tokens.weight" if entries.len() > 1 => {
            for i in 0..27 {
                tensor(
                    &format!("model.layers.{i}.self_attn.q_proj.weight"),
                    &[2048, 1024],
                );
                tensor(
                    &format!("model.layers.{i}.mlp.down_proj.weight"),
                    &[1024, 3072],
                );
            }
        }
        _ => {}
    }
    for i in 0..filler {
        tensor(&format!("extra.{i}.weight"), &[1]);
    }
    let mut raw = serde_json::to_vec(&data).unwrap();
    raw.resize(raw.len().next_multiple_of(8), b' ');
    let size = 8 + raw.len() as u64 + offset;
    (raw, size)
}
fn fixture(which: &str) -> (Vec<u8>, u64) {
    match which {
        "sd15" => header(
            &[
                (SD, &[320, 4, 3, 3]),
                (
                    "model.diffusion_model.input_blocks.1.1.transformer_blocks.0.attn2.to_k.weight",
                    &[320, 768],
                ),
                (
                    "model.diffusion_model.output_blocks.11.0.in_layers.2.weight",
                    &[320, 640, 3, 3],
                ),
                ("model.diffusion_model.out.2.weight", &[4, 320, 3, 3]),
                (
                    "cond_stage_model.transformer.text_model.embeddings.token_embedding.weight",
                    &[49408, 768],
                ),
                (
                    "cond_stage_model.transformer.text_model.encoder.layers.11.layer_norm1.weight",
                    &[768],
                ),
                ("first_stage_model.decoder.conv_in.weight", &[512, 4, 3, 3]),
                ("first_stage_model.encoder.conv_in.weight", &[128, 3, 3, 3]),
                ("first_stage_model.decoder.conv_out.weight", &[3, 128, 3, 3]),
            ],
            1000,
        ),
        "base" => header(
            &[
                (
                    "llm_adapter.blocks.0.cross_attn.q_proj.weight",
                    &[1024, 1024],
                ),
                ("x_embedder.proj.1.weight", &[2048, 68]),
                ("blocks.27.self_attn.q_proj.weight", &[2048, 2048]),
                (
                    "llm_adapter.blocks.5.cross_attn.k_proj.weight",
                    &[1024, 1024],
                ),
                ("final_layer.linear.weight", &[64, 2048]),
            ],
            500,
        ),
        "encoder" => header(
            &[
                ("model.embed_tokens.weight", &[151936, 1024]),
                ("model.layers.0.self_attn.q_norm.weight", &[128]),
                ("model.layers.27.self_attn.q_proj.weight", &[2048, 1024]),
                ("model.layers.27.mlp.down_proj.weight", &[1024, 3072]),
            ],
            300,
        ),
        "vae" => header(
            &[
                ("decoder.conv1.weight", &[384, 16, 3, 3, 3]),
                ("conv2.weight", &[16, 16, 1, 1, 1]),
                ("decoder.head.2.weight", &[3, 96, 3, 3, 3]),
            ],
            150,
        ),
        _ => unreachable!(),
    }
}
fn fake(path: &Path, which: &str) -> u64 {
    let (bytes, size) = fixture(which);
    let mut f = File::create(path).unwrap();
    f.write_all(&(bytes.len() as u64).to_le_bytes()).unwrap();
    f.write_all(&bytes).unwrap();
    f.set_len(size).unwrap();
    size
}
#[test]
fn picker_storage_and_generation_agree_for_each_format() {
    use std::collections::HashSet;

    let catalog = image_formats::catalog();
    let mut ids = HashSet::new();
    for format in catalog.as_array().unwrap() {
        let id = format["id"].as_str().unwrap();
        assert!(
            !id.is_empty() && ids.insert(id),
            "duplicate or empty format {id}"
        );
        let guide = &format["guide"];
        let smin = guide["stepsMin"].as_u64().unwrap();
        let srec = guide["steps"].as_u64().unwrap();
        let smax = guide["stepsMax"].as_u64().unwrap();
        assert!(1 <= smin && smin <= srec && srec <= smax && smax <= 100, "invalid step guide for {id}");
        let presets = guide["presets"].as_array().unwrap();
        assert_eq!(presets.len(), 3, "expected 3 step presets for {id}");
        for p in presets {
            let n = p.as_u64().unwrap();
            assert!((1..=100).contains(&n), "invalid step preset {n} for {id}");
        }
        let cmin = guide["cfgMin"].as_f64().unwrap();
        let crec = guide["cfg"].as_f64().unwrap();
        let cmax = guide["cfgMax"].as_f64().unwrap();
        assert!(1.0 <= cmin && cmin <= crec && crec <= cmax && cmax <= 15.0, "invalid cfg guide for {id}");
        assert!(!guide["note"].as_str().unwrap().is_empty(), "missing note for {id}");
        let parts = format["parts"].as_array().unwrap();
        let req_parts: Vec<_> = parts
            .iter()
            .filter(|p| !p["optional"].as_bool().unwrap_or(false))
            .collect();
        let minimal = json!({"id": ID, "imageFormat": id});
        let min_paths = image_formats::paths(Path::new("models"), &minimal).unwrap();
        let mut min_job = json!({});
        image_formats::bind(&mut min_job, &minimal).unwrap();
        let min_inputs = min_job["imageInputs"].as_array().unwrap();
        assert_eq!(req_parts.len(), min_paths.len(), "required paths mismatch for {id}");
        assert_eq!(req_parts.len(), min_inputs.len(), "required inputs mismatch for {id}");

        let mut all_files = json!({});
        for part in parts {
            let role = part["role"].as_str().unwrap();
            all_files[role] = json!({"fileName": format!("{role}.safetensors"), "size": 100});
        }
        let model = json!({"id": ID, "imageFormat": id, "files": all_files});
        let paths = image_formats::paths(Path::new("models"), &model).unwrap();
        let mut job = json!({});
        image_formats::bind(&mut job, &model).unwrap();
        let inputs = job["imageInputs"].as_array().unwrap();
        assert_eq!(parts.len(), paths.len());
        assert_eq!(parts.len(), inputs.len());
        assert_eq!(parts[0]["role"], "base");
        let (mut roles, mut options) = (HashSet::new(), HashSet::new());
        for ((part, path), input) in parts.iter().zip(paths).zip(inputs) {
            let role = part["role"].as_str().unwrap();
            // ImageImport checks the slot before opening the system picker.
            assert!((1..=16).contains(&role.len()) && role.bytes().all(|b| b.is_ascii_lowercase()));
            assert!(roles.insert(role), "duplicate role {id}/{role}");
            let suffix = if role == "base" {
                ".model".into()
            } else {
                format!(".model.{role}")
            };
            assert_eq!(part["suffix"], suffix);
            assert_eq!(path, Path::new("models").join(format!("{ID}{suffix}")));
            assert_eq!(input["suffix"], suffix);
            assert_eq!(input["title"], part["title"]);
            let option = input["option"].as_str().unwrap();
            assert!(
                !option.is_empty() && options.insert(option),
                "invalid binding {id}/{role}"
            );
        }
    }
    assert!(ids.contains("sd15") && ids.contains("anima"));
    for expected in [
        "sd2",
        "sdxl",
        "sd3",
        "sd35",
        "flux1",
        "flux2klein",
        "zimage",
        "chroma",
        "qwenimage",
        "custom_aio",
        "custom_split",
    ] {
        assert!(ids.contains(expected), "missing format {expected}");
    }
}

fn build_header(entries: &[(String, Vec<u64>, &str)], filler: usize) -> (Vec<u8>, u64) {
    let mut offset = 0u64;
    let mut data = json!({"__metadata__":{"hint":"no filenames are used"}});
    let mut add = |name: &str, dims: &[u64], dtype: &str| {
        let width: u64 = match dtype {
            "BOOL" | "I8" | "U8" | "F8_E4M3" | "F8_E5M2" => 1,
            "F16" | "BF16" | "I16" | "U16" => 2,
            "F32" | "I32" | "U32" => 4,
            "F64" | "I64" | "U64" => 8,
            _ => unreachable!(),
        };
        let length = dims.iter().product::<u64>() * width;
        data[name] =
            json!({"dtype":dtype,"shape":dims,"data_offsets":[offset,offset+length]});
        offset += length;
    };
    for (k, d, t) in entries {
        add(k, d, t);
    }
    for i in 0..filler {
        add(&format!("extra.{i}.weight"), &[1], "F16");
    }
    let mut raw = serde_json::to_vec(&data).unwrap();
    raw.resize(raw.len().next_multiple_of(8), b' ');
    let size = 8 + raw.len() as u64 + offset;
    (raw, size)
}

fn extended_fixture(which: &str) -> (Vec<u8>, u64) {
    let mut e: Vec<(String, Vec<u64>, &str)> = Vec::new();
    let mut push = |name: String, dims: &[u64]| e.push((name, dims.to_vec(), "F16"));
    let filler = match which {
        "sd2" => {
            push(SD.into(), &[320, 4, 3, 3]);
            push(
                "model.diffusion_model.input_blocks.1.1.transformer_blocks.0.attn2.to_k.weight"
                    .into(),
                &[320, 1024],
            );
            for i in 0..12 {
                push(
                    format!("model.diffusion_model.output_blocks.{i}.0.in_layers.0.weight"),
                    &[320],
                );
            }
            push("model.diffusion_model.out.2.weight".into(), &[4, 320, 3, 3]);
            push(
                "cond_stage_model.model.token_embedding.weight".into(),
                &[49408, 1024],
            );
            for i in 0..23 {
                push(
                    format!("cond_stage_model.model.transformer.resblocks.{i}.ln_1.weight"),
                    &[1024],
                );
            }
            push(
                "first_stage_model.decoder.conv_in.weight".into(),
                &[512, 4, 3, 3],
            );
            push(
                "first_stage_model.encoder.conv_in.weight".into(),
                &[128, 3, 3, 3],
            );
            push(
                "first_stage_model.decoder.conv_out.weight".into(),
                &[3, 128, 3, 3],
            );
            1000
        }
        "sdxl" => {
            push(SD.into(), &[320, 4, 3, 3]);
            push(
                "model.diffusion_model.label_emb.0.0.weight".into(),
                &[1280, 2816],
            );
            push(
                "model.diffusion_model.input_blocks.4.1.transformer_blocks.0.attn2.to_k.weight"
                    .into(),
                &[640, 2048],
            );
            for i in 0..9 {
                push(
                    format!("model.diffusion_model.output_blocks.{i}.0.in_layers.0.weight"),
                    &[320],
                );
            }
            push("model.diffusion_model.out.2.weight".into(), &[4, 320, 3, 3]);
            push(
                "conditioner.embedders.0.transformer.text_model.embeddings.token_embedding.weight"
                    .into(),
                &[49408, 768],
            );
            for i in 0..12 {
                push(
                    format!("conditioner.embedders.0.transformer.text_model.encoder.layers.{i}.layer_norm1.weight"),
                    &[768],
                );
            }
            push(
                "conditioner.embedders.1.model.token_embedding.weight".into(),
                &[49408, 1280],
            );
            for i in 0..32 {
                push(
                    format!("conditioner.embedders.1.model.transformer.resblocks.{i}.ln_1.weight"),
                    &[1280],
                );
            }
            push(
                "first_stage_model.decoder.conv_in.weight".into(),
                &[512, 4, 3, 3],
            );
            push(
                "first_stage_model.encoder.conv_in.weight".into(),
                &[128, 3, 3, 3],
            );
            push(
                "first_stage_model.decoder.conv_out.weight".into(),
                &[3, 128, 3, 3],
            );
            1000
        }
        "sd3" | "sd35_base" => {
            let h = if which == "sd3" { 1536 } else { 2432 };
            push(
                "model.diffusion_model.x_embedder.proj.weight".into(),
                &[h, 16, 2, 2],
            );
            push(
                "model.diffusion_model.y_embedder.mlp.0.weight".into(),
                &[h, 2048],
            );
            push(
                "model.diffusion_model.context_embedder.weight".into(),
                &[h, 4096],
            );
            push(
                "model.diffusion_model.final_layer.linear.weight".into(),
                &[64, h],
            );
            for i in 0..24 {
                push(
                    format!("model.diffusion_model.joint_blocks.{i}.x_block.attn.qkv.weight"),
                    &[h, h],
                );
            }
            push(
                "first_stage_model.decoder.conv_in.weight".into(),
                &[512, 16, 3, 3],
            );
            push(
                "first_stage_model.encoder.conv_in.weight".into(),
                &[128, 3, 3, 3],
            );
            push(
                "first_stage_model.decoder.conv_out.weight".into(),
                &[3, 128, 3, 3],
            );
            if which == "sd3" {
                push(
                    "text_encoders.clip_l.transformer.text_model.embeddings.token_embedding.weight"
                        .into(),
                    &[49408, 768],
                );
                for i in 0..12 {
                    push(
                        format!("text_encoders.clip_l.transformer.text_model.encoder.layers.{i}.layer_norm1.weight"),
                        &[768],
                    );
                }
                push(
                    "text_encoders.clip_g.transformer.text_model.embeddings.token_embedding.weight"
                        .into(),
                    &[49408, 1280],
                );
                for i in 0..32 {
                    push(
                        format!("text_encoders.clip_g.transformer.text_model.encoder.layers.{i}.layer_norm1.weight"),
                        &[1280],
                    );
                }
                500
            } else {
                350
            }
        }
        "clipl" => {
            push(
                "text_model.embeddings.token_embedding.weight".into(),
                &[49408, 768],
            );
            for i in 0..12 {
                push(
                    format!("text_model.encoder.layers.{i}.layer_norm1.weight"),
                    &[768],
                );
            }
            150
        }
        "clipg" => {
            push(
                "text_model.embeddings.token_embedding.weight".into(),
                &[49408, 1280],
            );
            for i in 0..32 {
                push(
                    format!("text_model.encoder.layers.{i}.layer_norm1.weight"),
                    &[1280],
                );
            }
            300
        }
        "txxl" => {
            push("shared.weight".into(), &[32128, 4096]);
            for i in 0..24 {
                push(
                    format!("encoder.block.{i}.layer.0.SelfAttention.q.weight"),
                    &[4096, 4096],
                );
            }
            push(
                "encoder.block.0.layer.1.DenseReluDense.wi_0.weight".into(),
                &[10240, 4096],
            );
            // ComfyUI FP8-scaled models include U8 metadata tensors.
            e.push(("comfy_quant".into(), vec![4], "U8"));
            200
        }
        "flux1" => {
            push("img_in.weight".into(), &[3072, 64]);
            push("txt_in.weight".into(), &[3072, 4096]);
            push("vector_in.in_layer.weight".into(), &[3072, 768]);
            push("final_layer.linear.weight".into(), &[64, 3072]);
            for i in 0..19 {
                push(
                    format!("double_blocks.{i}.img_attn.qkv.weight"),
                    &[9216, 3072],
                );
            }
            for i in 0..38 {
                push(
                    format!("single_blocks.{i}.linear1.weight"),
                    &[21504, 3072],
                );
            }
            400
        }
        "flux_vae" => {
            push("decoder.conv_in.weight".into(), &[512, 16, 3, 3]);
            push("decoder.conv_out.weight".into(), &[3, 128, 3, 3]);
            push("encoder.conv_in.weight".into(), &[128, 3, 3, 3]);
            150
        }
        "flux2klein" => {
            push(
                "double_stream_modulation_img.lin.weight".into(),
                &[18432, 3072],
            );
            push("img_in.weight".into(), &[3072, 128]);
            push("txt_in.weight".into(), &[3072, 7680]);
            push("final_layer.linear.weight".into(), &[128, 3072]);
            for i in 0..5 {
                push(format!("double_blocks.{i}.img_attn.qkv.weight"), &[9216, 3072]);
            }
            for i in 0..20 {
                push(format!("single_blocks.{i}.linear1.weight"), &[15360, 3072]);
            }
            200
        }
        "flux2_vae" => {
            push("decoder.conv_in.weight".into(), &[512, 32, 3, 3]);
            push("decoder.conv_out.weight".into(), &[3, 128, 3, 3]);
            push("encoder.conv_in.weight".into(), &[128, 3, 3, 3]);
            push("post_quant_conv.weight".into(), &[32, 32, 1, 1]);
            100
        }
        "qwen3_4b" => {
            push("model.embed_tokens.weight".into(), &[151936, 2560]);
            push("model.layers.0.self_attn.q_norm.weight".into(), &[128]);
            for i in 0..36 {
                push(
                    format!("model.layers.{i}.self_attn.q_proj.weight"),
                    &[4096, 2560],
                );
                push(
                    format!("model.layers.{i}.mlp.down_proj.weight"),
                    &[2560, 9728],
                );
            }
            350
        }
        "qwen3_8b" => {
            push("model.embed_tokens.weight".into(), &[151936, 4096]);
            push("model.layers.0.self_attn.q_norm.weight".into(), &[128]);
            for i in 0..36 {
                push(
                    format!("model.layers.{i}.self_attn.q_proj.weight"),
                    &[4096, 4096],
                );
                push(
                    format!("model.layers.{i}.mlp.down_proj.weight"),
                    &[4096, 12288],
                );
            }
            350
        }
        "zimage" => {
            push("cap_embedder.0.weight".into(), &[2560]);
            push("cap_embedder.1.weight".into(), &[3840, 2560]);
            push("x_pad_token".into(), &[1, 3840]);
            push("all_x_embedder.2-1.weight".into(), &[3840, 64]);
            push("all_final_layer.2-1.linear.weight".into(), &[64, 3840]);
            for i in 0..30 {
                push(
                    format!("layers.{i}.attention.q_norm.weight"),
                    &[128],
                );
            }
            300
        }
        "chroma" => {
            push(
                "distilled_guidance_layer.in_proj.weight".into(),
                &[5120, 64],
            );
            push("img_in.weight".into(), &[3072, 64]);
            push("txt_in.weight".into(), &[3072, 4096]);
            push("final_layer.linear.weight".into(), &[64, 3072]);
            for i in 0..19 {
                push(
                    format!("double_blocks.{i}.img_attn.qkv.weight"),
                    &[9216, 3072],
                );
            }
            for i in 0..38 {
                push(
                    format!("single_blocks.{i}.linear1.weight"),
                    &[21504, 3072],
                );
            }
            400
        }
        "qwenimage" => {
            push("img_in.weight".into(), &[3072, 64]);
            push("txt_in.weight".into(), &[3072, 3584]);
            push("proj_out.weight".into(), &[64, 3072]);
            for i in 0..60 {
                push(
                    format!("transformer_blocks.{i}.img_mod.1.weight"),
                    &[18432, 3072],
                );
            }
            500
        }
        "qwen25_vl_7b" => {
            push("model.embed_tokens.weight".into(), &[152064, 3584]);
            for i in 0..28 {
                push(
                    format!("model.layers.{i}.self_attn.q_proj.weight"),
                    &[3584, 3584],
                );
                push(
                    format!("model.layers.{i}.mlp.down_proj.weight"),
                    &[3584, 18944],
                );
            }
            300
        }
        _ => unreachable!(),
    };
    build_header(&e, filler)
}

fn fake_ext(path: &Path, which: &str) -> u64 {
    let (bytes, size) = extended_fixture(which);
    let mut f = File::create(path).unwrap();
    f.write_all(&(bytes.len() as u64).to_le_bytes()).unwrap();
    f.write_all(&bytes).unwrap();
    f.set_len(size).unwrap();
    size
}

#[test]
fn identify_roles_and_check_length() {
    for role in ["sd15", "base", "encoder", "vae"] {
        let (raw, n) = fixture(role);
        let r = image_formats::probe(&raw, Some(n)).unwrap();
        assert_eq!(r["role"], if role == "sd15" { "base" } else { role });
        assert_eq!(r["format"], if role == "sd15" { "sd15" } else { "anima" });
        assert_eq!(r["size"], n);
        assert!(image_formats::probe(&raw, Some(n - 1)).is_err());
        assert!(image_formats::probe(&raw, Some(n + 8)).is_err());
    }
}

#[test]
fn identify_all_expanded_formats_and_shared_components() {
    for (name, expected_format, expected_role) in [
        ("sd2", "sd2", "base"),
        ("sdxl", "sdxl", "base"),
        ("sd3", "sd3", "base"),
        ("sd35_base", "sd35", "base"),
        ("flux1", "flux1", "base"),
        ("flux2klein", "flux2klein", "base"),
        ("flux2_vae", "flux2klein", "vae"),
        ("qwen3_8b", "flux2klein", "encoder"),
        ("zimage", "zimage", "base"),
        ("chroma", "chroma", "base"),
        ("qwenimage", "qwenimage", "base"),
        ("qwen25_vl_7b", "qwenimage", "encoder"),
        ("clipg", "sd35", "clipg"),
    ] {
        let (raw, n) = extended_fixture(name);
        let r = image_formats::probe(&raw, Some(n)).unwrap();
        assert_eq!(r["format"], expected_format, "{name}");
        assert_eq!(r["role"], expected_role, "{name}");
        assert_eq!(r["size"], n, "{name}");
    }
    // Shared components advertise every compatible (format, role) pair.
    let pairs = |name: &str| -> Vec<(String, String)> {
        let (raw, n) = extended_fixture(name);
        let r = image_formats::probe(&raw, Some(n)).unwrap();
        r["matches"]
            .as_array()
            .unwrap()
            .iter()
            .map(|m| {
                (
                    m["format"].as_str().unwrap().into(),
                    m["role"].as_str().unwrap().into(),
                )
            })
            .collect()
    };
    assert_eq!(
        pairs("clipl"),
        vec![
            ("sd35".into(), "clipl".into()),
            ("flux1".into(), "clipl".into()),
        ]
    );
    assert_eq!(
        pairs("txxl"),
        vec![
            ("sd35".into(), "txxl".into()),
            ("flux1".into(), "txxl".into()),
            ("chroma".into(), "txxl".into()),
        ]
    );
    assert_eq!(
        pairs("flux_vae"),
        vec![
            ("flux1".into(), "vae".into()),
            ("zimage".into(), "vae".into()),
            ("chroma".into(), "vae".into()),
        ]
    );
    assert_eq!(
        pairs("qwen3_4b"),
        vec![
            ("flux2klein".into(), "encoder".into()),
            ("zimage".into(), "encoder".into()),
        ]
    );
    let (vae_raw, vae_n) = fixture("vae");
    let vae_probe = image_formats::probe(&vae_raw, Some(vae_n)).unwrap();
    let vae_formats: Vec<&str> = vae_probe["matches"]
        .as_array()
        .unwrap()
        .iter()
        .map(|m| m["format"].as_str().unwrap())
        .collect();
    assert_eq!(vae_formats, vec!["anima", "qwenimage"]);
}

#[test]
fn reject_unsupported_variants_and_video_models() {
    let cases: &[(&[(&str, &[u64])], &str)] = &[
        (
            &[
                (SD, &[320, 9, 3, 3]),
                (
                    "model.diffusion_model.input_blocks.1.1.transformer_blocks.0.attn2.to_k.weight",
                    &[320, 1024],
                ),
            ],
            "SD 2.xの修復用",
        ),
        (
            &[
                (SD, &[320, 9, 3, 3]),
                ("model.diffusion_model.label_emb.0.0.weight", &[1280, 2816]),
            ],
            "SDXLの修復用",
        ),
        (
            &[
                (SD, &[320, 4, 3, 3]),
                ("model.diffusion_model.label_emb.0.0.weight", &[1280, 2560]),
            ],
            "SDXL Refiner",
        ),
        (
            &[
                ("double_blocks.0.img_attn.qkv.weight", &[9216, 3072]),
                ("img_in.weight", &[3072, 384]),
            ],
            "FLUX Fill",
        ),
        (
            &[
                ("double_stream_modulation_img.lin.weight", &[18432, 3072]),
                ("single_blocks.47.linear1.weight", &[15360, 3072]),
            ],
            "FLUX.2 dev",
        ),
        (
            &[
                ("model.diffusion_model.input_blocks.8.0.time_mixer.mix_factor", &[1]),
            ],
            "動画生成モデル",
        ),
        (
            &[("model.diffusion_model.blocks.0.cross_attn.norm_k.weight", &[128])],
            "動画生成モデル",
        ),
    ];
    for (entries, expected) in cases {
        let (h, _) = header(entries, 0);
        let err = image_formats::probe(&h, None).unwrap_err();
        assert!(err.contains(expected), "got {err}, expected {expected}");
    }
}

#[test]
fn unknown_unsupported_and_damaged() {
    for (key, message) in [
        ("conditioner.embedders.1.foo", "SDXL"),
        ("double_blocks.0.attn", "FLUX"),
        ("lora_unet_x.lora_down.weight", "LoRA"),
        ("decoder.conv1.weight", "VAE"),
        ("model.embed_tokens.weight", "Qwen3"),
        (SD, "SD 1.5"),
    ] {
        let (h, _) = header(&[(key, &[16])], 0);
        assert!(image_formats::probe(&h, None)
            .unwrap_err()
            .contains(message));
    }
    let (h, _) = header(&[("other.weight", &[1])], 0);
    let unknown = image_formats::probe(&h, None).unwrap();
    assert_eq!(unknown["format"], "");
    assert!(unknown["issues"]["anima"]
        .as_str()
        .unwrap()
        .contains("Anima"));
    assert!(unknown["issues"]["sd15"]
        .as_str()
        .unwrap()
        .contains("SD 1.5のUNet"));
    assert!(unknown["issues"]["sdxl"]
        .as_str()
        .unwrap()
        .contains("SDXL"));
    let (repair, _) = header(&[(SD, &[320, 9, 3, 3])], 0);
    assert!(image_formats::probe(&repair, None)
        .unwrap_err()
        .contains("修復用"));
    for (role, anchor) in [
        (
            "sd15",
            "model.diffusion_model.output_blocks.6.0.in_layers.0.weight",
        ),
        ("base", "blocks.12.self_attn.q_proj.weight"),
        ("encoder", "model.layers.16.mlp.down_proj.weight"),
        ("vae", "decoder.head.2.weight"),
    ] {
        let (raw, _) = fixture(role);
        let wrong = String::from_utf8(raw)
            .unwrap()
            .replace(anchor, "unrelated.weight");
        assert!(
            image_formats::probe(wrong.as_bytes(), None).is_err(),
            "{role}"
        );
    }
    for h in [
        "GGUF",
        "not json",
        "{}",
        r#"{"__metadata__":{"fake":"llm_adapter.blocks.0.cross_attn.q_proj.weight"}}"#,
        r#"{"a":{"dtype":"F16","shape":[2],"data_offsets":[0,3]}}"#,
        r#"{"a":{"dtype":"F16","shape":[2],"data_offsets":[1,5]}}"#,
        r#"{"a":{"dtype":"F16","shape":[2],"data_offsets":[0,4]},"b":{"dtype":"I8","shape":[4],"data_offsets":[0,4]}}"#,
        r#"{"a":{"dtype":"F16","shape":[2],"data_offsets":[0,4]},"a":{"dtype":"F16","shape":[2],"data_offsets":[0,4]}}"#,
        r#"{"a":{"dtype":"F16","dtype":"F32","shape":[1],"data_offsets":[0,4]}}"#,
        r#"{"a":{"dtype":"F16","shape":[2],"data_offsets":[0,4]}}{}"#,
        r#"{"a":{"dtype":"F32","shape":[1234500,1234500,1234500,1234500],"data_offsets":[0,1]}}"#,
    ] {
        assert!(image_formats::probe(h.as_bytes(), None).is_err());
    }
}
struct Case(PathBuf);
impl Drop for Case {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}
fn temp(name: &str) -> Case {
    let dir = std::env::temp_dir().join(format!("nagi-test-{}-{name}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    Case(dir)
}

#[test]
fn sdxl_and_flux1_install_bind_lora_and_delete() {
    let dir = temp("multi");
    let request = |mut a: Value| {
        a["verifyFiles"] = json!(true);
        a["lite"] = json!(true);
        execute(&dir.0, a)
    };
    // Single-file SDXL with LoRA and CLIP skip preserved.
    let xl_id = "37764a75-c32a-49c0-8cb3-b87abc25e9fc";
    let xl_size = fake_ext(&dir.0.join(format!("{xl_id}.model")), "sdxl");
    request(json!({
        "op": "register",
        "id": xl_id,
        "type": "image",
        "name": "SDXL Base",
        "imageFormat": "sdxl",
        "files": {"base": {"fileName": "sd_xl_base_1.0.safetensors", "size": xl_size}},
        "size": xl_size
    }))
    .unwrap();
    let lora_id = "37764a75-c32a-49c0-8cb3-b87abc25e9fd";
    request(json!({"op":"registerLora","id":lora_id,"type":"image","name":"Detail","size":1024}))
        .unwrap();
    request(json!({"op":"setLoras","id":xl_id,"loras":[{"id":lora_id,"weight":0.75}]}))
        .unwrap();
    let xl_msg = request(json!({"op":"send","id":E,"text":"mountain landscape"})).unwrap();
    assert_eq!(xl_msg["job"]["imageFormat"], "SDXL");
    assert_eq!(xl_msg["job"]["imageInputs"][0]["option"], "model_path");
    assert_eq!(xl_msg["job"]["loras"][0]["id"], lora_id);

    // Four-file FLUX.1 using shared CLIP-L, T5-XXL, and FLUX VAE components.
    let fx_id = "37764a75-c32a-49c0-8cb3-b87abc25e9fe";
    let parts = [
        ("base", format!("{fx_id}.model"), "flux1"),
        ("clipl", format!("{fx_id}.model.clipl"), "clipl"),
        ("txxl", format!("{fx_id}.model.txxl"), "txxl"),
        ("vae", format!("{fx_id}.model.vae"), "flux_vae"),
    ];
    let mut files = json!({});
    let mut total = 0u64;
    for (role, fname, kind) in &parts {
        let n = fake_ext(&dir.0.join(fname), kind);
        total += n;
        files[*role] = json!({"fileName": format!("{kind}.safetensors"), "size": n});
    }
    request(json!({
        "op": "register",
        "id": fx_id,
        "type": "image",
        "name": "FLUX Schnell",
        "imageFormat": "flux1",
        "files": files,
        "size": total,
        "newChat": true
    }))
    .unwrap();
    let fx_msg =
        request(json!({"op":"send","id":"37764a75-c32a-49c0-8cb3-b87abc25e9ff","text":"a fox"}))
            .unwrap();
    let options: Vec<_> = fx_msg["job"]["imageInputs"]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| e["option"].as_str().unwrap())
        .collect();
    assert_eq!(
        options,
        ["diffusion_model_path", "clip_l_path", "t5xxl_path", "vae_path"]
    );
    assert_eq!(fx_msg["job"]["imageFormat"], "FLUX.1");
    request(json!({"op":"forget","id":fx_id})).unwrap();
    for (_, fname, _) in &parts {
        assert!(!dir.0.join(fname).exists());
    }
}

#[test]
fn anima_install_generate_persist_validate_and_delete() {
    let dir = temp("anima");
    let request = |mut a: Value| {
        a["verifyFiles"] = json!(true);
        a["lite"] = json!(true);
        execute(&dir.0, a)
    };
    let base = dir.0.join(format!("{ID}.model"));
    let encoder = dir.0.join(format!("{ID}.model.encoder"));
    let vae = dir.0.join(format!("{ID}.model.vae"));
    let mut files = json!({});
    let mut total = 0;
    for (role, path) in [("base", &base), ("encoder", &encoder), ("vae", &vae)] {
        let n = fake(path, role);
        total += n;
        files[role] = json!({"size":n,"fileName":format!("{role}.safetensors")});
    }
    let reg = json!({"op":"register","id":ID,"type":"image","name":"絵","imageFormat":"anima","files":files,"size":total});
    let mut missing = reg.clone();
    missing["files"].as_object_mut().unwrap().remove("encoder");
    assert!(request(missing).unwrap_err().contains("エンコーダ"));
    fs::remove_file(&vae).unwrap();
    assert!(request(reg.clone()).unwrap_err().contains("VAE"));
    fake(&vae, "sd15");
    assert!(request(reg.clone()).unwrap_err().contains("一致"));
    fake(&vae, "vae");
    assert_eq!(request(reg).unwrap()["active"], ID);
    request(json!({"op":"renameModel","name":"水彩","id":ID})).unwrap();
    let m = request(json!({"op":"storage"})).unwrap();
    assert_eq!(m["models"][0]["name"], "水彩");
    assert_eq!(m["models"][0]["files"], files);
    assert_eq!(m["models"][0]["fileProblems"], json!([]));
    assert_eq!(m["used"], total);
    // A failure at the last component must not delete the first two.
    let staging = dir.0.join(".pending-model-delete");
    let forget = json!({"op":"forget","id":ID});
    fs::remove_file(&vae).unwrap();
    fs::create_dir(&vae).unwrap();
    assert!(request(forget.clone()).is_err());
    assert!(base.is_file() && encoder.is_file() && !staging.exists());
    assert_eq!(request(json!({"op":"load"})).unwrap()["active"], ID);
    fs::remove_dir(&vae).unwrap();
    fake(&vae, "vae");
    // Process death between moving files and replacing the old index.
    fs::create_dir(&staging).unwrap();
    fs::rename(&base, staging.join(base.file_name().unwrap())).unwrap();
    fs::rename(&encoder, staging.join(encoder.file_name().unwrap())).unwrap();
    assert_eq!(request(json!({"op":"storage"})).unwrap()["used"], total);
    assert!(base.is_file() && encoder.is_file() && !staging.exists());
    let send = json!({"op":"send","id":E,"text":"a crane"});
    let backup = dir.0.join("backup");
    fs::rename(&encoder, &backup).unwrap();
    let storage = request(json!({"op":"storage"})).unwrap();
    assert_eq!(
        storage["models"][0]["fileProblems"],
        json!(["テキストエンコーダ"])
    );
    assert!(request(send.clone()).unwrap_err().contains("エンコーダ"));
    assert!(request(json!({"op":"load"})).unwrap()["chat"].is_null());
    fs::rename(backup, &encoder).unwrap();
    let msg = request(send).unwrap();
    let bindings = msg["job"]["imageInputs"].as_array().unwrap();
    let options: Vec<_> = bindings
        .iter()
        .map(|e| e["option"].as_str().unwrap())
        .collect();
    assert_eq!(options, ["diffusion_model_path", "llm_path", "vae_path"]);
    assert_eq!(msg["job"]["imageSettings"]["clipSkip"], 0);
    assert_eq!(msg["job"]["imageFormat"], "Anima");
    assert_eq!(msg["job"]["imageBackend"], "stable-diffusion.cpp");
    assert!(request(json!({"op":"setLoras","id":ID,"loras":[{"id":E,"weight":1.0}]})).is_err());
    request(forget).unwrap();
    assert!(!base.exists() && !encoder.exists() && !vae.exists());
    // Process death after replacing the index, before final unlink.
    fs::create_dir(&staging).unwrap();
    fs::write(staging.join(encoder.file_name().unwrap()), b"pending").unwrap();
    assert_eq!(
        request(json!({"op":"load"})).unwrap()["chat"]["entries"][0]["modelId"],
        ID
    );
    assert!(!encoder.exists() && !staging.exists());
}

#[test]
fn existing_single_file_layout() {
    let dir = temp("legacy");
    let size = fake(&dir.0.join(format!("{ID}.model")), "sd15");
    let st = json!({"models":[{"id":ID,"name":"legacy","size":size,"type":"image"}],"active":ID,
       "budget":256,"resolution":384,"chats":[],"current":""});
    fs::write(dir.0.join("nagi.json"), st.to_string()).unwrap();
    let msg = execute(
        &dir.0,
        json!({"op":"send","verifyFiles":true,"text":"test","id":E}),
    )
    .unwrap();
    assert_eq!(msg["job"]["imageInputs"][0]["option"], "model_path");
    assert_eq!(msg["job"]["imageBackend"], "stable-diffusion.cpp");
    assert_eq!(msg["job"]["imageInputs"][0]["suffix"], ".model");
    assert_eq!(msg["job"]["imageInputs"].as_array().unwrap().len(), 1);
}

#[test]
#[ignore = "Set NAGI_SD15 or NAGI_ANIMA_DIR to test external weight files"]
fn external_checkpoints() {
    use std::io::Read;
    let mut cases = Vec::new();
    if let Some(sd) = std::env::var_os("NAGI_SD15") {
        cases.push((PathBuf::from(sd), "sd15", "base"));
    }
    if let Some(sd2) = std::env::var_os("NAGI_SD2") {
        cases.push((PathBuf::from(sd2), "sd2", "base"));
    }
    if let Some(sdxl) = std::env::var_os("NAGI_SDXL") {
        cases.push((PathBuf::from(sdxl), "sdxl", "base"));
    }
    if let Some(dir) = std::env::var_os("NAGI_ANIMA_DIR") {
        let dir = PathBuf::from(dir);
        let base = std::env::var("NAGI_ANIMA_MODEL")
            .unwrap_or_else(|_| "anima-aesthetic-v1.1.safetensors".into());
        cases.push((dir.join(base), "anima", "base"));
        for (name, role) in [("qwen_3_06b_base", "encoder"), ("qwen_image_vae", "vae")] {
            cases.push((dir.join(format!("{name}.safetensors")), "anima", role));
        }
    }
    assert!(!cases.is_empty());
    for (path, expected, role) in cases {
        let mut f = File::open(path).unwrap();
        let mut bytes = [0; 8];
        f.read_exact(&mut bytes).unwrap();
        let n = u64::from_le_bytes(bytes);
        assert!(n <= (16 << 20));
        let mut raw = vec![0; n as usize];
        f.read_exact(&mut raw).unwrap();
        let result = image_formats::probe(&raw, Some(f.metadata().unwrap().len())).unwrap();
        assert_eq!(result["format"], expected);
        assert_eq!(result["role"], role);
    }
}

#[test]
fn component_catalog_integrity_and_discard() {
    use std::collections::HashSet;

    let components = execute(Path::new("."), json!({"op": "imageComponents"})).unwrap();
    let list = components.as_array().unwrap();
    assert!(!list.is_empty());
    let mut ids = HashSet::new();
    for c in list {
        let cid = c["id"].as_str().unwrap();
        assert!(
            !cid.is_empty()
                && cid.len() <= 40
                && cid
                    .bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
        );
        assert!(ids.insert(cid), "duplicate component id {cid}");
        let url = c["url"].as_str().unwrap();
        assert!(url.starts_with("https://huggingface.co/"), "bad url {url}");
        let rev = url
            .split("/resolve/")
            .nth(1)
            .and_then(|rest| rest.split('/').next())
            .unwrap_or("");
        assert!(
            rev.len() == 40 && rev.bytes().all(|b| b.is_ascii_hexdigit()),
            "unpinned url {url}"
        );
        let bytes = c["bytes"].as_u64().unwrap();
        assert!(bytes > 0);
        let sha = c["sha256"].as_str().unwrap();
        assert!(
            sha.len() == 64
                && sha
                    .bytes()
                    .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)),
            "bad sha256 {sha}"
        );
        assert!(c["fileName"].as_str().unwrap().ends_with(".safetensors"));
    }
    for format in image_formats::catalog().as_array().unwrap() {
        for part in format["parts"].as_array().unwrap() {
            for pid in part["presets"].as_array().unwrap() {
                let pid = pid.as_str().unwrap();
                assert!(ids.contains(pid), "unknown preset {pid}");
            }
        }
    }
    let dir = temp("components");
    let comp_dir = image_formats::component_dir(&dir.0);
    fs::create_dir_all(&comp_dir).unwrap();
    fs::write(comp_dir.join("flux_vae.part"), b"partial").unwrap();
    let st = execute(&dir.0, json!({"op": "componentStatus"})).unwrap();
    assert_eq!(st["flux_vae"]["ready"], false);
    assert_eq!(st["flux_vae"]["partBytes"], 7);
    let after = execute(&dir.0, json!({"op": "discardComponent", "id": "flux_vae"})).unwrap();
    assert_eq!(after["componentState"]["flux_vae"]["partBytes"], 0);
    assert!(execute(&dir.0, json!({"op": "discardComponent", "id": "../escape"})).is_err());
}

#[test]
fn sgm_sd2_and_compact_flux2_klein_4b_are_accepted() {
    // SGM-style SD 2.x (e.g., sd_turbo.safetensors) stores OpenCLIP under conditioner.embedders.0.model.*
    let mut sgm_entries: Vec<(String, Vec<u64>)> = vec![
        (
            "conditioner.embedders.0.model.token_embedding.weight".into(),
            vec![49408, 1024],
        ),
        (SD.into(), vec![320, 4, 3, 3]),
        (
            "model.diffusion_model.input_blocks.1.1.transformer_blocks.0.attn2.to_k.weight".into(),
            vec![320, 1024],
        ),
        (
            "model.diffusion_model.out.2.weight".into(),
            vec![4, 320, 3, 3],
        ),
        (
            "first_stage_model.decoder.conv_in.weight".into(),
            vec![512, 4, 3, 3],
        ),
        (
            "first_stage_model.encoder.conv_in.weight".into(),
            vec![128, 3, 3, 3],
        ),
        (
            "first_stage_model.decoder.conv_out.weight".into(),
            vec![3, 128, 3, 3],
        ),
    ];
    for i in 0..12 {
        sgm_entries.push((
            format!("model.diffusion_model.output_blocks.{i}.0.in_layers.0.weight"),
            vec![320],
        ));
    }
    for i in 0..23 {
        sgm_entries.push((
            format!("conditioner.embedders.0.model.transformer.resblocks.{i}.ln_1.weight"),
            vec![1024],
        ));
    }
    let refs: Vec<(&str, &[u64])> = sgm_entries
        .iter()
        .map(|(k, v)| (k.as_str(), v.as_slice()))
        .collect();
    let (raw, size) = header(&refs, 980);
    let probed = image_formats::probe(&raw, Some(size)).unwrap();
    assert_eq!(probed["format"], "sd2");
    assert_eq!(probed["role"], "base");

    // Official FLUX.2 Klein 4B has 148 tensors (< 200).
    let mut k4_entries: Vec<(String, Vec<u64>)> = vec![
        ("double_stream_modulation_img.lin.weight".into(), vec![18432, 3072]),
        ("img_in.weight".into(), vec![3072, 128]),
        ("txt_in.weight".into(), vec![3072, 7680]),
        ("final_layer.linear.weight".into(), vec![128, 3072]),
    ];
    for i in 0..5 {
        k4_entries.push((format!("double_blocks.{i}.img_attn.qkv.weight"), vec![9216, 3072]));
    }
    for i in 0..20 {
        k4_entries.push((format!("single_blocks.{i}.linear1.weight"), vec![21504, 3072]));
    }
    let krefs: Vec<(&str, &[u64])> = k4_entries
        .iter()
        .map(|(k, v)| (k.as_str(), v.as_slice()))
        .collect();
    let (kraw, ksize) = header(&krefs, 119);
    let kprobed = image_formats::probe(&kraw, Some(ksize)).unwrap();
    assert_eq!(kprobed["format"], "flux2klein");
    assert_eq!(kprobed["role"], "base");
    assert_eq!(kprobed["variant"], "4b");
}

#[test]
fn flux2_klein_pair_matching_clip_g_vae_lora_and_seeded_defaults() {
    // 1. FLUX.2 Klein 4B/9B variant tagging & cross-part validation.
    let make_flux2_9b = || {
        let mut e: Vec<(String, Vec<u64>, &str)> = vec![
            (
                "double_stream_modulation_img.lin.weight".into(),
                vec![24576, 4096],
                "F16",
            ),
            ("img_in.weight".into(), vec![4096, 128], "F16"),
            ("txt_in.weight".into(), vec![4096, 12288], "F16"),
            ("final_layer.linear.weight".into(), vec![128, 4096], "F16"),
        ];
        for i in 0..8 {
            e.push((
                format!("double_blocks.{i}.img_attn.qkv.weight"),
                vec![12288, 4096],
                "F16",
            ));
        }
        for i in 0..24 {
            e.push((
                format!("single_blocks.{i}.linear1.weight"),
                vec![20480, 4096],
                "F16",
            ));
        }
        build_header(&e, 150)
    };
    let (k9_raw, k9_size) = make_flux2_9b();
    let k9_probe = image_formats::probe(&k9_raw, Some(k9_size)).unwrap();
    assert_eq!(k9_probe["format"], "flux2klein");
    assert_eq!(k9_probe["variant"], "9b");
    let (q4_raw, q4_size) = extended_fixture("qwen3_4b");
    assert_eq!(
        image_formats::probe(&q4_raw, Some(q4_size)).unwrap()["variant"],
        "4b"
    );
    let (q8_raw, q8_size) = extended_fixture("qwen3_8b");
    assert_eq!(
        image_formats::probe(&q8_raw, Some(q8_size)).unwrap()["variant"],
        "9b"
    );

    // Component catalog advertises 4b/9b variants on Qwen3 presets.
    let comps = image_formats::component_catalog();
    let comp_variant = |cid: &str| {
        comps
            .as_array()
            .unwrap()
            .iter()
            .find(|c| c["id"] == cid)
            .and_then(|c| c.get("variant"))
            .and_then(|v| v.as_str())
    };
    assert_eq!(comp_variant("qwen3_4b"), Some("4b"));
    assert_eq!(comp_variant("qwen3_8b_fp8"), Some("9b"));
    assert_eq!(comp_variant("flux2_vae"), None);

    let dir = temp("flux2pair");
    let write_raw = |path: &Path, raw: &[u8], size: u64| {
        let mut f = File::create(path).unwrap();
        f.write_all(&(raw.len() as u64).to_le_bytes()).unwrap();
        f.write_all(raw).unwrap();
        f.set_len(size).unwrap();
        size
    };
    let register_flux2 = |mid: &str, name: &str, base_raw: &[u8], base_size: u64, enc_kind: &str| {
        let b_n = write_raw(&dir.0.join(format!("{mid}.model")), base_raw, base_size);
        let e_n = fake_ext(&dir.0.join(format!("{mid}.model.encoder")), enc_kind);
        let v_n = fake_ext(&dir.0.join(format!("{mid}.model.vae")), "flux2_vae");
        execute(
            &dir.0,
            json!({
                "op": "register",
                "id": mid,
                "type": "image",
                "name": name,
                "imageFormat": "flux2klein",
                "fileName": format!("{name}.safetensors"),
                "files": {
                    "base": {"fileName": format!("{name}.safetensors"), "size": b_n},
                    "encoder": {"fileName": format!("{enc_kind}.safetensors"), "size": e_n},
                    "vae": {"fileName": "flux2-vae.safetensors", "size": v_n},
                },
                "size": b_n + e_n + v_n,
                "verifyFiles": true,
                "lite": true,
            }),
        )
    };
    let (k4_raw, k4_size) = extended_fixture("flux2klein");
    // Mismatched pairs must fail validation.
    let err_4b_8b = register_flux2(
        "37764a75-c32a-49c0-8cb3-b87abc25e911",
        "klein-4b-bad",
        &k4_raw,
        k4_size,
        "qwen3_8b",
    )
    .unwrap_err();
    assert!(err_4b_8b.contains("4B"), "{err_4b_8b}");
    let err_9b_4b = register_flux2(
        "37764a75-c32a-49c0-8cb3-b87abc25e912",
        "klein-9b-bad",
        &k9_raw,
        k9_size,
        "qwen3_4b",
    )
    .unwrap_err();
    assert!(err_9b_4b.contains("9B"), "{err_9b_4b}");

    // Matching 4B + 4B and 9B + 8B succeed and seed recommended 4 steps / CFG 1.0 / clipSkip 0.
    let ok_4b = register_flux2(
        "37764a75-c32a-49c0-8cb3-b87abc25e913",
        "flux-2-klein-4b",
        &k4_raw,
        k4_size,
        "qwen3_4b",
    )
    .unwrap();
    let m4 = ok_4b["models"]
        .as_array()
        .unwrap()
        .iter()
        .find(|m| m["id"] == "37764a75-c32a-49c0-8cb3-b87abc25e913")
        .unwrap();
    assert_eq!(m4["imageSettings"]["steps"], 4);
    assert_eq!(m4["imageSettings"]["cfg"], 1.0);
    assert_eq!(m4["imageSettings"]["clipSkip"], 0);

    register_flux2(
        "37764a75-c32a-49c0-8cb3-b87abc25e914",
        "flux-2-klein-9b",
        &k9_raw,
        k9_size,
        "qwen3_8b",
    )
    .unwrap();

    // 2. OpenCLIP-format clip_g and OpenCLIP SD3 AIO must be rejected.
    let mut open_clip_g: Vec<(String, Vec<u64>, &str)> = vec![(
        "model.token_embedding.weight".into(),
        vec![49408, 1280],
        "F16",
    )];
    for i in 0..32 {
        open_clip_g.push((
            format!("model.transformer.resblocks.{i}.ln_1.weight"),
            vec![1280],
            "F16",
        ));
    }
    let (ocg_raw, ocg_size) = build_header(&open_clip_g, 300);
    assert!(image_formats::probe(&ocg_raw, Some(ocg_size)).is_err());

    // 3. 31-layer pruned clip_g (missing layer 31) must be rejected.
    let mut short_clip_g: Vec<(String, Vec<u64>, &str)> = vec![(
        "text_model.embeddings.token_embedding.weight".into(),
        vec![49408, 1280],
        "F16",
    )];
    for i in 0..31 {
        short_clip_g.push((
            format!("text_model.encoder.layers.{i}.layer_norm1.weight"),
            vec![1280],
            "F16",
        ));
    }
    let (scg_raw, scg_size) = build_header(&short_clip_g, 300);
    assert!(image_formats::probe(&scg_raw, Some(scg_size)).is_err());

    // 4. Decode-only FLUX.2 VAE (missing encoder.conv_in.weight) must be rejected.
    let (dec_only_raw, dec_only_size) = build_header(
        &[
            ("decoder.conv_in.weight".into(), vec![512, 32, 3, 3], "F16"),
            ("decoder.conv_out.weight".into(), vec![3, 128, 3, 3], "F16"),
            ("post_quant_conv.weight".into(), vec![32, 32, 1, 1], "F16"),
        ],
        100,
    );
    assert!(image_formats::probe(&dec_only_raw, Some(dec_only_size)).is_err());

    // 5. Expanded LoRA naming formats must be rejected as LoRA in image model probe.
    for key in [
        "unet.down_blocks.0.to_q_lora.down.weight",
        "lora_unet.hada_w1_a",
        "lora_unet.lokr_w1",
        "lora_unet.diff",
    ] {
        let (lraw, lsize) = build_header(&[(key.into(), vec![4, 4], "F16")], 0);
        let err = image_formats::probe(&lraw, Some(lsize)).unwrap_err();
        assert!(err.contains("LoRA"), "{key}: {err}");
    }
}

#[test]
fn safetensors_metadata_tolerates_non_string_values() {
    let (base_raw, base_size) = extended_fixture("flux_vae");
    let data_bytes = base_size - 8 - base_raw.len() as u64;
    let mut parsed: Value = serde_json::from_slice(&base_raw).unwrap();
    parsed["__metadata__"] = json!({
        "format": "pt",
        "version": 2,
        "quant": null,
        "flags": {"fp8": true}
    });
    let raw = serde_json::to_vec(&parsed).unwrap();
    let total = 8 + raw.len() as u64 + data_bytes;
    let res = image_formats::probe(&raw, Some(total))
        .expect("non-string __metadata__ values should parse");
    assert_eq!(res["role"], "vae");

    // Non-object __metadata__ and duplicate __metadata__ must still be rejected.
    let bad_type = br#"{"__metadata__":"invalid","model.diffusion_model.input_blocks.0.0.weight":{"dtype":"F16","shape":[320,4,3,3],"data_offsets":[0,23040]}}"#;
    assert!(image_formats::probe(bad_type, Some(8 + bad_type.len() as u64 + 23040)).is_err());
    let dup = br#"{"__metadata__":{"x":"1"},"__metadata__":{"y":"2"},"model.diffusion_model.input_blocks.0.0.weight":{"dtype":"F16","shape":[320,4,3,3],"data_offsets":[0,23040]}}"#;
    assert!(image_formats::probe(dup, Some(8 + dup.len() as u64 + 23040)).is_err());
}

fn build_gguf_header(tensors: &[(String, Vec<u64>, u32)]) -> (Vec<u8>, u64) {
    let mut out = Vec::new();
    out.extend_from_slice(b"GGUF");
    out.extend_from_slice(&3u32.to_le_bytes()); // version 3
    out.extend_from_slice(&(tensors.len() as u64).to_le_bytes());
    out.extend_from_slice(&1u64.to_le_bytes()); // 1 KV entry
    let key = b"general.architecture";
    let val = b"custom";
    out.extend_from_slice(&(key.len() as u64).to_le_bytes());
    out.extend_from_slice(key);
    out.extend_from_slice(&8u32.to_le_bytes()); // GGUF_TYPE_STRING
    out.extend_from_slice(&(val.len() as u64).to_le_bytes());
    out.extend_from_slice(val);
    let mut offset = 0u64;
    for (name, shape_pytorch, ggml_type) in tensors {
        out.extend_from_slice(&(name.len() as u64).to_le_bytes());
        out.extend_from_slice(name.as_bytes());
        out.extend_from_slice(&(shape_pytorch.len() as u32).to_le_bytes());
        // GGUF stores dimensions in reverse order (ne[0] innermost).
        for &d in shape_pytorch.iter().rev() {
            out.extend_from_slice(&d.to_le_bytes());
        }
        out.extend_from_slice(&ggml_type.to_le_bytes());
        out.extend_from_slice(&offset.to_le_bytes());
        let (block, block_bytes): (u64, u64) = match ggml_type {
            0 => (1, 4),
            1 => (1, 2),
            12 => (256, 144),
            _ => unreachable!(),
        };
        let elems: u64 = shape_pytorch.iter().product();
        let nbytes = (elems / block) * block_bytes;
        offset = (offset + nbytes + 31) / 32 * 32;
    }
    let data_offset = ((out.len() as u64) + 31) / 32 * 32;
    (out, data_offset + offset)
}

#[test]
fn gguf_image_and_encoder_headers_parse_and_probe() {
    // 1. GGUF Qwen3-4B text encoder (GGUF naming: token_embd.weight + blk.N.*)
    let mut qwen4b: Vec<(String, Vec<u64>, u32)> = vec![
        ("token_embd.weight".into(), vec![151936, 2560], 12), // Q4_K
        ("output_norm.weight".into(), vec![2560], 0),
    ];
    for i in 0..36 {
        qwen4b.push((format!("blk.{i}.attn_q_norm.weight"), vec![128], 0));
        qwen4b.push((format!("blk.{i}.attn_q.weight"), vec![4096, 2560], 12));
        qwen4b.push((format!("blk.{i}.ffn_down.weight"), vec![2560, 9728], 12));
    }
    for i in 0..260 {
        qwen4b.push((format!("extra.w.{i}"), vec![256], 0));
    }
    let (qwen_hdr, qwen_size) = build_gguf_header(&qwen4b);
    let qres = image_formats::probe(&qwen_hdr, Some(qwen_size)).unwrap();
    assert_eq!(qres["gguf"], true);
    assert_eq!(qres["role"], "encoder");
    assert_eq!(qres["variant"], "4b");
    assert!(qres["matches"]
        .as_array()
        .unwrap()
        .iter()
        .any(|m| m["format"] == "zimage" && m["role"] == "encoder"));

    // 2. GGUF T5-XXL text encoder (enc.blk.N.*)
    let mut t5: Vec<(String, Vec<u64>, u32)> = vec![
        ("token_embd.weight".into(), vec![32128, 4096], 12),
        ("enc.blk.0.ffn_gate.weight".into(), vec![10240, 4096], 12),
    ];
    for i in 0..24 {
        t5.push((format!("enc.blk.{i}.attn_q.weight"), vec![4096, 4096], 12));
        t5.push((format!("enc.blk.{i}.ffn_down.weight"), vec![4096, 10240], 12));
    }
    for i in 0..170 {
        t5.push((format!("extra.t.{i}"), vec![256], 0));
    }
    let (t5_hdr, t5_size) = build_gguf_header(&t5);
    let t5res = image_formats::probe(&t5_hdr, Some(t5_size)).unwrap();
    assert_eq!(t5res["gguf"], true);
    assert_eq!(t5res["role"], "txxl");

    // 3. GGUF FLUX.1 diffusion model (double_blocks.* + single_blocks.* + quantized Q4_K)
    let mut flux: Vec<(String, Vec<u64>, u32)> = vec![
        ("img_in.weight".into(), vec![3072, 64], 1),
        ("txt_in.weight".into(), vec![3072, 4096], 1),
        ("vector_in.in_layer.weight".into(), vec![3072, 768], 1),
        ("final_layer.linear.weight".into(), vec![64, 3072], 1),
    ];
    for i in 0..19 {
        flux.push((format!("double_blocks.{i}.img_attn.qkv.weight"), vec![9216, 3072], 12));
    }
    for i in 0..38 {
        flux.push((format!("single_blocks.{i}.linear1.weight"), vec![21504, 3072], 12));
    }
    for i in 0..600 {
        flux.push((format!("extra.f.{i}"), vec![256], 0));
    }
    let (flux_hdr, flux_size) = build_gguf_header(&flux);
    let fres = image_formats::probe(&flux_hdr, Some(flux_size)).unwrap();
    assert_eq!(fres["gguf"], true);
    assert_eq!(fres["format"], "flux1");
    assert_eq!(fres["role"], "base");
}

#[test]
fn vpred_ztsnr_extra_dtypes_and_optional_external_vae_on_sdxl() {
    // Take valid SDXL fixture and add v_pred + ztsnr + BF16 alphas_cumprod + BOOL/I16/U16/U32/U64 tensors.
    let (base_raw, base_size) = extended_fixture("sdxl");
    let mut offset = base_size - 8 - base_raw.len() as u64;
    let mut parsed: Value = serde_json::from_slice(&base_raw).unwrap();
    let mut push_tensor = |name: &str, dtype: &str, shape: Vec<u64>, bytes: u64| {
        let end = offset + bytes;
        parsed[name] = json!({"dtype": dtype, "shape": shape, "data_offsets": [offset, end]});
        offset = end;
    };
    push_tensor("v_pred", "F32", vec![], 4);
    push_tensor("ztsnr", "F32", vec![], 4);
    push_tensor("alphas_cumprod", "BF16", vec![1000], 2000);
    push_tensor("extra_flag", "BOOL", vec![4], 4);
    push_tensor("extra_u16", "U16", vec![2], 4);
    push_tensor("extra_i16", "I16", vec![2], 4);
    push_tensor("extra_u32", "U32", vec![1], 4);
    push_tensor("extra_u64", "U64", vec![1], 8);
    let raw = serde_json::to_vec(&parsed).unwrap();
    let total = 8 + raw.len() as u64 + offset;
    let res = image_formats::probe(&raw, Some(total)).unwrap();
    assert_eq!(res["format"], "sdxl");
    assert_eq!(res["role"], "base");
    assert_eq!(res["vpred"], true);

    // Also test SDXL with optional external 4ch VAE registered and bound.
    let dir = temp("sdxl-ext-vae");
    let xl_id = "37764a75-c32a-49c0-8cb3-b87abc25ea01";
    let base_path = dir.0.join(format!("{xl_id}.model"));
    let vae_path = dir.0.join(format!("{xl_id}.model.vae"));
    let xl_size = fake_ext(&base_path, "sdxl");
    let (vae_raw, vae_size) = build_header(
        &[
            ("decoder.conv_in.weight".into(), vec![512, 4, 3, 3], "F16"),
            ("encoder.conv_in.weight".into(), vec![128, 3, 3, 3], "F16"),
            ("decoder.conv_out.weight".into(), vec![3, 128, 3, 3], "F16"),
        ],
        60,
    );
    {
        let mut f = fs::File::create(&vae_path).unwrap();
        f.write_all(&(vae_raw.len() as u64).to_le_bytes()).unwrap();
        f.write_all(&vae_raw).unwrap();
        f.set_len(vae_size).unwrap();
    }
    let req = |mut a: Value| {
        a["verifyFiles"] = json!(true);
        a["lite"] = json!(true);
        execute(&dir.0, a)
    };
    req(json!({
        "op": "register",
        "id": xl_id,
        "type": "image",
        "name": "Hassaku v3.4 + ExtVAE",
        "imageFormat": "sdxl",
        "files": {
            "base": {"fileName": "hassakuV3_4.safetensors", "size": xl_size},
            "vae": {"fileName": "sdxl_vae.safetensors", "size": vae_size}
        },
        "size": xl_size + vae_size
    }))
    .unwrap();
    let msg = req(json!({"op": "send", "id": E, "text": "sakura"})).unwrap();
    let options: Vec<_> = msg["job"]["imageInputs"]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| e["option"].as_str().unwrap())
        .collect();
    assert_eq!(options, vec!["model_path", "vae_path"]);
}

#[test]
fn universal_custom_aio_and_custom_split_formats() {
    let dir = temp("custom-universal");
    let req = |mut a: Value| {
        a["verifyFiles"] = json!(true);
        a["lite"] = json!(true);
        execute(&dir.0, a)
    };
    // 1. Custom AIO with an arbitrary GGUF model (no format-specific signature required).
    let aio_id = "37764a75-c32a-49c0-8cb3-b87abc25ea02";
    let mut custom_tensors: Vec<(String, Vec<u64>, u32)> = (0..12)
        .map(|i| (format!("novel_arch.block.{i}.weight"), vec![256, 256], 12))
        .collect();
    custom_tensors.push(("novel_arch.out.weight".into(), vec![4, 256], 1));
    let (custom_gguf, aio_size) = build_gguf_header(&custom_tensors);
    let aio_path = dir.0.join(format!("{aio_id}.model"));
    {
        let mut f = fs::File::create(&aio_path).unwrap();
        f.write_all(&custom_gguf).unwrap();
        f.set_len(aio_size).unwrap();
    }
    req(json!({
        "op": "register",
        "id": aio_id,
        "type": "image",
        "name": "Future DiT GGUF",
        "imageFormat": "custom_aio",
        "files": {"base": {"fileName": "future_dit-Q4_K_M.gguf", "size": aio_size}},
        "size": aio_size
    }))
    .unwrap();
    let aio_msg = req(json!({"op": "send", "id": E, "text": "cyberpunk"})).unwrap();
    assert_eq!(aio_msg["job"]["imageInputs"].as_array().unwrap().len(), 1);
    assert_eq!(aio_msg["job"]["imageInputs"][0]["option"], "model_path");

    // 2. Custom Split with diffusion_model_path + optional llm_path + vae_path.
    let split_id = "37764a75-c32a-49c0-8cb3-b87abc25ea03";
    let base_path = dir.0.join(format!("{split_id}.model"));
    let enc_path = dir.0.join(format!("{split_id}.model.encoder"));
    let vae_path = dir.0.join(format!("{split_id}.model.vae"));
    let (base_raw, base_size) = build_header(&[("dit.proj.weight".into(), vec![16, 16], "F16")], 12);
    let (vae_raw, vae_size) = build_header(&[("vae.dec.weight".into(), vec![16, 16], "F16")], 12);
    for (p, raw, sz) in [(&base_path, &base_raw, base_size), (&vae_path, &vae_raw, vae_size)] {
        let mut f = fs::File::create(p).unwrap();
        f.write_all(&(raw.len() as u64).to_le_bytes()).unwrap();
        f.write_all(raw).unwrap();
        f.set_len(sz).unwrap();
    }
    let enc_size = aio_size;
    {
        let mut f = fs::File::create(&enc_path).unwrap();
        f.write_all(&custom_gguf).unwrap();
        f.set_len(enc_size).unwrap();
    }
    req(json!({
        "op": "register",
        "id": split_id,
        "type": "image",
        "name": "Custom Split Model",
        "imageFormat": "custom_split",
        "files": {
            "base": {"fileName": "dit.safetensors", "size": base_size},
            "encoder": {"fileName": "llm-Q4_K_M.gguf", "size": enc_size},
            "vae": {"fileName": "vae.safetensors", "size": vae_size}
        },
        "size": base_size + enc_size + vae_size,
        "newChat": true
    }))
    .unwrap();
    let split_msg =
        req(json!({"op": "send", "id": "37764a75-c32a-49c0-8cb3-b87abc25ea04", "text": "city"}))
            .unwrap();
    let options: Vec<_> = split_msg["job"]["imageInputs"]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| e["option"].as_str().unwrap())
        .collect();
    assert_eq!(options, vec!["diffusion_model_path", "llm_path", "vae_path"]);

    // 3. Flexible probing accepts a VAE-less SDXL UNet for universal formats while strict probe rejects it.
    let mut no_vae_sdxl: Vec<(String, Vec<u64>, &str)> = vec![
        ("model.diffusion_model.input_blocks.0.0.weight".into(), vec![320, 4, 3, 3], "F16"),
        ("model.diffusion_model.label_emb.0.0.weight".into(), vec![1280, 2816], "F16"),
        ("model.diffusion_model.out.2.weight".into(), vec![4, 320, 3, 3], "F16"),
    ];
    for i in 0..12 {
        no_vae_sdxl.push((format!("model.diffusion_model.output_blocks.{i}.0.weight"), vec![16, 16], "F16"));
    }
    let (nv_raw, nv_size) = build_header(&no_vae_sdxl, 0);
    assert!(image_formats::probe(&nv_raw, Some(nv_size)).is_err());
    let flex_res = image_formats::probe_for(&nv_raw, Some(nv_size), true).unwrap();
    assert_eq!(flex_res["format"], "");
    assert!(flex_res["issues"]["sdxl"].is_string());
    assert!(flex_res["issues"]["custom_aio"].is_null());
    assert!(flex_res["issues"]["custom_split"].is_null());

    // Flexible probing must still reject LoRA files.
    let (lora_raw, lora_size) = build_header(&[("lora_unet.down.weight".into(), vec![4, 4], "F16")], 12);
    assert!(image_formats::probe_for(&lora_raw, Some(lora_size), true).is_err());

    // 4. 0-D scalar GGUF tensor (n_dims = 0, e.g., v_pred marker) parses cleanly.
    let mut scalar_gguf_tensors: Vec<(String, Vec<u64>, u32)> = vec![("v_pred".into(), vec![], 0)];
    for i in 0..10 {
        scalar_gguf_tensors.push((format!("custom.w.{i}"), vec![256], 0));
    }
    let (sg_hdr, sg_size) = build_gguf_header(&scalar_gguf_tensors);
    let sg_res = image_formats::probe_for(&sg_hdr, Some(sg_size), true).unwrap();
    assert_eq!(sg_res["gguf"], true);
    assert_eq!(sg_res["vpred"], true);

    // Trailing bytes appended to a GGUF header slice must be rejected.
    let mut bad_trailing = sg_hdr.clone();
    bad_trailing.push(0xAA);
    assert!(image_formats::probe_for(&bad_trailing, Some(sg_size + 1), true).is_err());

    // 5. Prefixed ztsnr/v_pred markers (e.g., split diffusion checkpoints) set vpred=true.
    let mut pref_vpred: Vec<(String, Vec<u64>, &str)> =
        vec![("model.diffusion_model.ztsnr".into(), vec![0], "BOOL")];
    for i in 0..10 {
        pref_vpred.push((format!("model.diffusion_model.w.{i}"), vec![16], "F16"));
    }
    let (pv_raw, pv_size) = build_header(&pref_vpred, 0);
    let pv_res = image_formats::probe_for(&pv_raw, Some(pv_size), true).unwrap();
    assert_eq!(pv_res["vpred"], true);

    // 6. Malicious 24-byte GGUF claiming n_tensors=1_000_000 must fail quickly without huge pre-alloc.
    let mut bomb = Vec::new();
    bomb.extend_from_slice(b"GGUF");
    bomb.extend_from_slice(&3u32.to_le_bytes());
    bomb.extend_from_slice(&1_000_000u64.to_le_bytes());
    bomb.extend_from_slice(&0u64.to_le_bytes());
    assert!(image_formats::probe_for(&bomb, Some(1024), true).is_err());

    // 7. GGUF split.count encoded as INT32 (type 5) is handled cleanly.
    let mut split_gguf = Vec::new();
    split_gguf.extend_from_slice(b"GGUF");
    split_gguf.extend_from_slice(&3u32.to_le_bytes());
    split_gguf.extend_from_slice(&1u64.to_le_bytes()); // n_tensors
    split_gguf.extend_from_slice(&1u64.to_le_bytes()); // n_kv
    let key = b"split.count";
    split_gguf.extend_from_slice(&(key.len() as u64).to_le_bytes());
    split_gguf.extend_from_slice(key);
    split_gguf.extend_from_slice(&5u32.to_le_bytes()); // INT32
    split_gguf.extend_from_slice(&2i32.to_le_bytes()); // 2 splits
    let err = image_formats::probe_for(&split_gguf, Some(4096), true).unwrap_err();
    assert!(err.contains("分割GGUF"), "unexpected error: {err}");

    // 8. Non-distilled models containing "hyper" or "turbo" as substrings (e.g. hyperrealistic)
    // must keep standard SDXL defaults, while word-bounded "sdxl-hyper" gets distilled defaults.
    let base_settings = json!({
        "width": 512, "height": 512, "steps": 16, "cfg": 7, "seed": null,
        "sampler": "auto", "schedule": "auto", "clipSkip": 0, "negative": ""
    });
    let mut normal_hyper = json!({
        "name": "HyperRealistic v2",
        "fileName": "hyperrealistic_v2.safetensors",
        "imageFormat": "sdxl"
    });
    image_formats::seed_default_settings(&mut normal_hyper, &base_settings).unwrap();
    assert_eq!(normal_hyper["imageSettings"]["steps"], 20);
    assert_eq!(normal_hyper["imageSettings"]["cfg"], 6.0);

    let mut distilled_hyper = json!({
        "name": "SDXL Hyper",
        "fileName": "sdxl_hyper_v1.safetensors",
        "imageFormat": "sdxl"
    });
    image_formats::seed_default_settings(&mut distilled_hyper, &base_settings).unwrap();
    assert_eq!(distilled_hyper["imageSettings"]["steps"], 6);
    assert_eq!(distilled_hyper["imageSettings"]["cfg"], 1.5);

    // 9. EDM v-pred / CosXL filenames containing "v-pred" must classify as "edm_v", not "v".
    let mut cosxl_vpred = json!({
        "name": "CosXL v-pred",
        "fileName": "cosxl_edm-v-pred.safetensors",
        "imageFormat": "sdxl"
    });
    image_formats::seed_default_settings(&mut cosxl_vpred, &base_settings).unwrap();
    assert_eq!(cosxl_vpred["imageSettings"]["prediction"], "edm_v");

    // 10. detectedPrediction propagates into the engine job binding.
    let mut vpred_model = json!({
        "name": "NoobAI",
        "imageFormat": "sdxl",
        "detectedPrediction": "v"
    });
    let mut job = json!({"loras": []});
    image_formats::bind(&mut job, &vpred_model).unwrap();
    assert_eq!(job["detectedPrediction"], "v");
    vpred_model["detectedPrediction"] = json!("edm_v");
    let mut job2 = json!({"loras": []});
    image_formats::bind(&mut job2, &vpred_model).unwrap();
    assert_eq!(job2["detectedPrediction"], "edm_v");
}
