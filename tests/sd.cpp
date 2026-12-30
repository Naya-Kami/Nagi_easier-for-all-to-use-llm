// Real SD library smoke test. Optional argument: a local SD 1.5 checkpoint.
#include "image_generation.h"
#include <charconv>
#include <cstdio>
#include <cstdlib>

static void require(bool ok, const char* what) {
    if (!ok) {
        std::fprintf(stderr, "failed: %s (%s)\n", what, sd_get_last_error());
        std::exit(1);
    }
}

// Replay settings from Android's image detail sheet without rebuilding.
// The app never reads environment variables.
static void replay(NagiPicture& p) {
    auto integer = [](const char* name, int& dst) {
        const char* value = std::getenv(name);
        if (!value) return;
        const char* end = value + std::strlen(value);
        const auto parsed = std::from_chars(value, end, dst);
        require(parsed.ec == std::errc{} && parsed.ptr == end, name);
    };
    integer("NAGI_STEPS", p.steps);
    integer("NAGI_SEED", p.seed);
    if (const char* cfg = std::getenv("NAGI_CFG")) {
        char* end = nullptr;
        p.cfg = std::strtof(cfg, &end);
        require(end != cfg && *end == '\0' && std::isfinite(p.cfg), "NAGI_CFG");
    }
    if (const char* text = std::getenv("NAGI_PROMPT")) p.prompt = text;
    if (const char* negative = std::getenv("NAGI_NEGATIVE")) p.negative = negative;
    if (const char* defaults = std::getenv("NAGI_AUTO")) {
        require(std::strcmp(defaults, "1") == 0, "NAGI_AUTO");
        p.clipSkip = 0;
        p.sampler = p.schedule = "auto";
    }
    if (const char* schedule = std::getenv("NAGI_SCHEDULE")) p.schedule = schedule;
    std::printf("settings %d x %d, steps %d, CFG %.1f, seed %d, %s, %s, CLIP skip %d\n",
                p.width, p.height, p.steps, p.cfg, p.seed,
                p.sampler.c_str(), p.schedule.c_str(), p.clipSkip);
}

