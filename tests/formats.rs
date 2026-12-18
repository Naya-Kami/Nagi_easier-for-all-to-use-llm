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
        let model = json!({"id":ID, "imageFormat":id});
        let parts = format["parts"].as_array().unwrap();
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
