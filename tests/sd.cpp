// Real SD library smoke test. Optional argument: a local SD 1.5 checkpoint.
#include "image_options.h"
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
    std::printf("settings %d x %d, steps %d, CFG %.1f, seed %d, %s, %s, CLIP skip %d\n",
                p.width, p.height, p.steps, p.cfg, p.seed,
                p.sampler.c_str(), p.schedule.c_str(), p.clipSkip);
}

int main(int argc, char** argv) {
    using Option = std::unique_ptr<sd_opt_t, decltype(&sd_opt_free)>;
    NagiPicture p{512, 288, 4, 0, 0, 7.f, "auto", "auto", "watercolor blue origami crane", "blurry"};
    for (const auto sampler : {"auto","euler","euler_a","dpm++2m","dpm++2m_sde","heun"}) {
        for (const auto schedule : {"auto","discrete","karras","exponential"}) {
            Option model(sd_ctx_opt_create(), sd_opt_free), gen(sd_img_gen_opt_create(), sd_opt_free);
            p.sampler = sampler;
            p.schedule = schedule;
            p.clipSkip = 2;
            p.width = 1024;
            p.adapters={{"a.safetensors",0.8f},{"b.safetensors",1.25f},{"c.safetensors",.05f}};
            require(p.configure(model.get(), gen.get(), {{"model_path","model.safetensors"}}), "SD 1.5 generation options");
        }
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
    for (int n = 256; n <= 1024; n++) {
        require(NagiPicture::aligned(n)%64==0 && NagiPicture::aligned(n)>=n &&
                NagiPicture::aligned(n)-n<64, "alignment");
    }
    const int64_t dims[] = {3,512,320};
    std::vector<unsigned char> data(512*320*3);
    for (size_t i=0; i<data.size(); i++) data[i]=(i*7+17)%251;
    auto tensor = sd_tensor_create(SD_TENSOR_U8, 3, dims, data.data(), data.size());
    require(tensor != nullptr,"U8 tensor");
    for (auto size : {std::pair{512,288},std::pair{501,303},std::pair{512,320},std::pair{449,257}}) {
        p.width = size.first;
        p.height = size.second;
        auto bytes = p.pixels(tensor);
        require(bytes.size()==size_t(p.width*p.height*3),"RGB size");
        for (int y=0; y<p.height; y++) {
            int start = ((y+(320-p.height)/2)*512+(512-p.width)/2)*3;
            require(!std::memcmp(&bytes[y*p.width*3],&data[start],p.width*3),"center crop");
        }
    }
    p.width = 257;
    require(p.pixels(tensor).empty(),"reject swapped shape");
    sd_tensor_free(tensor);
    std::puts("SD 1.5 options, 769 dimensions, exact RGB crop OK");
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
        Option model(sd_ctx_opt_create(), sd_opt_free), gen(sd_img_gen_opt_create(), sd_opt_free);
        require(p.configure(model.get(),gen.get(),inputs),"configure");
        sd_ctx_t* ctx=nullptr;
        require(sd_ctx_create(model.get(),&ctx)==SD_STATUS_OK && ctx,"create");
        sd_result_t* result=nullptr;
        require(sd_generate_image(ctx,gen.get(),&result)==SD_STATUS_OK && result,"generate");
        sd_ctx_free(ctx);
        auto out=p.pixels(sd_result_get_image(result,0));
        require(out.size()==size_t(p.width*p.height*3),"output");
        std::printf("output %d x %d, RGB %zu bytes\n",p.width,p.height,out.size());
        if(argc>4) {
            auto f=std::fopen(argv[4],"wb");
            require(f && std::fwrite(out.data(),1,out.size(),f)==out.size(),"write pixels");
            std::fclose(f);
        }
        sd_result_free(result);
    }
}
