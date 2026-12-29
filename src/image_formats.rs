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
    presets: &'static [&'static str],
    optional: bool,
    matches: fn(&Header) -> bool,
    validate: fn(&Header) -> Result<()>,
}

struct ComponentPreset {
    id: &'static str,
    label: &'static str,
    file_name: &'static str,
    url: &'static str,
    bytes: u64,
    sha256: &'static str,
    uncensored: bool,
    note: &'static str,
    license: &'static str,
    variant: Option<&'static str>,
}

const COMPONENTS: &[ComponentPreset] = &[
    ComponentPreset {
        id: "flux_vae",
        label: "FLUX VAE",
        file_name: "ae.safetensors",
        url: "https://huggingface.co/Comfy-Org/z_image_turbo/resolve/6fc90a3b1b653e935a0d175e260736de25b84df5/split_files/vae/ae.safetensors",
        bytes: 335_304_388,
        sha256: "afc8e28272cd15db3919bacdb6918ce9c1ed22e96cb12c4d5ed0fba823529e38",
        uncensored: false,
        note: "FLUX.1・Z-Image・Chroma 共通（VAEに検閲機能はありません）",
        license: "Apache-2.0",
        variant: None,
    },
    ComponentPreset {
        id: "flux2_vae",
        label: "FLUX.2 VAE",
        file_name: "flux2-vae.safetensors",
        url: "https://huggingface.co/Comfy-Org/flux2-klein-4B/resolve/5b3abca5c0dc1ecd4eaf3340868d09063fc1c965/split_files/vae/flux2-vae.safetensors",
        bytes: 336_211_292,
        sha256: "868fe7b343cc8f3a19dbcfcafbc3d5f888802be3f89bd81b65b3621a066ce8f3",
        uncensored: false,
        note: "FLUX.2 Klein 用（VAEに検閲機能はありません）",
        license: "Apache-2.0",
        variant: None,
    },
    ComponentPreset {
        id: "qwen_image_vae",
        label: "Qwen Image VAE",
        file_name: "qwen_image_vae.safetensors",
        url: "https://huggingface.co/circlestone-labs/Anima/resolve/1bb9a04f43992ebb2ad28bcdb79bf14fc6ddf101/split_files/vae/qwen_image_vae.safetensors",
        bytes: 253_806_246,
        sha256: "a70580f0213e67967ee9c95f05bb400e8fb08307e017a924bf3441223e023d1f",
        uncensored: false,
        note: "Anima・Qwen-Image 共通（VAEに検閲機能はありません）",
        license: "Apache-2.0",
        variant: None,
    },
    ComponentPreset {
        id: "clip_l",
        label: "CLIP-L",
        file_name: "clip_l.safetensors",
        url: "https://huggingface.co/comfyanonymous/flux_text_encoders/resolve/6af2a98e3f615bdfa612fbd85da93d1ed5f69ef5/clip_l.safetensors",
        bytes: 246_144_152,
        sha256: "660c6f5b1abae9dc498ac2d21e1347d2abdb0cf6c0c0c8576cd796491d9a6cdd",
        uncensored: false,
        note: "SD 3.5・FLUX.1 共通（標準CLIP）",
        license: "MIT",
        variant: None,
    },
    ComponentPreset {
        id: "clip_g",
        label: "CLIP-G",
        file_name: "clip_g.safetensors",
        url: "https://huggingface.co/Comfy-Org/stable-diffusion-3.5-fp8/resolve/934251d1e6168bcb45a069abc5bd5cdd5f8fea00/text_encoders/clip_g.safetensors",
        bytes: 1_389_382_176,
        sha256: "ec310df2af79c318e24d20511b601a591ca8cd4f1fce1d8dff822a356bcdb1f4",
        uncensored: false,
        note: "SD 3.5 用（標準OpenCLIP-G）",
        license: "MIT",
        variant: None,
    },
    ComponentPreset {
        id: "t5xxl_fp8",
        label: "T5-XXL FP8",
        file_name: "t5xxl_fp8_e4m3fn.safetensors",
        url: "https://huggingface.co/comfyanonymous/flux_text_encoders/resolve/6af2a98e3f615bdfa612fbd85da93d1ed5f69ef5/t5xxl_fp8_e4m3fn.safetensors",
        bytes: 4_893_934_904,
        sha256: "7d330da4816157540d6bb7838bf63a0f02f573fc48ca4d8de34bb0cbfd514f09",
        uncensored: false,
        note: "SD 3.5・FLUX.1・Chroma 共通（ベースエンコーダ）",
        license: "Apache-2.0",
        variant: None,
    },
    ComponentPreset {
        id: "qwen3_06b_base",
        label: "Qwen3 0.6B Base",
        file_name: "qwen_3_06b_base.safetensors",
        url: "https://huggingface.co/circlestone-labs/Anima/resolve/1bb9a04f43992ebb2ad28bcdb79bf14fc6ddf101/split_files/text_encoders/qwen_3_06b_base.safetensors",
        bytes: 1_192_135_096,
        sha256: "cd2a512003e2f9f3cd3c32a9c3573f820bb28c940f73c57b1ddaa983d9223eba",
        uncensored: false,
        note: "Anima 用（事前学習ベースモデル）",
        license: "Apache-2.0",
        variant: None,
    },
    ComponentPreset {
        id: "qwen3_4b_abliterated",
        label: "Qwen3 4B Abliterated V1",
        file_name: "Qwen3-4b-Z-Image-Turbo-AbliteratedV1.safetensors",
        url: "https://huggingface.co/BennyDaBall/Qwen3-4b-Z-Image-Turbo-AbliteratedV1/resolve/f3b6fc678771ca5a983c9dd4d5946f666c14c467/model.safetensors",
        bytes: 8_044_982_080,
        sha256: "0f09741f977f52862e563e01ba42bf61f54f74da7109d930d57357a779d56381",
        uncensored: true,
        note: "Z-Image・FLUX.2 Klein 4B 共通（Heretic による無検閲版）",
        license: "Apache-2.0",
        variant: Some("4b"),
    },
    ComponentPreset {
        id: "qwen3_4b",
        label: "Qwen3 4B（標準）",
        file_name: "qwen_3_4b.safetensors",
        url: "https://huggingface.co/Comfy-Org/z_image_turbo/resolve/6fc90a3b1b653e935a0d175e260736de25b84df5/split_files/text_encoders/qwen_3_4b.safetensors",
        bytes: 8_044_982_048,
        sha256: "6c671498573ac2f7a5501502ccce8d2b08ea6ca2f661c458e708f36b36edfc5a",
        uncensored: false,
        note: "Z-Image・FLUX.2 Klein 4B 共通（標準版）",
        license: "Apache-2.0",
        variant: Some("4b"),
    },
    ComponentPreset {
        id: "qwen3_8b_abliterated_fp8",
        label: "Qwen3 8B Abliterated v2 FP8",
        file_name: "Huihui-Qwen3-8B-abliterated-v2-FP8.safetensors",
        url: "https://huggingface.co/YifeiDevs/Huihui-Qwen3-8B-abliterated-v2-FP8-Comfy/resolve/9a9faa3c53ad580485ea5d6f7d40b731d06cf96e/Huihui-Qwen3-8B-abliterated-v2-FP8.safetensors",
        bytes: 8_191_089_256,
        sha256: "bf9f8110c1caef81df010c1867075cf33cba882888cc3adfa02e1421791622ec",
        uncensored: true,
        note: "FLUX.2 Klein 9B 用（FP8軽量版・無検閲・コミュニティ変換）",
        license: "Apache-2.0",
        variant: Some("9b"),
    },
    ComponentPreset {
        id: "qwen3_8b_fp8",
        label: "Qwen3 8B FP8（標準）",
        file_name: "Qwen3-8B-FP8-native-bf16.safetensors",
        url: "https://huggingface.co/sjoe1244/Qwen3-8B-FP8-native-for-FLUX2-ComfyUI/resolve/be3cb3e57454ff5bbbc8f4c33b79eb457f0a7438/Qwen3-8B-FP8-native-bf16.safetensors",
        bytes: 8_191_089_400,
        sha256: "2f3ef1c5dac47bc7f423b8b306c4ad5ddfdface9da7efa3f250da9d8b440af84",
        uncensored: false,
        note: "FLUX.2 Klein 9B 用（FP8軽量版・コミュニティ変換）",
        license: "Apache-2.0",
        variant: Some("9b"),
    },
    ComponentPreset {
        id: "qwen3_8b",
        label: "Qwen3 8B（BF16・標準）",
        file_name: "qwen_3_8b.safetensors",
        url: "https://huggingface.co/Comfy-Org/flux2-klein-9B/resolve/1138ce884c8e977cdacacbe779784fec4426bb3f/split_files/text_encoders/qwen_3_8b.safetensors",
        bytes: 16_381_517_176,
        sha256: "f0ff9239d56269ca1d05e5f86da6a79fac111af464955681f11c7ab0ec5ef6c1",
        uncensored: false,
        note: "FLUX.2 Klein 9B 用（標準BF16・大容量）",
        license: "Apache-2.0",
        variant: Some("9b"),
    },
    ComponentPreset {
        id: "qwen25_vl_7b_uncensored",
        label: "Qwen2.5-VL 7B Heretic（BF16）",
        file_name: "qwen_2.5_vl_7b_uncensored_comfy_ready_bf16.safetensors",
        url: "https://huggingface.co/martossien/qwen_2.5_vl_7b_uncensored_comfy_ready/resolve/61b80938ffd3852da5f57054e62f235fd1ef685d/qwen_2.5_vl_7b_uncensored_comfy_ready_bf16.safetensors",
        bytes: 16_584_415_576,
        sha256: "01074ba28c32b96de24a1a2f024f46d457a5d5bd23e95c0ea63ec80573eba6c1",
        uncensored: true,
        note: "Qwen-Image 用（Heretic による無検閲版・大容量）",
        license: "Apache-2.0",
        variant: None,
    },
    ComponentPreset {
        id: "qwen25_vl_7b_fp8",
        label: "Qwen2.5-VL 7B FP8（標準）",
        file_name: "qwen_2.5_vl_7b_fp8_scaled.safetensors",
        url: "https://huggingface.co/Comfy-Org/Qwen-Image_ComfyUI/resolve/1f12b17be14c89b026c51a91d67c32f84bb047bc/split_files/text_encoders/qwen_2.5_vl_7b_fp8_scaled.safetensors",
        bytes: 9_384_670_680,
        sha256: "cb5636d852a0ea6a9075ab1bef496c0db7aef13c02350571e388aea959c5c0b4",
        uncensored: false,
        note: "Qwen-Image 用（標準FP8版）",
        license: "Apache-2.0",
        variant: None,
    },
];