int main(int argc, char** argv) {
    using Option = std::unique_ptr<sd_opt_t, decltype(&sd_opt_free)>;
    require(!NagiPicture::tileSize(768, {}, true), "unknown memory");
    require(!NagiPicture::tileSize(768, 4095, true), "limited memory");
    require(!NagiPicture::tileSize(768, 8192, false), "normal mode");
    if (sizeof(void*) >= 8) {
        for (int side = 256; side <= 2048; side += 64) {
            const int tile = NagiPicture::tileSize(side, 4096, true);
            require(tile >= 256 && tile <= std::min(side, 512) && !(tile % 64), "aligned VAE tile");
            // The engine places tiles at 50% target overlap and avoids
            // covering a pixel three times. Check all supported axis sizes.
            auto count = [side](int size) {
                return size == side ? 1 : 1 + std::max(1, 2 * (side - size) / size);
            };
            require(tile * count(tile) <= 256 * count(256), "no extra VAE work");
            require((tile - 128) * count(tile) + 128 >= side, "VAE overlap");
        }
    }
    NagiPicture p{512, 288, 4, 0, 0, 7.f, "auto", "auto", "watercolor blue origami crane", "blurry"};
    for (const auto sampler : {"auto","euler","euler_a","dpm++2m","dpm++2mv2","dpm++2m_sde",
                               "dpm++2m_sde_bt","dpm++2s_a","dpm2","heun","res_multistep",
                               "res_2s","er_sde","euler_a_cfg_pp","euler_cfg_pp","euler_ge",
                               "lcm","tcd","ddim_trailing","ipndm","ipndm_v","lms"}) {
        for (const auto schedule : {"auto","discrete","karras","exponential","ays","simple",
                                    "sgm_uniform","beta","smoothstep","kl_optimal",
                                    "bong_tangent","gits","lcm","flux","flux2","logit_normal"}) {
            Option model(sd_ctx_opt_create(), sd_opt_free), gen(sd_img_gen_opt_create(), sd_opt_free);
            p.sampler = sampler;
            p.schedule = schedule;
            p.clipSkip = 2;
            p.prediction = "v";
            p.rngType = "cuda";
            p.samplerRngType = "cpu";
            p.flowShift = 3.0f;
            p.eta = 0.5f;
            p.distilledGuidance = 3.5f;
            p.width = 1024;
            p.adapters={{"a.safetensors",0.8f},{"b.safetensors",1.25f},{"c.safetensors",.05f}};
            require(p.configure(model.get(), gen.get(), {{"model_path","model.safetensors"}}), "SD 1.5 generation options");
        }
    }
    for (const auto pred : {"auto","eps","v","edm_v","flow","flux_flow"}) {
        Option model(sd_ctx_opt_create(), sd_opt_free), gen(sd_img_gen_opt_create(), sd_opt_free);
        p.prediction = pred;
        require(p.configure(model.get(), gen.get(), {{"model_path","model.safetensors"}}), "prediction option");
    }
    {
        Option model(sd_ctx_opt_create(), sd_opt_free), gen(sd_img_gen_opt_create(), sd_opt_free);
        p.prediction = "invalid_pred";
        require(!p.configure(model.get(), gen.get(), {{"model_path","model.safetensors"}}), "reject invalid prediction");
        p.prediction = "auto";
    }
    for (const auto cm : {"off","fast","spectrum"}) {
        for (const auto wt : {"auto","none","q8_0","q5_K","q4_K","q4_0"}) {
            Option model(sd_ctx_opt_create(), sd_opt_free), gen(sd_img_gen_opt_create(), sd_opt_free);
            p.steps = 16;
            p.cache = cm;
            p.weightType = wt;
            p.flowShift = 3.0f;
            require(p.configure(model.get(), gen.get(), {{"model_path","model.safetensors"}}), "cache/weightType/flowShift option");
        }
    }
    {
        Option model(sd_ctx_opt_create(), sd_opt_free), gen(sd_img_gen_opt_create(), sd_opt_free);
        p.cache = "bad";
        require(!p.configure(model.get(), gen.get(), {{"model_path","model.safetensors"}}), "reject invalid cache");
        p.cache = "off";
        p.weightType = "bad";
        require(!p.configure(model.get(), gen.get(), {{"model_path","model.safetensors"}}), "reject invalid weightType");
        p.weightType = "auto";
        p.flowShift = 20.5f;
        require(!p.configure(model.get(), gen.get(), {{"model_path","model.safetensors"}}), "reject out-of-range flowShift");
        p.flowShift = 0.0f;
    }
    {
        Option model(sd_ctx_opt_create(), sd_opt_free), gen(sd_img_gen_opt_create(), sd_opt_free);
        p.adapters.clear();
        p.clipSkip = 0;
        require(!p.configure(model.get(),gen.get(),{}),"missing image input");
        require(!p.configure(model.get(),gen.get(),{{"unknown_path","x"}}),"unknown option");
        require(!p.configure(model.get(),gen.get(),{{"model_path","a"},{"diffusion_model_path","b"}}),"duplicate base");
        require(!p.configure(model.get(),gen.get(),{{"diffusion_model_path","a"},{"vae_path","b"},{"vae_path","c"}}),"duplicate aux");
        require(p.configure(model.get(),gen.get(),{{"diffusion_model_path","anima.model"},
            {"llm_path","anima.encoder"},{"vae_path","anima.vae"}}),"Anima/Z-Image/FLUX.2/Qwen-Image three-file options");
        require(p.configure(model.get(),gen.get(),{{"model_path","sd35.model"},
            {"clip_l_path","clip_l.safetensors"},{"clip_g_path","clip_g.safetensors"},
            {"t5xxl_path","t5xxl.safetensors"}}),"SD 3.5 four-file options");
        require(p.configure(model.get(),gen.get(),{{"diffusion_model_path","flux1.model"},
            {"clip_l_path","clip_l.safetensors"},{"t5xxl_path","t5xxl.safetensors"},
            {"vae_path","ae.safetensors"}}),"FLUX.1 four-file options");
        require(p.configure(model.get(),gen.get(),{{"diffusion_model_path","chroma.model"},
            {"t5xxl_path","t5xxl.safetensors"},{"vae_path","ae.safetensors"}}),"Chroma three-file options");
        std::puts("Multi-format diffusion/encoder/CLIP/T5/VAE bindings OK");
    }
    for (int n = 256; n <= 2048; n++) {
        require(NagiPicture::aligned(n)%64==0 && NagiPicture::aligned(n)>=n &&
                NagiPicture::aligned(n)-n<64, "alignment");
    }
    require(NagiPicture::validDimensions(832, 1216), "SDXL portrait valid");
    require(NagiPicture::validDimensions(1920, 1080), "FHD valid");
    require(NagiPicture::validDimensions(2048, 2048), "2048 square valid");
    require(!NagiPicture::validDimensions(2049, 256), "max edge enforced");
    require(!NagiPicture::validDimensions(255, 1024), "min edge enforced");
    const int64_t dims[] = {3,512,320};
    std::vector<unsigned char> data(512*320*3);
    for (size_t i=0; i<data.size(); i++) data[i]=(i*7+17)%251;
    auto tensor = sd_tensor_create(SD_TENSOR_U8, 3, dims, data.data(), data.size());
    require(tensor != nullptr,"U8 tensor");
    for (auto size : {std::pair{512,288},std::pair{501,303},std::pair{512,320},std::pair{449,257}}) {
        p.width = size.first;
        p.height = size.second;
        auto bytes = p.pixels(tensor);
        require(bytes.data && bytes.stride == 512*3 && bytes.width == p.width,"RGB view");
        std::vector<int32_t> colors(p.width);
        for (int y=0; y<p.height; y++) {
            int start = ((y+(320-p.height)/2)*512+(512-p.width)/2)*3;
            require(!std::memcmp(bytes.row(y), &data[start], p.width*3),"center crop");
            bytes.argbRow(y, colors.data());
            for (int x = 0; x < p.width; ++x) {
                uint32_t c = colors[x];
                const auto* src = data.data() + start + x*3;
                require((c >> 24) == 255 && ((c >> 16) & 255) == src[0] &&
                        ((c >> 8) & 255) == src[1] && (c & 255) == src[2], "Android ARGB");
            }
        }
    }
    p.width = 257;
    require(!p.pixels(tensor).data,"reject swapped shape");
    sd_tensor_free(tensor);

    // Phase-aware weight sizing and tight-RAM configuration (no hard refusal).
    {
        namespace fs = std::filesystem;
        const fs::path dir = fs::temp_directory_path() / "nagi-sd-noswap-test";
        fs::create_directories(dir);
        auto makeFile = [&](const char* name, size_t mib) {
            fs::path path = dir / name;
            std::ofstream out(path, std::ios::binary);
            std::string chunk(nagiMiB, '\0');
            for (size_t i = 0; i < mib; ++i) out.write(chunk.data(), static_cast<std::streamsize>(chunk.size()));
            return path.string();
        };
        const auto diff = makeFile("diff.safetensors", 6);
        const auto enc  = makeFile("enc.safetensors", 4);
        const auto vae  = makeFile("vae.safetensors", 1);
        const auto lora = makeFile("lora.safetensors", 1);
        const NagiImageInputs split{{"diffusion_model_path", diff}, {"llm_path", enc}, {"vae_path", vae}};
        const auto winfo = nagiImageWeights(split, {{lora, 0.8f}});
        require(winfo.totalMiB == 12 && winfo.peakPhaseMiB == 7 && winfo.loraMiB == 1,
                "split image model peak phase is smaller than total weights");

        NagiDevice cpu{};
        Option model(sd_ctx_opt_create(), sd_opt_free), gen(sd_img_gen_opt_create(), sd_opt_free);
        p = {512, 512, 4, 0, 0, 7.f, "auto", "auto", "test", "", {{lora, 0.8f}}};
        require(p.configure(model.get(), gen.get(), split, cpu, 512, false),
                "tight RAM configuration with forward LoRA, flash_attn_mode=auto, conv_direct_mode=auto");

        require(nagiImageQuantType({2048, 2048, 0}, 900, 0, true) == nullptr,
                "keep read-only weights eligible for Wi-Fi placement");
        Option compactModel(sd_ctx_opt_create(), sd_opt_free), compactGen(sd_img_gen_opt_create(), sd_opt_free);
        require(p.configure(compactModel.get(), compactGen.get(), split, cpu, 0, false, true),
                "CPU retry accepts 128px tiles and a single worker");
        Option diskModel(sd_ctx_opt_create(), sd_opt_free), diskGen(sd_img_gen_opt_create(), sd_opt_free);
        require(p.configure(diskModel.get(), diskGen.get(), split, cpu, 0, false, true, true),
                "CPU disk fallback accepts params_backend=disk with unquantized mmap, 128px tiles, and safe kernels");
        require(nagi_image::sanitizeError("  line1\r\n\tline2\n").compare("line1 line2") == 0,
                "sanitizeError collapses whitespace and newlines");
        require(nagi_image::sanitizeError("エラー").compare("エラー") == 0,
                "sanitizeError preserves complete trailing UTF-8 characters");
        require(nagi_image::sanitizeError("abc\xE3\x82").compare("abc") == 0,
                "sanitizeError trims incomplete trailing UTF-8 sequence");
        require(nagi_image::sanitizeError(nullptr).empty(),
                "sanitizeError handles null");
        require(nagiImageQuantType({1024, 1024, 0}, 256, 0) == nullptr,
                "do not quantize small image models");
        require(nagiImageQuantType({2048, 2048, 0}, {}, {}) == nullptr,
                "do not quantize when available memory is unknown");
        require(nagiImageQuantType({2048, 2048, 0}, 4096, 2048) == nullptr,
                "do not quantize when memory headroom is ample");
        require(std::strcmp(nagiImageQuantType({2048, 2048, 0}, 2048, 256), "q8_0") == 0,
                "use q8_0 when room is below 512 MiB");
        require(std::strcmp(nagiImageQuantType({2048, 2048, 0}, 1500, 0), "q8_0") == 0,
                "use q8_0 when peak stage exceeds available RAM");
        require(std::strcmp(nagiImageQuantType({2048, 2048, 0}, 1200, 0), "q5_K") == 0,
                "use q5_K when peak stage exceeds 1.5x available RAM");
        require(std::strcmp(nagiImageQuantType({2048, 2048, 0}, 900, 0), "q4_K") == 0,
                "use q4_K when peak stage exceeds 2x available RAM");
        require(std::strcmp(nagiImageQuantType({2048, 2048, 0}, 900, 0, false, false, true), "q8_0") == 0,
                "cap v-pred auto quantization at q8_0");
        require(std::strcmp(nagiImageQuantType({1024, 1024, 0}, 0, 0, false, true, false, true), "q4_K") == 0,
                "quantize small models to q4_K during CpuCompact retry");
        require(std::strcmp(nagiImageQuantType({1024, 1024, 0}, 0, 0, false, true, true, true), "q8_0") == 0,
                "cap v-pred quantization at q8_0 during CpuCompact retry");
        require(std::strcmp(nagiImageQuantType({6500, 6500, 0}, 7500, 1000, false, true), "q8_0") == 0,
                "use q8_0 on CPU when large model leaves under 1.5 GiB headroom");
        require(nagiImageQuantType({6500, 6500, 0}, 7500, 1000, false, false) == nullptr,
                "keep unquantized on GPU when room >= 512 MiB and peak <= available");
        {
            NagiPicture vp{512, 512, 20, 42, 0, 5.5f, "euler_a", "karras", "test", ""};
            vp.prediction = "v";
            vp.cfgRescale = 0.7f;
            vp.ztsnr = "on";
            Option vm(sd_ctx_opt_create(), sd_opt_free), vg(sd_img_gen_opt_create(), sd_opt_free);
            require(vp.configure(vm.get(), vg.get(), split, cpu, 900, false),
                    "v-pred with cfgRescale and manual ztsnr=on configures cleanly");
            vp.cfgRescale = 1.5f;
            require(!vp.configure(vm.get(), vg.get(), split, cpu, 900, false),
                    "reject out-of-range cfgRescale");
            vp.cfgRescale = 0.5f;
            vp.ztsnr = "invalid";
            require(!vp.configure(vm.get(), vg.get(), split, cpu, 900, false),
                    "reject invalid ztsnr mode");
        }

        if (auto dev = ggml_backend_dev_by_type(GGML_BACKEND_DEVICE_TYPE_CPU)) {
            NagiDevice mockGpu{{dev, nullptr}, "discrete"};
            Option gm(sd_ctx_opt_create(), sd_opt_free), gg(sd_img_gen_opt_create(), sd_opt_free);
            require(p.configure(gm.get(), gg.get(), split, mockGpu, 10, false),
                    "tight RAM GPU configuration accepts params_backend=CPU");
            require(sd_opt_set_string(gm.get(), "params_backend", "CPU") == 0,
                    "params_backend=CPU option accepted");
            require(sd_opt_set_string(gm.get(), "wtype", "q8_0") == 0,
                    "wtype=q8_0 option accepted");
            require(sd_opt_set_string(gm.get(), "wtype", "q5_K") == 0,
                    "wtype=q5_K option accepted");
            require(sd_opt_set_string(gm.get(), "wtype", "q4_K") == 0,
                    "wtype=q4_K option accepted");
            require(sd_opt_set_string(gm.get(), "wtype", "q4_0") == 0,
                    "wtype=q4_0 option accepted");
            require(sd_opt_set_string(gm.get(), "tensor_type_rules", "^first_stage_model\\.=f32,^vae\\.=f32") == 0,
                    "VAE preservation tensor_type_rules accepted");
        }

        std::error_code ec;
        fs::remove_all(dir, ec);
    }
    std::puts("SD 1.5 options, 769 dimensions, exact RGB crop and Android ARGB OK");
    if (argc >= 2) {
        p = {333, 257, 4, 123, 2, 6.5f, "dpm++2m", "karras", "blue origami crane", "text"};
        NagiImageInputs inputs{{"model_path",argv[1]}};
        if(argc == 8 && std::string(argv[5]) == "--anima") {
            inputs = {{"diffusion_model_path",argv[1]}, {"llm_path",argv[6]}, {"vae_path",argv[7]}};
            p.clipSkip = 0;
            p.sampler = p.schedule = "auto";
            p.cfg = 4.0f;
        } else if(argc>5) p.adapters.emplace_back(argv[5], argc>6?std::atof(argv[6]):.8f);
        if(argc>2) p.width=std::atoi(argv[2]);
        if(argc>3) p.height=std::atoi(argv[3]);
        replay(p);
        nagi_image::Result result(nullptr, sd_result_free);
        int completed = 0;
        int code = nagi_image::generate(p, inputs, result,
            [](const NagiDevice&, sd_opt_t*) { return true; },
            [&](int done, int total) {
                completed = done;
                std::printf("step %d / %d\n", done, total);
            });
        require(code == 0 && result, "generate");
        if (p.steps == 1) require(completed == 1, "one sampling step");
        auto out=p.pixels(sd_result_get_image(result.get(),0));
        require(out.data && out.width == p.width,"output");
        size_t rowBytes = p.width*3;
        std::printf("output %d x %d, RGB %zu bytes\n",p.width,p.height,rowBytes*p.height);
        if(argc>4) {
            auto f=std::fopen(argv[4],"wb");
            require(f,"open output");
            for (int y=0; y<p.height; y++)
                require(std::fwrite(out.row(y),1,rowBytes,f)==rowBytes,"write pixels");
            std::fclose(f);
        }
    }
}
