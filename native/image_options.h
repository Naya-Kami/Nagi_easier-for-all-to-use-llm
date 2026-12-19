#pragma once
#include <stable-diffusion.h>
#include "adapters.h"

#include <algorithm>
#include <cmath>
#include <cstring>
#include <memory>
#include <string>
#include <thread>
#include <vector>

// Role and engine-option mapping comes from the image format registry in Rust.
// No filenames from a document provider are passed to the inference engine.
using NagiImageInputs = std::vector<std::pair<std::string, std::string>>;
inline bool bindImageInputs(sd_opt_t* model, const NagiImageInputs& inputs) {
    if (!model || inputs.empty()) return false;
    bool haveBase = false;
    std::vector<std::string> seen;
    for (const auto& part : inputs) {
        const auto& key = part.first;
        if (std::find(seen.begin(), seen.end(), key) != seen.end()) return false;
        seen.push_back(key);
        if (key == "model_path" || key == "diffusion_model_path") {
            if (haveBase) return false;
            haveBase = true;
        } else if (key != "clip_l_path" && key != "clip_g_path" && key != "t5xxl_path" &&
                   key != "llm_path" && key != "vae_path") {
            return false;
        }
        if (part.second.empty() || sd_opt_set_string(model, key.c_str(), part.second.c_str()))
            return false;
    }
    return haveBase;
}

// stable-diffusion.cpp aligns dimensions to each architecture's multiple
// (up to 64 for UNet models). Round up to 64, then take a centered crop.
struct NagiPicture {
    int width, height, steps, seed, clipSkip;
    float cfg;
    std::string sampler, schedule, prompt, negative;
    NagiAdapters adapters{};
    static int aligned(int n) { return (n + 63) & ~63; }

    bool configure(sd_opt_t* model, sd_opt_t* gen, const NagiImageInputs& inputs) const {
        if (!gen || !bindImageInputs(model, inputs) || width < 256 || width > 1024 || height < 256 ||
            height > 1024 || steps < 1 || steps > 100 || clipSkip < 0 || clipSkip > 2 ||
            seed < 0 || !std::isfinite(cfg) || cfg < 1 || cfg > 15) return false;
        if (adapters.size() > 3) return false;
        std::vector<sd_lora_t> loras;
        for (const auto& a : adapters) {
            if (a.first.empty() || !std::isfinite(a.second) || a.second < .05f || a.second > 2.f)
                return false;
            loras.push_back({false,a.second,a.first.c_str()});
        }
        if (!loras.empty() && sd_opt_set_loras(gen,"loras",loras.data(),loras.size())) return false;
        int w = aligned(width), h = aligned(height);
        unsigned threads = std::max(1u, std::min(4u, std::thread::hardware_concurrency()));
        // Avoid materializing the full attention matrix and full-size VAE for
        // larger canvases. Leave the engine defaults intact for small images.
        bool large = w * h > 512 * 512;
        return !(sd_opt_set_int(model, "n_threads", threads) ||
                 sd_opt_set_bool(model, "enable_mmap", true) ||
                 (large && sd_opt_set_bool(model, "diffusion_flash_attn", true)) ||
                 (large && sd_opt_set_bool(gen, "vae_tiling.enabled", true)) ||
                 sd_opt_set_string(gen, "prompt", prompt.c_str()) ||
                 sd_opt_set_string(gen, "negative_prompt", negative.c_str()) ||
                 sd_opt_set_int(gen, "width", w) || sd_opt_set_int(gen, "height", h) ||
                 sd_opt_set_int(gen, "seed", seed) || sd_opt_set_int(gen, "sample.steps", steps) ||
                 sd_opt_set_float(gen, "sample.guidance.txt_cfg", cfg) ||
                 (clipSkip && sd_opt_set_int(gen, "clip_skip", clipSkip)) ||
                 (sampler != "auto" && sd_opt_set_string(gen, "sample.method", sampler.c_str())) ||
                 (schedule != "auto" && sd_opt_set_string(gen, "sample.scheduler", schedule.c_str())));
    }

    std::vector<unsigned char> pixels(const sd_tensor_t* t) const {
        if (width < 256 || width > 1024 || height < 256 || height > 1024) return {};
        int w = aligned(width), h = aligned(height);
        if (!t || sd_tensor_type(t) != SD_TENSOR_U8 || sd_tensor_rank(t) != 3 ||
            sd_tensor_dim(t, 0) != 3 || sd_tensor_dim(t, 1) != w || sd_tensor_dim(t, 2) != h ||
            sd_tensor_byte_size(t) != size_t(w * h * 3)) return {};
        auto src = static_cast<const unsigned char*>(sd_tensor_data(t));
        if (!src) return {};
        std::vector<unsigned char> out(width * height * 3);
        int left = (w - width) / 2, top = (h - height) / 2;
        for (int y = 0; y < height; y++)
            std::memcpy(out.data() + y * width * 3, src + ((y + top) * w + left) * 3, width * 3);
        return out;
    }
};