struct Guide {
    steps: u32,
    steps_min: u32,
    steps_max: u32,
    presets: [u32; 3],
    cfg: f64,
    cfg_min: f64,
    cfg_max: f64,
    note: &'static str,
}

struct Format {
    id: &'static str,
    name: &'static str,
    instructions: &'static str,
    parts: &'static [Part],
    prepare_job: fn(&Format, &Value, &mut Value) -> Result<()>,
    lora: bool,
    clip: bool,
    guide: Guide,
    // Name only the variant actually checked with real weights (mark "· Linux" when host-only).
    verified_on: Option<&'static str>,
}

const FORMATS: &[Format] = &[
    Format {
        id: "sd15",
        name: "SD 1.5",
        instructions: "SD 1.4 / 1.5のUNet・CLIP・VAEを含む単体モデル（.safetensors / .gguf）を選びます。必要に応じて外部VAEも指定できます。",
        prepare_job: stable_diffusion_cpp,
        lora: true,
        clip: true,
        guide: Guide {
            steps: 16,
            steps_min: 12,
            steps_max: 30,
            presets: [8, 16, 28],
            cfg: 7.0,
            cfg_min: 5.0,
            cfg_max: 9.0,
            note: "標準は16〜28ステップ・CFG 7前後。LCM / Lightning LoRA時は4〜8ステップ・CFG 1〜2に下げます。",
        },
        verified_on: Some("単体モデル"),
        parts: &[
            Part {
                role: "base",
                title: "単体モデル",
                example: "UNet・CLIP・VAEを含む .safetensors / .gguf",
                option: "model_path",
                missing: "SD 1.5の単体モデルがありません。再登録してください。",
                presets: &[],
                optional: false,
                matches: is_sd15,
                validate: sd15,
            },
            Part {
                role: "vae",
                title: "外部VAE（任意）",
                example: "vae-ft-mse-840000.safetensors（未選択時は内蔵VAEを使用）",
                option: "vae_path",
                missing: "外部VAEがありません。",
                presets: &[],
                optional: true,
                matches: is_sd_vae_4ch,
                validate: sd_vae_4ch,
            },
        ],
    },
    Format {
        id: "sd2",
        name: "SD 2.x",
        instructions: "SD 2.0 / 2.1・v-pred・SD-Turboの単体モデル（.safetensors / .gguf）を選びます。必要に応じて外部VAEも指定できます。",
        prepare_job: stable_diffusion_cpp,
        lora: true,
        clip: true,
        guide: Guide {
            steps: 20,
            steps_min: 1,
            steps_max: 35,
            presets: [4, 20, 30],
            cfg: 7.0,
            cfg_min: 1.0,
            cfg_max: 9.0,
            note: "通常版・v-pred版は20〜30ステップ・CFG 7前後。SD-Turbo は1〜4ステップ・CFG 1.0が目安です。",
        },
        verified_on: Some("SD-Turbo · Linux"),
        parts: &[
            Part {
                role: "base",
                title: "単体モデル",
                example: "v2-1_768-ema-pruned.safetensors / sd_turbo.safetensors",
                option: "model_path",
                missing: "SD 2.xの単体モデルがありません。再登録してください。",
                presets: &[],
                optional: false,
                matches: is_sd2,
                validate: sd2,
            },
            Part {
                role: "vae",
                title: "外部VAE（任意）",
                example: "sd2_vae.safetensors（未選択時は内蔵VAEを使用）",
                option: "vae_path",
                missing: "外部VAEがありません。",
                presets: &[],
                optional: true,
                matches: is_sd_vae_4ch,
                validate: sd_vae_4ch,
            },
        ],
    },
    Format {
        id: "sdxl",
        name: "SDXL",
        instructions:
            "SDXL 1.0・Illustrious・NoobAI（v-pred / ZTSNR対応）・Pony・Turbo・SSD-1B・Vega等の単体モデル（.safetensors / .gguf）を選びます。必要に応じて外部VAEも指定できます。",
        prepare_job: stable_diffusion_cpp,
        lora: true,
        clip: true,
        guide: Guide {
            steps: 20,
            steps_min: 1,
            steps_max: 35,
            presets: [4, 20, 30],
            cfg: 6.0,
            cfg_min: 1.0,
            cfg_max: 8.0,
            note: "通常版・Illustrious / NoobAI / Ponyは20〜30ステップ・CFG 5〜7。v-predモデルは詳細設定の予測方式でも切替可。Turbo / Lightningは1〜8ステップ・CFG 1〜2が目安です。",
        },
        verified_on: Some("Turbo · Linux"),
        parts: &[
            Part {
                role: "base",
                title: "単体モデル",
                example: "sd_xl_base_1.0.safetensors / hassakuV3_4.safetensors / .gguf",
                option: "model_path",
                missing: "SDXLの単体モデルがありません。再登録してください。",
                presets: &[],
                optional: false,
                matches: is_sdxl,
                validate: sdxl,
            },
            Part {
                role: "vae",
                title: "外部VAE（任意）",
                example: "sdxl_vae_fp16_fix.safetensors（未選択時は内蔵VAEを使用）",
                option: "vae_path",
                missing: "外部VAEがありません。",
                presets: &[],
                optional: true,
                matches: is_sd_vae_4ch,
                validate: sd_vae_4ch,
            },
        ],
    },
    Format {
        id: "sd3",
        name: "SD 3",
        instructions:
            "CLIPを内蔵したSD 3 / 3.5の単体モデル（.safetensors / .gguf）を選びます。テキストエンコーダが別ファイルの場合は「SD 3.5」を使います。",
        prepare_job: stable_diffusion_cpp,
        lora: true,
        clip: true,
        guide: Guide {
            steps: 20,
            steps_min: 16,
            steps_max: 32,
            presets: [12, 20, 28],
            cfg: 4.5,
            cfg_min: 3.5,
            cfg_max: 7.0,
            note: "通常は20〜28ステップ・CFG 4.5前後が目安です。",
        },
        verified_on: Some("3.5M 一体 · Linux"),
        parts: &[Part {
            role: "base",
            title: "単体モデル",
            example: "sd3_medium_incl_clips_t5xxlfp8.safetensors / .gguf",
            option: "model_path",
            missing: "SD 3の単体モデルがありません。再登録してください。",
            presets: &[],
            optional: false,
            matches: is_sd3_aio,
            validate: sd3_aio,
        }],
    },
    Format {
        id: "sd35",
        name: "SD 3.5",
        instructions: "SD 3 / 3.5本体とCLIP-L・CLIP-G・T5-XXLの4ファイルを選びます（.safetensors / .gguf 対応）。",
        prepare_job: stable_diffusion_cpp,
        lora: true,
        clip: true,
        guide: Guide {
            steps: 20,
            steps_min: 4,
            steps_max: 32,
            presets: [4, 20, 28],
            cfg: 4.5,
            cfg_min: 1.0,
            cfg_max: 7.0,
            note: "Medium / Large は20〜28ステップ・CFG 4〜5、Turbo は4ステップ・CFG 1.0が目安です。",
        },
        verified_on: Some("3.5M 分割 · Linux"),
        parts: &[
            Part {
                role: "base",
                title: "SD 3.5 本体",
                example: "sd3.5_medium.safetensors / sd3.5_large-Q4_K_M.gguf",
                option: "model_path",
                missing: "SD 3.5本体がありません。4ファイルを再登録してください。",
                presets: &[],
                optional: false,
                matches: is_sd35_split,
                validate: sd35_base,
            },
            Part {
                role: "clipl",
                title: "CLIP-L",
                example: "clip_l.safetensors",
                option: "clip_l_path",
                missing: "CLIP-Lがありません。4ファイルを再登録してください。",
                presets: &["clip_l"],
                optional: false,
                matches: is_clip_l,
                validate: clip_l,
            },
            Part {
                role: "clipg",
                title: "CLIP-G",
                example: "clip_g.safetensors",
                option: "clip_g_path",
                missing: "CLIP-Gがありません。4ファイルを再登録してください。",
                presets: &["clip_g"],
                optional: false,
                matches: is_clip_g,
                validate: clip_g,
            },
            Part {
                role: "txxl",
                title: "T5-XXL",
                example: "t5xxl_fp8_e4m3fn.safetensors / t5-v1_1-xxl-Q4_K_M.gguf",
                option: "t5xxl_path",
                missing: "T5-XXLがありません。4ファイルを再登録してください。",
                presets: &["t5xxl_fp8"],
                optional: false,
                matches: is_t5xxl,
                validate: t5xxl,
            },
        ],
    },
    Format {
        id: "flux1",
        name: "FLUX.1",
        instructions:
            "FLUX.1 dev / schnell本体とCLIP-L・T5-XXL・FLUX VAEの4ファイルを選びます（.safetensors / .gguf 対応）。CFG 1.0推奨です。",
        prepare_job: stable_diffusion_cpp,
        lora: true,
        clip: true,
        guide: Guide {
            steps: 16,
            steps_min: 4,
            steps_max: 28,
            presets: [4, 16, 28],
            cfg: 1.0,
            cfg_min: 1.0,
            cfg_max: 1.5,
            note: "CFG 1.0推奨。schnell は4ステップ、dev は20〜28ステップが目安です。",
        },
        verified_on: Some("schnell · Linux"),
        parts: &[
            Part {
                role: "base",
                title: "FLUX.1 本体",
                example: "flux1-schnell.safetensors / flux1-dev-Q4_K_S.gguf",
                option: "diffusion_model_path",
                missing: "FLUX.1本体がありません。4ファイルを再登録してください。",
                presets: &[],
                optional: false,
                matches: is_flux1,
                validate: flux1,
            },
            Part {
                role: "clipl",
                title: "CLIP-L",
                example: "clip_l.safetensors",
                option: "clip_l_path",
                missing: "CLIP-Lがありません。4ファイルを再登録してください。",
                presets: &["clip_l"],
                optional: false,
                matches: is_clip_l,
                validate: clip_l,
            },
            Part {
                role: "txxl",
                title: "T5-XXL",
                example: "t5xxl_fp8_e4m3fn.safetensors / t5-v1_1-xxl-Q4_K_M.gguf",
                option: "t5xxl_path",
                missing: "T5-XXLがありません。4ファイルを再登録してください。",
                presets: &["t5xxl_fp8"],
                optional: false,
                matches: is_t5xxl,
                validate: t5xxl,
            },
            Part {
                role: "vae",
                title: "FLUX VAE",
                example: "ae.safetensors",
                option: "vae_path",
                missing: "FLUX VAEがありません。4ファイルを再登録してください。",
                presets: &["flux_vae"],
                optional: false,
                matches: is_flux_vae,
                validate: flux_vae,
            },
        ],
    },
    Format {
        id: "flux2klein",
        name: "FLUX.2 Klein",
        instructions:
            "FLUX.2 Klein（4B / 9B）本体・対応するQwen3（4B / 8B）・FLUX.2 VAEを選びます（.safetensors / .gguf 対応）。",
        prepare_job: stable_diffusion_cpp,
        lora: true,
        clip: false,
        guide: Guide {
            steps: 4,
            steps_min: 4,
            steps_max: 8,
            presets: [4, 6, 8],
            cfg: 1.0,
            cfg_min: 1.0,
            cfg_max: 1.5,
            note: "蒸留版は4ステップ・CFG 1.0が目安です。非蒸留（base）版を使う場合は20〜30ステップへ上げてください。",
        },
        verified_on: Some("4B FP8 · Linux"),
        parts: &[
            Part {
                role: "base",
                title: "FLUX.2 Klein 本体",
                example: "flux-2-klein-4b.safetensors / .gguf",
                option: "diffusion_model_path",
                missing: "FLUX.2 Klein本体がありません。3ファイルを再登録してください。",
                presets: &[],
                optional: false,
                matches: is_flux2,
                validate: flux2_klein,
            },
            Part {
                role: "encoder",
                title: "テキストエンコーダ",
                example: "qwen_3_4b.safetensors / Qwen3-4B-Q4_K_M.gguf",
                option: "llm_path",
                missing: "画像用Qwen3テキストエンコーダがありません。3ファイルを再登録してください。",
                presets: &[
                    "qwen3_4b_abliterated",
                    "qwen3_4b",
                    "qwen3_8b_abliterated_fp8",
                    "qwen3_8b_fp8",
                    "qwen3_8b",
                ],
                optional: false,
                matches: is_qwen3_4b_or_8b,
                validate: qwen3_4b_or_8b,
            },
            Part {
                role: "vae",
                title: "FLUX.2 VAE",
                example: "flux2-vae.safetensors",
                option: "vae_path",
                missing: "FLUX.2 VAEがありません。3ファイルを再登録してください。",
                presets: &["flux2_vae"],
                optional: false,
                matches: is_flux2_vae,
                validate: flux2_vae,
            },
        ],
    },
    Format {
        id: "zimage",
        name: "Z-Image",
        instructions:
            "Z-Image / Turbo本体・Qwen3 4B・FLUX VAEを選びます（.safetensors / .gguf 対応）。",
        prepare_job: stable_diffusion_cpp,
        lora: true,
        clip: false,
        guide: Guide {
            steps: 8,
            steps_min: 4,
            steps_max: 28,
            presets: [4, 8, 20],
            cfg: 1.0,
            cfg_min: 1.0,
            cfg_max: 4.0,
            note: "Z-Image-Turbo は4〜8ステップ・CFG 1.0、通常版は20〜28ステップが目安です。",
        },
        verified_on: Some("Turbo · Linux"),
        parts: &[
            Part {
                role: "base",
                title: "Z-Image 本体",
                example: "z_image_turbo_bf16.safetensors / z_image_turbo-Q4_K_M.gguf",
                option: "diffusion_model_path",
                missing: "Z-Image本体がありません。3ファイルを再登録してください。",
                presets: &[],
                optional: false,
                matches: is_zimage,
                validate: zimage,
            },
            Part {
                role: "encoder",
                title: "テキストエンコーダ",
                example: "qwen_3_4b.safetensors / Qwen3-4B-Q4_K_M.gguf",
                option: "llm_path",
                missing: "画像用Qwen3 4Bエンコーダがありません。3ファイルを再登録してください。",
                presets: &["qwen3_4b_abliterated", "qwen3_4b"],
                optional: false,
                matches: is_qwen3_4b,
                validate: qwen3_4b,
            },
            Part {
                role: "vae",
                title: "FLUX VAE",
                example: "ae.safetensors",
                option: "vae_path",
                missing: "FLUX VAEがありません。3ファイルを再登録してください。",
                presets: &["flux_vae"],
                optional: false,
                matches: is_flux_vae,
                validate: flux_vae,
            },
        ],
    },
    Format {
        id: "chroma",
        name: "Chroma",
        instructions: "Chroma本体・T5-XXL・FLUX VAEの3ファイルを選びます（.safetensors / .gguf 対応）。",
        prepare_job: stable_diffusion_cpp,
        lora: true,
        clip: false,
        guide: Guide {
            steps: 26,
            steps_min: 16,
            steps_max: 40,
            presets: [16, 26, 36],
            cfg: 4.0,
            cfg_min: 3.0,
            cfg_max: 5.0,
            note: "20〜36ステップ・CFG 3.5〜4.5前後が目安です。",
        },
        verified_on: Some("HD FP8 · Linux"),
        parts: &[
            Part {
                role: "base",
                title: "Chroma 本体",
                example: "chroma-unlocked-v40.safetensors / .gguf",
                option: "diffusion_model_path",
                missing: "Chroma本体がありません。3ファイルを再登録してください。",
                presets: &[],
                optional: false,
                matches: is_chroma,
                validate: chroma,
            },
            Part {
                role: "txxl",
                title: "T5-XXL",
                example: "t5xxl_fp8_e4m3fn.safetensors / t5-v1_1-xxl-Q4_K_M.gguf",
                option: "t5xxl_path",
                missing: "T5-XXLがありません。3ファイルを再登録してください。",
                presets: &["t5xxl_fp8"],
                optional: false,
                matches: is_t5xxl,
                validate: t5xxl,
            },
            Part {
                role: "vae",
                title: "FLUX VAE",
                example: "ae.safetensors",
                option: "vae_path",
                missing: "FLUX VAEがありません。3ファイルを再登録してください。",
                presets: &["flux_vae"],
                optional: false,
                matches: is_flux_vae,
                validate: flux_vae,
            },
        ],
    },
    Format {
        id: "anima",
        name: "Anima",
        instructions: "本体・Qwen3 0.6B・VAEを選びます（.safetensors / .gguf 対応）。Aesthetic v1.1は未検証です。",
        prepare_job: stable_diffusion_cpp,
        lora: false,
        clip: false,
        guide: Guide {
            steps: 20,
            steps_min: 8,
            steps_max: 35,
            presets: [8, 20, 30],
            cfg: 4.0,
            cfg_min: 3.0,
            cfg_max: 6.0,
            note: "20〜30ステップ・CFG 4前後が目安です（動作確認では4〜8ステップでも生成可能）。",
        },
        verified_on: Some("Base v1.0"),
        parts: &[
            Part {
                role: "base",
                title: "Anima 本体",
                example: "anima-aesthetic-v1.1.safetensors / .gguf",
                option: "diffusion_model_path",
                missing: "Anima本体がありません。3ファイルを再登録してください。",
                presets: &[],
                optional: false,
                matches: |h| has_key(h, "llm_adapter.blocks.0.cross_attn.q_proj.weight"),
                validate: anima,
            },
            Part {
                role: "encoder",
                title: "テキストエンコーダ",
                example: "qwen_3_06b_base.safetensors / Qwen3-0.6B.gguf",
                option: "llm_path",
                missing:
                    "画像用Qwen3テキストエンコーダがありません。3ファイルを再登録してください。",
                presets: &["qwen3_06b_base"],
                optional: false,
                matches: is_anima_encoder,
                validate: encoder,
            },
            Part {
                role: "vae",
                title: "VAE",
                example: "qwen_image_vae.safetensors",
                option: "vae_path",
                missing: "Qwen Image VAEがありません。3ファイルを再登録してください。",
                presets: &["qwen_image_vae"],
                optional: false,
                matches: is_qwen_image_vae,
                validate: vae,
            },
        ],
    },
    Format {
        id: "qwenimage",
        name: "Qwen-Image",
        instructions: "Qwen-Image本体・Qwen2.5-VL 7B・Qwen Image VAEの3ファイルを選びます（.safetensors / .gguf 対応）。",
        prepare_job: stable_diffusion_cpp,
        lora: true,
        clip: false,
        guide: Guide {
            steps: 20,
            steps_min: 12,
            steps_max: 40,
            presets: [12, 20, 32],
            cfg: 4.0,
            cfg_min: 2.5,
            cfg_max: 5.0,
            note: "20〜32ステップ・CFG 4前後が目安です（Lightning LoRA併用時は4〜8ステップ）。",
        },
        verified_on: Some("FP8 · Linux"),
        parts: &[
            Part {
                role: "base",
                title: "Qwen-Image 本体",
                example: "qwen_image_fp8_e4m3fn.safetensors / .gguf",
                option: "diffusion_model_path",
                missing: "Qwen-Image本体がありません。3ファイルを再登録してください。",
                presets: &[],
                optional: false,
                matches: is_qwen_image,
                validate: qwen_image,
            },
            Part {
                role: "encoder",
                title: "テキストエンコーダ",
                example: "qwen_2.5_vl_7b_fp8_scaled.safetensors / Qwen2.5-VL-7B.gguf",
                option: "llm_path",
                missing: "Qwen2.5-VL 7Bエンコーダがありません。3ファイルを再登録してください。",
                presets: &["qwen25_vl_7b_uncensored", "qwen25_vl_7b_fp8"],
                optional: false,
                matches: is_qwen25_vl_7b,
                validate: qwen25_vl_7b,
            },
            Part {
                role: "vae",
                title: "VAE",
                example: "qwen_image_vae.safetensors",
                option: "vae_path",
                missing: "Qwen Image VAEがありません。3ファイルを再登録してください。",
                presets: &["qwen_image_vae"],
                optional: false,
                matches: is_qwen_image_vae,
                validate: vae,
            },
        ],
    },
    Format {
        id: "custom_aio",
        name: "汎用（単体）",
        instructions:
            "SDXL派生・v-pred・CosXL・PixArt・SDXS・GGUF一体型など、stable-diffusion.cpp対応の単体モデル（.safetensors / .gguf）をエンジン側で自動判定して使います。必要に応じて外部VAEも指定できます。",
        prepare_job: stable_diffusion_cpp,
        lora: true,
        clip: true,
        guide: Guide {
            steps: 20,
            steps_min: 1,
            steps_max: 50,
            presets: [8, 20, 30],
            cfg: 6.0,
            cfg_min: 1.0,
            cfg_max: 10.0,
            note: "モデルの推奨値に合わせてステップ数・CFG・詳細設定の予測方式（v-pred / EDM v-pred / Flow 等）を調整してください。",
        },
        verified_on: None,
        parts: &[
            Part {
                role: "base",
                title: "単体モデル",
                example: "任意の単体チェックポイント（.safetensors / .gguf）",
                option: "model_path",
                missing: "単体モデルがありません。再登録してください。",
                presets: &[],
                optional: false,
                matches: |_| false,
                validate: any_model,
            },
            Part {
                role: "vae",
                title: "外部VAE（任意）",
                example: "任意のVAE（.safetensors / .gguf・未選択時は内蔵VAEを使用）",
                option: "vae_path",
                missing: "外部VAEがありません。",
                presets: &[],
                optional: true,
                matches: |_| false,
                validate: any_aux,
            },
        ],
    },
    Format {
        id: "custom_split",
        name: "汎用（分割構成）",
        instructions:
            "FLUX.2 dev・FLUX.3・HiDream・PixArt・Chroma Radiance・Z-Image L2P・Ovis-Image・LongCat・分割SDXLなど、本体と各種テキストエンコーダ・VAEを自由に組み合わせて使えます（.safetensors / .gguf 対応）。",
        prepare_job: stable_diffusion_cpp,
        lora: true,
        clip: true,
        guide: Guide {
            steps: 20,
            steps_min: 1,
            steps_max: 50,
            presets: [8, 20, 30],
            cfg: 4.0,
            cfg_min: 1.0,
            cfg_max: 10.0,
            note: "本体は必須です。必要なテキストエンコーダ（CLIP-L / CLIP-G / T5 / LLM）とVAEだけを選んでください。",
        },
        verified_on: None,
        parts: &[
            Part {
                role: "base",
                title: "拡散モデル本体",
                example: "UNet / DiT / MMDiT 本体（.safetensors / .gguf）",
                option: "diffusion_model_path",
                missing: "拡散モデル本体がありません。再登録してください。",
                presets: &[],
                optional: false,
                matches: |_| false,
                validate: any_model,
            },
            Part {
                role: "clipl",
                title: "CLIP-L（任意）",
                example: "clip_l.safetensors / .gguf",
                option: "clip_l_path",
                missing: "CLIP-Lがありません。",
                presets: &["clip_l"],
                optional: true,
                matches: |_| false,
                validate: any_aux,
            },
            Part {
                role: "clipg",
                title: "CLIP-G（任意）",
                example: "clip_g.safetensors / .gguf",
                option: "clip_g_path",
                missing: "CLIP-Gがありません。",
                presets: &["clip_g"],
                optional: true,
                matches: |_| false,
                validate: any_aux,
            },
            Part {
                role: "txxl",
                title: "T5-XXL（任意）",
                example: "t5xxl_fp8_e4m3fn.safetensors / .gguf",
                option: "t5xxl_path",
                missing: "T5-XXLがありません。",
                presets: &["t5xxl_fp8"],
                optional: true,
                matches: |_| false,
                validate: any_aux,
            },
            Part {
                role: "encoder",
                title: "LLMエンコーダ（任意）",
                example: "Qwen3 / Qwen2.5-VL / Mistral / Llama 等（.safetensors / .gguf）",
                option: "llm_path",
                missing: "LLMエンコーダがありません。",
                presets: &[
                    "qwen3_4b_abliterated",
                    "qwen3_4b",
                    "qwen3_06b_base",
                    "qwen3_8b_abliterated_fp8",
                    "qwen3_8b_fp8",
                    "qwen25_vl_7b_fp8",
                ],
                optional: true,
                matches: |_| false,
                validate: any_aux,
            },
            Part {
                role: "vae",
                title: "VAE（任意）",
                example: "ae.safetensors / flux2-vae / qwen_image_vae / sdxl_vae 等",
                option: "vae_path",
                missing: "VAEがありません。",
                presets: &["flux_vae", "flux2_vae", "qwen_image_vae"],
                optional: true,
                matches: |_| false,
                validate: any_aux,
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
        || (h.has("model.diffusion_model.input_blocks.0.0.weight")
            && h.has("model.diffusion_model.label_emb.0.0.weight"))
        || (h.has("diffusion_model.input_blocks.0.0.weight")
            && h.has("diffusion_model.label_emb.0.0.weight"))
        || (h.has("unet.conv_in.weight") && h.has("unet.add_embedding.linear_1.weight"))
}

fn is_sd2(h: &Header) -> bool {
    !is_sdxl(h)
        && (h.has("model.diffusion_model.input_blocks.0.0.weight")
            || h.has("diffusion_model.input_blocks.0.0.weight"))
        && (h.shape("model.diffusion_model.input_blocks.1.1.transformer_blocks.0.attn2.to_k.weight")
            == Some(&[320, 1024])
            || h.shape("diffusion_model.input_blocks.1.1.transformer_blocks.0.attn2.to_k.weight")
                == Some(&[320, 1024])
            || h.shape("cond_stage_model.model.token_embedding.weight") == Some(&[49408, 1024])
            || h.shape("cond_stage_model.transformer.text_model.embeddings.token_embedding.weight")
                == Some(&[49408, 1024])
            || h.shape("conditioner.embedders.0.model.token_embedding.weight")
                == Some(&[49408, 1024])
            || h.shape(
                "conditioner.embedders.0.transformer.text_model.embeddings.token_embedding.weight",
            ) == Some(&[49408, 1024]))
}

fn is_sd15(h: &Header) -> bool {
    !is_sdxl(h)
        && !is_sd2(h)
        && (h.has("model.diffusion_model.input_blocks.0.0.weight")
            || h.has("diffusion_model.input_blocks.0.0.weight"))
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
    !is_base_checkpoint(h)
        && (has_key(h, "encoder.block.0.layer.0.SelfAttention.q.weight")
            || has_key(h, "enc.blk.0.attn_q.weight")
            || has_key(h, "encoder.blk.0.attn_q.weight"))
}

fn has_llm_embed(h: &Header, vocab: u64, dim: u64) -> bool {
    has_shape(h, "embed_tokens.weight", &[vocab, dim])
        || has_shape(h, "token_embd.weight", &[vocab, dim])
}

fn has_qwen3_qnorm(h: &Header) -> bool {
    has_key(h, "layers.0.self_attn.q_norm.weight") || has_key(h, "blk.0.attn_q_norm.weight")
}

fn is_qwen3_4b(h: &Header) -> bool {
    !is_base_checkpoint(h) && has_llm_embed(h, 151936, 2560) && has_qwen3_qnorm(h)
}

fn is_qwen3_8b(h: &Header) -> bool {
    !is_base_checkpoint(h) && has_llm_embed(h, 151936, 4096) && has_qwen3_qnorm(h)
}

fn is_qwen3_4b_or_8b(h: &Header) -> bool {
    is_qwen3_4b(h) || is_qwen3_8b(h)
}

fn is_qwen25_vl_7b(h: &Header) -> bool {
    !is_base_checkpoint(h) && has_llm_embed(h, 152064, 3584)
}

fn is_anima_encoder(h: &Header) -> bool {
    !is_base_checkpoint(h)
        && !is_qwen3_4b(h)
        && !is_qwen3_8b(h)
        && !is_qwen25_vl_7b(h)
        && (has_qwen3_qnorm(h)
            || has_key(h, "embed_tokens.weight")
            || has_shape(h, "token_embd.weight", &[151936, 1024]))
}

fn is_sd_vae_4ch(h: &Header) -> bool {
    !is_base_checkpoint(h) && has_shape(h, "decoder.conv_in.weight", &[512, 4, 3, 3])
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
        && !is_sd_vae_4ch(h)
        && !is_flux_vae(h)
        && !is_flux2_vae(h)
        && (has_key(h, "decoder.conv1.weight") || has_key(h, "decoder.conv_in.weight"))
}

// --- Shared structural checks ---

fn has_sd_vae_4ch(h: &Header) -> bool {
    (h.shape("first_stage_model.decoder.conv_in.weight") == Some(&[512, 4, 3, 3])
        && h.shape("first_stage_model.encoder.conv_in.weight") == Some(&[128, 3, 3, 3])
        && h.shape("first_stage_model.decoder.conv_out.weight") == Some(&[3, 128, 3, 3]))
        || (h.shape("vae.decoder.conv_in.weight") == Some(&[512, 4, 3, 3])
            && h.shape("vae.encoder.conv_in.weight") == Some(&[128, 3, 3, 3])
            && h.shape("vae.decoder.conv_out.weight") == Some(&[3, 128, 3, 3]))
}

fn has_sd_vae_16ch(h: &Header) -> bool {
    (h.shape("first_stage_model.decoder.conv_in.weight") == Some(&[512, 16, 3, 3])
        && h.shape("first_stage_model.encoder.conv_in.weight") == Some(&[128, 3, 3, 3])
        && h.shape("first_stage_model.decoder.conv_out.weight") == Some(&[3, 128, 3, 3]))
        || (h.shape("vae.decoder.conv_in.weight") == Some(&[512, 16, 3, 3])
            && h.shape("vae.encoder.conv_in.weight") == Some(&[128, 3, 3, 3])
            && h.shape("vae.decoder.conv_out.weight") == Some(&[3, 128, 3, 3]))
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
    let prefix = if h.has("model.diffusion_model.input_blocks.0.0.weight") {
        "model.diffusion_model."
    } else if h.has("diffusion_model.input_blocks.0.0.weight") {
        "diffusion_model."
    } else {
        "model.diffusion_model."
    };
    match h.shape(&format!("{prefix}input_blocks.0.0.weight")) {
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
    if h.shape(&format!("{prefix}input_blocks.1.1.transformer_blocks.0.attn2.to_k.weight"))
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
    if !(0..12).all(|i| h.starts(&format!("{prefix}output_blocks.{i}.")))
        || h.shape(&format!("{prefix}out.2.weight")) != Some(&[4, 320, 3, 3])
        || h.names().count() < 1000
    {
        return Err("SD 1.5の重みが不足しています。完全な単体ファイルを選んでください。");
    }
    Ok(())
}

fn sd2(h: &Header) -> Result<()> {
    let prefix = if h.has("model.diffusion_model.input_blocks.0.0.weight") {
        "model.diffusion_model."
    } else if h.has("diffusion_model.input_blocks.0.0.weight") {
        "diffusion_model."
    } else {
        "model.diffusion_model."
    };
    match h.shape(&format!("{prefix}input_blocks.0.0.weight")) {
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
    if h.shape(&format!("{prefix}input_blocks.1.1.transformer_blocks.0.attn2.to_k.weight"))
        != Some(&[320, 1024])
    {
        return Err("SD 2.xのUNet（1024次元）を確認できません。SD 2.0 / 2.1・SD-Turboの単体モデルを選んでください。");
    }
    let has_te = has_open_clip(h, "cond_stage_model.model.", 1024, 23)
        || has_hf_clip(h, "cond_stage_model.transformer.text_model.", 1024, 23)
        || has_open_clip(h, "conditioner.embedders.0.model.", 1024, 23)
        || has_hf_clip(
            h,
            "conditioner.embedders.0.transformer.text_model.",
            1024,
            23,
        );
    if !has_te {
        return Err("SD 2.x用のOpenCLIPが不足しています。CLIPを含む単体ファイルを選んでください。");
    }
    if !has_sd_vae_4ch(h) {
        return Err("SD 2.x用のVAEが不足しています。VAEを含む単体ファイルを選んでください。");
    }
    if !(0..12).all(|i| h.starts(&format!("{prefix}output_blocks.{i}.")))
        || h.shape(&format!("{prefix}out.2.weight")) != Some(&[4, 320, 3, 3])
        || h.names().count() < 1000
    {
        return Err("SD 2.xの重みが不足しています。完全な単体ファイルを選んでください。");
    }
    Ok(())
}

fn sdxl(h: &Header) -> Result<()> {
    if h.has("unet.conv_in.weight") && h.has("unet.add_embedding.linear_1.weight") {
        match h.shape("unet.conv_in.weight") {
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
        match h.shape("unet.add_embedding.linear_1.weight") {
            Some([1280, 2816]) => {}
            Some([1280, 2560]) => {
                return Err("SDXL Refiner単体では生成できません。SDXL Base系の単体モデルを選んでください。");
            }
            _ => {
                return Err("SDXLのUNet構成を確認できません。SDXL単体モデルを選んでください。");
            }
        }
        let has_clip_l = has_hf_clip(h, "text_encoder.text_model.", 768, 12)
            || has_hf_clip(h, "conditioner.embedders.0.transformer.text_model.", 768, 12);
        let has_clip_g = has_hf_clip(h, "text_encoder_2.text_model.", 1280, 32)
            || has_open_clip(h, "conditioner.embedders.1.model.", 1280, 32)
            || has_hf_clip(h, "conditioner.embedders.1.transformer.text_model.", 1280, 32);
        if !has_clip_l || !has_clip_g {
            return Err("SDXL用のCLIP（CLIP-L / CLIP-G）が不足しています。CLIPを含む単体ファイルを選んでください。");
        }
        let has_vae = has_sd_vae_4ch(h)
            || (h.shape("vae.decoder.conv_in.weight") == Some(&[512, 4, 3, 3])
                && h.shape("vae.encoder.conv_in.weight") == Some(&[128, 3, 3, 3])
                && h.shape("vae.decoder.conv_out.weight") == Some(&[3, 128, 3, 3]));
        if !has_vae {
            return Err("SDXL用のVAEが不足しています。VAEを含む単体ファイルを選んでください。");
        }
        if h.shape("unet.conv_out.weight") != Some(&[4, 320, 3, 3]) || h.names().count() < 1000 {
            return Err("SDXLの重みが不足しています。完全な単体ファイルを選んでください。");
        }
        return Ok(());
    }
    let prefix = if h.has("model.diffusion_model.input_blocks.0.0.weight") {
        "model.diffusion_model."
    } else if h.has("diffusion_model.input_blocks.0.0.weight") {
        "diffusion_model."
    } else {
        "model.diffusion_model."
    };
    match h.shape(&format!("{prefix}input_blocks.0.0.weight")) {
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
    match h.shape(&format!("{prefix}label_emb.0.0.weight")) {
        Some([1280, 2816]) => {}
        Some([1280, 2560]) => {
            return Err("SDXL Refiner単体では生成できません。SDXL Base系の単体モデルを選んでください。");
        }
        _ => {
            return Err("SDXLのUNet構成を確認できません。SDXL単体モデルを選んでください。");
        }
    }
    let has_ctx_2048 = h.names().any(|k| {
        k.starts_with(prefix)
            && k.ends_with("attn2.to_k.weight")
            && matches!(h.shape(k), Some([_, 2048]))
    });
    if !has_ctx_2048 {
        return Err("SDXLのUNet（2048次元）を確認できません。SDXL単体モデルを選んでください。");
    }
    let has_clip_l =
        has_hf_clip(h, "conditioner.embedders.0.transformer.text_model.", 768, 12)
            || has_hf_clip(h, "cond_stage_model.transformer.text_model.", 768, 12);
    let has_clip_g = has_open_clip(h, "conditioner.embedders.1.model.", 1280, 32)
        || has_hf_clip(
            h,
            "conditioner.embedders.1.transformer.text_model.",
            1280,
            32,
        )
        || has_open_clip(h, "cond_stage_model.1.model.", 1280, 32)
        || has_hf_clip(h, "cond_stage_model.1.transformer.text_model.", 1280, 32);
    if !has_clip_l || !has_clip_g {
        return Err("SDXL用のCLIP（CLIP-L / CLIP-G）が不足しています。CLIPを含む単体ファイルを選んでください。");
    }
    if !has_sd_vae_4ch(h) {
        return Err("SDXL用のVAEが不足しています。VAEを含む単体ファイルを選んでください。");
    }
    if !(0..9).all(|i| h.starts(&format!("{prefix}output_blocks.{i}.")))
        || h.shape(&format!("{prefix}out.2.weight")) != Some(&[4, 320, 3, 3])
        || h.names().count() < 1000
    {
        return Err("SDXLの重みが不足しています。完全な単体ファイルを選んでください。");
    }
    Ok(())
}

fn sd3_aio(h: &Header) -> Result<()> {
    check_mmdit(h)?;
    let has_l = has_hf_clip(h, "text_encoders.clip_l.transformer.text_model.", 768, 12);
    // stable-diffusion.cpp only maps HF-named CLIP-G tensors under text_encoders.clip_g.
    let has_g = has_hf_clip(h, "text_encoders.clip_g.transformer.text_model.", 1280, 32);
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
    // stable-diffusion.cpp prefixes clip_g_path with text_encoders.clip_g.transformer.
    // and only resolves HF-style text_model.encoder.layers.* tensors (not OpenCLIP resblocks.*).
    let hf = (0..32).all(|i| {
        has_shape(
            h,
            &format!("encoder.layers.{i}.layer_norm1.weight"),
            &[1280],
        )
    });
    if !has_shape(h, "token_embedding.weight", &[49408, 1280]) || !hf || h.names().count() < 300 {
        return Err("CLIP-Gの構成が一致しません。HF形式の clip_g.safetensors を選んでください。");
    }
    Ok(())
}

fn t5xxl(h: &Header) -> Result<()> {
    let embed = has_shape(h, "shared.weight", &[32128, 4096])
        || has_shape(h, "encoder.embed_tokens.weight", &[32128, 4096])
        || has_shape(h, "token_embd.weight", &[32128, 4096]);
    let st_layers = (0..24).all(|i| {
        has_shape(
            h,
            &format!("encoder.block.{i}.layer.0.SelfAttention.q.weight"),
            &[4096, 4096],
        )
    }) && has_shape(
        h,
        "encoder.block.0.layer.1.DenseReluDense.wi_0.weight",
        &[10240, 4096],
    );
    let gguf_layers = (0..24).all(|i| {
        has_shape(h, &format!("enc.blk.{i}.attn_q.weight"), &[4096, 4096])
            || has_shape(h, &format!("encoder.blk.{i}.attn_q.weight"), &[4096, 4096])
    }) && (has_shape(h, "enc.blk.0.ffn_gate.weight", &[10240, 4096])
        || has_shape(h, "encoder.blk.0.ffn_gate.weight", &[10240, 4096]));
    if !embed || (!st_layers && !gguf_layers) || h.names().count() < 150 {
        return Err("T5-XXLの構成が一致しません。t5xxl_fp8_e4m3fn.safetensors / .gguf 等を選んでください。");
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
        || h.names().count() < 120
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

fn has_llm_layers(
    h: &Header,
    layers: usize,
    q_shape: &[u64],
    down_shape: &[u64],
) -> bool {
    let st = (0..layers).all(|i| {
        has_shape(h, &format!("layers.{i}.self_attn.q_proj.weight"), q_shape)
            && has_shape(h, &format!("layers.{i}.mlp.down_proj.weight"), down_shape)
    });
    if st {
        return true;
    }
    (0..layers).all(|i| {
        has_shape(h, &format!("blk.{i}.attn_q.weight"), q_shape)
            && has_shape(h, &format!("blk.{i}.ffn_down.weight"), down_shape)
    })
}

fn qwen3_4b(h: &Header) -> Result<()> {
    let qnorm = has_shape(h, "layers.0.self_attn.q_norm.weight", &[128])
        || has_shape(h, "blk.0.attn_q_norm.weight", &[128]);
    if !has_llm_embed(h, 151936, 2560)
        || !qnorm
        || !has_llm_layers(h, 36, &[4096, 2560], &[2560, 9728])
        || h.names().count() < 350
    {
        return Err("画像用Qwen3 4Bエンコーダではありません。qwen_3_4b.safetensors / .gguf を選んでください。");
    }
    Ok(())
}

fn qwen3_8b(h: &Header) -> Result<()> {
    let qnorm = has_shape(h, "layers.0.self_attn.q_norm.weight", &[128])
        || has_shape(h, "blk.0.attn_q_norm.weight", &[128]);
    if !has_llm_embed(h, 151936, 4096)
        || !qnorm
        || !has_llm_layers(h, 36, &[4096, 4096], &[4096, 12288])
        || h.names().count() < 350
    {
        return Err("画像用Qwen3 8Bエンコーダではありません。qwen_3_8b.safetensors / .gguf を選んでください。");
    }
    Ok(())
}

fn qwen3_4b_or_8b(h: &Header) -> Result<()> {
    if is_qwen3_8b(h) {
        qwen3_8b(h)
    } else if is_qwen3_4b(h) {
        qwen3_4b(h)
    } else {
        Err("FLUX.2 Klein用のQwen3 4B / 8Bエンコーダではありません。qwen_3_4b または qwen_3_8b（.safetensors / .gguf）を選んでください。")
    }
}

fn qwen25_vl_7b(h: &Header) -> Result<()> {
    if !has_llm_embed(h, 152064, 3584)
        || !has_llm_layers(h, 28, &[3584, 3584], &[3584, 18944])
        || h.names().count() < 300
    {
        return Err("Qwen-Image用のQwen2.5-VL 7Bエンコーダではありません。qwen_2.5_vl_7b_fp8_scaled.safetensors / .gguf 等を選んでください。");
    }
    Ok(())
}

fn sd_vae_4ch(h: &Header) -> Result<()> {
    if !has_shape(h, "decoder.conv_in.weight", &[512, 4, 3, 3])
        || !has_shape(h, "decoder.conv_out.weight", &[3, 128, 3, 3])
        || h.names().count() < 50
    {
        return Err("4チャンネルSD/SDXL用VAEの構成が一致しません。sdxl_vae.safetensors 等を選んでください。");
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
        _ => return Err("FLUX.2 VAEの構成が一致しません。flux2-vae.safetensors を選んでください。"),
    };
    if !has_shape(h, "decoder.conv_out.weight", &[3, ch, 3, 3])
        || !has_shape(h, "encoder.conv_in.weight", &[ch, 3, 3, 3])
        || !has_shape(h, "post_quant_conv.weight", &[32, 32, 1, 1])
        || h.names().count() < 100
    {
        return Err("FLUX.2 VAEの構成が一致しません。flux2-vae.safetensors を選んでください。");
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
    let qnorm = has_shape(h, "layers.0.self_attn.q_norm.weight", &[128])
        || has_shape(h, "blk.0.attn_q_norm.weight", &[128]);
    if !has_llm_embed(h, 151936, 1024)
        || !qnorm
        || !has_llm_layers(h, 28, &[2048, 1024], &[1024, 3072])
        || h.names().count() < 250
    {
        return Err("Anima用のQwen3 0.6Bエンコーダではありません。qwen_3_06b_base.safetensors / .gguf を選んでください。");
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

fn any_model(h: &Header) -> Result<()> {
    if h.names().count() < 10 {
        return Err("画像モデルの重みが少なすぎます。完全なモデルファイルを選んでください。");
    }
    Ok(())
}

fn any_aux(h: &Header) -> Result<()> {
    if h.names().count() < 10 {
        return Err("補助ファイルの重みが少なすぎます。完全なファイルを選んでください。");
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

fn is_flexible(id: &str) -> bool {
    matches!(id, "custom_aio" | "custom_split")
}

pub fn catalog() -> Value {
    Value::Array(FORMATS.iter().map(|f|json!({
        "id":f.id, "name":f.name, "instructions":f.instructions, "verifiedOn":f.verified_on,
        "flexible":is_flexible(f.id),
        "clip":f.clip, "lora":f.lora,
        "guide":{
            "steps":f.guide.steps,
            "stepsMin":f.guide.steps_min,
            "stepsMax":f.guide.steps_max,
            "presets":f.guide.presets,
            "cfg":f.guide.cfg,
            "cfgMin":f.guide.cfg_min,
            "cfgMax":f.guide.cfg_max,
            "note":f.guide.note,
        },
        "parts":f.parts.iter().map(|p|json!({"role":p.role,"title":p.title,"example":p.example,
            "suffix":suffix(p.role),"presets":p.presets,"optional":p.optional})).collect::<Vec<_>>()
    })).collect())
}

fn find_component(id: &str) -> Result<&'static ComponentPreset> {
    COMPONENTS
        .iter()
        .find(|c| c.id == id)
        .ok_or("この共有部品には対応していません。")
}

fn component_to_json(c: &ComponentPreset) -> Value {
    let mut v = json!({
        "id": c.id,
        "label": c.label,
        "fileName": c.file_name,
        "url": c.url,
        "bytes": c.bytes,
        "sha256": c.sha256,
        "uncensored": c.uncensored,
        "note": c.note,
        "license": c.license,
    });
    if let Some(variant) = c.variant {
        v["variant"] = json!(variant);
    }
    v
}

pub fn component_catalog() -> Value {
    Value::Array(COMPONENTS.iter().map(component_to_json).collect())
}

pub fn component_json(id: &str) -> Result<Value> {
    Ok(component_to_json(find_component(id)?))
}

pub fn component_dir(dir: &Path) -> PathBuf {
    dir.join("components")
}

pub fn component_file(dir: &Path, id: &str) -> Result<PathBuf> {
    let c = find_component(id)?;
    Ok(component_dir(dir).join(format!("{}.safetensors", c.id)))
}

pub fn component_part(dir: &Path, id: &str) -> Result<PathBuf> {
    let c = find_component(id)?;
    Ok(component_dir(dir).join(format!("{}.part", c.id)))
}

pub fn component_status(dir: &Path) -> Value {
    let mut map = serde_json::Map::new();
    let base = component_dir(dir);
    for c in COMPONENTS {
        let final_len = base
            .join(format!("{}.safetensors", c.id))
            .metadata()
            .ok()
            .filter(|m| m.is_file())
            .map(|m| m.len())
            .unwrap_or(0);
        let part_len = base
            .join(format!("{}.part", c.id))
            .metadata()
            .ok()
            .filter(|m| m.is_file())
            .map(|m| m.len())
            .unwrap_or(0);
        map.insert(
            c.id.to_string(),
            json!({
                "ready": final_len == c.bytes,
                "bytes": final_len,
                "partBytes": part_len,
            }),
        );
    }
    Value::Object(map)
}

pub fn discard_component(dir: &Path, id: &str) -> Result<()> {
    let final_path = component_file(dir, id)?;
    let part_path = component_part(dir, id)?;
    for path in [final_path, part_path] {
        if let Err(err) = std::fs::remove_file(path) {
            if err.kind() != std::io::ErrorKind::NotFound {
                return Err("共有部品を削除できませんでした。");
            }
        }
    }
    Ok(())
}

fn is_lora_tensor_name(key: &str) -> bool {
    let k = key.to_ascii_lowercase();
    k.contains(".lora_")
        || k.contains(".lora.")
        || k.contains("_lora.")
        || k.starts_with("lora_")
        || k.ends_with(".hada_w1_a")
        || k.ends_with(".hada_w1_b")
        || k.ends_with(".hada_w2_a")
        || k.ends_with(".hada_w2_b")
        || k.ends_with(".lokr_w1")
        || k.ends_with(".lokr_w1_a")
        || k.ends_with(".lokr_w1_b")
        || k.ends_with(".lokr_w2")
        || k.ends_with(".lokr_w2_a")
        || k.ends_with(".lokr_w2_b")
        || k.ends_with(".diff")
}

fn unsupported(h: &Header) -> Result<()> {
    if h.names().any(is_lora_tensor_name) {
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

fn flux2_variant(h: &Header) -> Option<&'static str> {
    if is_flux2(h) {
        match find_shape(h, "img_in.weight") {
            Some([3072, 128]) => Some("4b"),
            Some([4096, 128]) => Some("9b"),
            _ => None,
        }
    } else if is_qwen3_4b(h) {
        Some("4b")
    } else if is_qwen3_8b(h) {
        Some("9b")
    } else {
        None
    }
}

fn check_pair(format_id: &str, headers: &[(&Part, Header)]) -> Result<()> {
    if format_id == "flux2klein" {
        let base = headers
            .iter()
            .find(|(p, _)| p.role == "base")
            .map(|(_, h)| h);
        let enc = headers
            .iter()
            .find(|(p, _)| p.role == "encoder")
            .map(|(_, h)| h);
        if let (Some(base), Some(enc)) = (base, enc) {
            match find_shape(base, "img_in.weight") {
                Some([3072, 128]) if !is_qwen3_4b(enc) => {
                    return Err("FLUX.2 Klein 4B本体にはQwen3 4Bエンコーダが必要です。qwen_3_4b.safetensors を選んでください。");
                }
                Some([4096, 128]) if !is_qwen3_8b(enc) => {
                    return Err("FLUX.2 Klein 9B本体にはQwen3 8Bエンコーダが必要です。qwen_3_8b.safetensors 等を選んでください。");
                }
                _ => {}
            }
        }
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
    probe_for(raw, length, false)
}

pub fn probe_for(raw: &[u8], length: Option<u64>, flexible: bool) -> Result<Value> {
    let h = Header::parse(raw, length)?;
    unsupported(&h)?;
    let gguf = h.is_gguf();
    let ztsnr = has_key(&h, "ztsnr");
    let detected_pred = if has_key(&h, "edm_v") || has_key(&h, "edm_vpred.sigma_max") {
        Some("edm_v")
    } else if has_key(&h, "v_pred") || ztsnr {
        Some("v")
    } else {
        None
    };
    let vpred = detected_pred.is_some();
    let attach_markers = |out: &mut Value| {
        if let Some(p) = detected_pred {
            out["prediction"] = json!(p);
        }
        if ztsnr {
            out["ztsnr"] = json!(true);
        }
    };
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
        if !valid.is_empty() {
            let (first_f, first_p) = valid[0];
            let matches: Vec<Value> = valid
                .iter()
                .map(|(f, p)| json!({"format": f.id, "role": p.role}))
                .collect();
            let mut out = json!({
                "format": first_f.id,
                "role": first_p.role,
                "matches": matches,
                "size": h.size,
                "gguf": gguf,
                "vpred": vpred,
            });
            if let Some(variant) = flux2_variant(&h) {
                out["variant"] = json!(variant);
            }
            attach_markers(&mut out);
            return Ok(out);
        }
        if !flexible {
            return Err(first_err.unwrap());
        }
    }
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
    let mut out = json!({
        "format": "",
        "role": "",
        "matches": [],
        "size": h.size,
        "gguf": gguf,
        "vpred": vpred,
        "issues": issues,
    });
    attach_markers(&mut out);
    Ok(out)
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

fn active_parts(f: &Format, model: &Value) -> Vec<&'static Part> {
    let files = model.get("files").and_then(Value::as_object);
    f.parts
        .iter()
        .filter(|p| !p.optional || files.is_some_and(|map| map.contains_key(p.role)))
        .collect()
}

pub fn paths(dir: &Path, model: &Value) -> Result<Vec<PathBuf>> {
    let name = s(model, "id");
    let f = format(id(model))?;
    Ok(active_parts(f, model)
        .into_iter()
        .map(|p| dir.join(format!("{name}{}", suffix(p.role))))
        .collect())
}

// The storage sheet needs only metadata, never the multi-GB payloads.
pub(crate) fn inventory(dir: &Path, model: &Value) -> Result<(u64, Vec<&'static str>)> {
    let mut used = 0u64;
    let mut problems = Vec::new();
    let f = format(id(model))?;
    for (p, path) in active_parts(f, model).into_iter().zip(paths(dir, model)?) {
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
    let flexible = is_flexible(f.id);
    let parts = active_parts(f, model);
    let mut total = 0u64;
    let mut headers = Vec::with_capacity(parts.len());
    for (p, path) in parts.into_iter().zip(paths(dir, model)?) {
        if !path.is_file() {
            return Err(p.missing);
        }
        let h = Header::read(&path)?;
        unsupported(&h)?;
        if !flexible {
            let candidates = identify_all(&h);
            if !candidates.is_empty()
                && !candidates
                    .iter()
                    .any(|(found, part)| found.id == f.id && part.role == p.role)
            {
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
        headers.push((p, h));
    }
    if model["size"] != total {
        return Err("画像モデルの合計サイズが登録情報と一致しません。");
    }
    check_pair(f.id, &headers)?;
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
    let mut accepted = 0usize;
    for p in f.parts {
        let Some(file) = files.get(p.role) else {
            if p.optional {
                continue;
            }
            return Err(p.missing);
        };
        let size = file["size"].as_u64().filter(|&n| n > 0).ok_or(p.missing)?;
        if s(file, "fileName").is_empty() {
            return Err(p.missing);
        }
        total = total
            .checked_add(size)
            .ok_or("モデルサイズが大きすぎます。")?;
        model["files"][p.role] = json!({"fileName":file["fileName"],"size":size});
        accepted += 1;
    }
    if total != model["size"] || files.len() != accepted {
        return Err("ファイルの構成と合計サイズを確認してください。");
    }
    Ok(())
}

fn has_ascii_word(haystack: &str, needle: &str) -> bool {
    let bytes = haystack.as_bytes();
    let mut start = 0;
    while let Some(pos) = haystack[start..].find(needle) {
        let abs = start + pos;
        let end = abs + needle.len();
        let left_ok = abs == 0 || !bytes[abs - 1].is_ascii_alphanumeric();
        let right_ok = end == bytes.len() || !bytes[end].is_ascii_alphanumeric();
        if left_ok && right_ok {
            return true;
        }
        start = abs + 1;
    }
    false
}

fn has_step_hint(haystack: &str, digits: &str) -> bool {
    for sep in ["", "-", "_", " "] {
        for plural in ["", "s"] {
            let needle = format!("{digits}{sep}step{plural}");
            if has_ascii_word(haystack, &needle) {
                return true;
            }
        }
    }
    false
}

fn recommended_params(f: &Format, model: &Value) -> (u32, f64) {
    let mut parts = Vec::new();
    for v in [
        model["name"].as_str(),
        model["fileName"].as_str(),
        model["files"]["base"]["fileName"].as_str(),
    ] {
        if let Some(s) = v.filter(|s| !s.is_empty()) {
            parts.push(s.to_ascii_lowercase());
        }
    }
    let source = parts.join(" ");
    if !source.is_empty() {
        if has_ascii_word(&source, "schnell") || has_step_hint(&source, "4") {
            return (4, 1.0);
        }
        if source.contains("z-image-turbo")
            || source.contains("z_image_turbo")
            || source.contains("z image turbo")
            || source.contains("zimageturbo")
            || has_step_hint(&source, "8")
        {
            return (8, 1.0);
        }
        if has_ascii_word(&source, "turbo") {
            return (4, 1.0);
        }
        if has_ascii_word(&source, "lightning")
            || has_ascii_word(&source, "lcm")
            || has_ascii_word(&source, "hyper")
        {
            return (6, 1.5);
        }
    }
    (f.guide.steps, f.guide.cfg)
}

fn recommended_prediction(model: &Value) -> &'static str {
    match model["detectedPrediction"].as_str() {
        Some("v") => return "v",
        Some("edm_v") => return "edm_v",
        _ => {}
    }
    let mut parts = Vec::new();
    for v in [
        model["name"].as_str(),
        model["fileName"].as_str(),
        model["files"]["base"]["fileName"].as_str(),
    ] {
        if let Some(s) = v.filter(|s| !s.is_empty()) {
            parts.push(s.to_ascii_lowercase());
        }
    }
    let source = parts.join(" ");
    if source.contains("edm-v") || source.contains("edm_v") || source.contains("cosxl") {
        "edm_v"
    } else if source.contains("v-pred") || source.contains("v_pred") || has_ascii_word(&source, "vpred") {
        "v"
    } else {
        "auto"
    }
}

// Pre-populate per-model recommended steps/CFG/prediction when registering a format or
// distilled/v-pred variant whose defaults differ from SD 1.5's global 16 steps / CFG 7.
pub fn seed_default_settings(model: &mut Value, base_settings: &Value) -> Result<()> {
    if model["imageSettings"].is_object() {
        return Ok(());
    }
    let f = format(id(model))?;
    let (steps, cfg) = recommended_params(f, model);
    let prediction = recommended_prediction(model);
    if steps == 16 && (cfg - 7.0).abs() < f64::EPSILON && f.clip && prediction == "auto" {
        return Ok(());
    }
    let mut seeded = crate::picture::checked(base_settings)?;
    seeded["steps"] = json!(steps);
    seeded["cfg"] = json!(cfg);
    if prediction != "auto" {
        seeded["prediction"] = json!(prediction);
    }
    if !f.clip {
        seeded["clipSkip"] = json!(0);
    }
    model["imageSettings"] = seeded;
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
    (f.prepare_job)(f, model, job)
}

// All current families use the same C API with different input bindings.
// A format can supply a different builder without changing the picker or history.
fn stable_diffusion_cpp(f: &Format, model: &Value, job: &mut Value) -> Result<()> {
    job["imageBackend"] = json!("stable-diffusion.cpp");
    if let Some(pred) = model["detectedPrediction"].as_str().filter(|s| !s.is_empty()) {
        job["detectedPrediction"] = json!(pred);
    }
    job["imageInputs"] = Value::Array(
        active_parts(f, model)
            .into_iter()
            .map(|p| {
                json!({
                    "option":p.option,"suffix":suffix(p.role),"title":p.title
                })
            })
            .collect(),
    );
    Ok(())
}
