#pragma once
#include <stable-diffusion.h>
#include "adapters.h"
#include "compute.h"
#include "performance.h"

#include <algorithm>
#include <cmath>
#include <cstring>
#include <memory>
#include <string>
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

// Borrow the generated tensor until sd_result_free. Cropped rows still
// have the original stride, so neither platform needs a second RGB image.
struct NagiRgbView {
    const unsigned char* data = nullptr;
    int stride = 0, width = 0;

    const unsigned char* row(int y) const { return data + y * stride; }

    void argbRow(int y, int32_t* dst) const {
        const auto* src = row(y);
        for (int x = 0; x < width; ++x, src += 3)
            dst[x] = 0xff000000u | (src[0] << 16) | (src[1] << 8) | src[2];
    }
};

// With run_once=true and prefetch disabled under pressure, split image models
// release each stage (text encoder -> diffusion -> VAE) before loading the next.
struct NagiImageWeights {
    uint64_t totalMiB = 0;
    uint64_t peakPhaseMiB = 0;
    uint64_t loraMiB = 0;
};

inline NagiImageWeights nagiImageWeights(const NagiImageInputs& inputs,
                                         const NagiAdapters& adapters) {
    uint64_t bundled = 0, diffusion = 0, textEncoder = 0, vae = 0, lora = 0;
    for (const auto& input : inputs) {
        const uint64_t mib = nagiFileMiB(input.second);
        const auto& key = input.first;
        if (key == "model_path") bundled += mib;
        else if (key == "diffusion_model_path") diffusion += mib;
        else if (key == "vae_path") vae += mib;
        else textEncoder += mib;
    }
    for (const auto& a : adapters) lora += nagiFileMiB(a.first);
    NagiImageWeights out;
    out.loraMiB = lora;
    out.totalMiB = bundled + diffusion + textEncoder + vae + lora;
    if (bundled > 0) {
        out.peakPhaseMiB = std::max(bundled, textEncoder) + lora;
    } else {
        out.peakPhaseMiB = std::max({textEncoder + lora, diffusion + lora, vae});
    }
    return out;
}

// Check whether the largest single stage can stay in physical RAM (+ discrete
// VRAM when a dedicated GPU is selected) without thrashing or swapping to SSD.
inline bool nagiImageFitsPhysicalMemory(const NagiImageWeights& weights,
                                        const NagiDevice& device,
                                        NagiMiB safeRam,
                                        NagiMiB gpuFree) {
    if (!safeRam || weights.peakPhaseMiB == 0) return true;
    const uint64_t minWork = std::min<uint64_t>(256, std::max<uint64_t>(64, weights.peakPhaseMiB / 8));
    if (device.devices[0] && std::strcmp(device.kind, "discrete") == 0) {
        const uint64_t minHost = std::min<uint64_t>(192, minWork);
        if (*safeRam < minHost) return false;
        if (!gpuFree) return true;
        const uint64_t usableVram = *gpuFree > 512 ? *gpuFree - 512 : 0;
        const uint64_t totalCap = usableVram > UINT64_MAX - *safeRam ? UINT64_MAX : *safeRam + usableVram;
        return weights.peakPhaseMiB + minWork <= totalCap;
    }
    const uint64_t capacity = (device.devices[0] && gpuFree) ? std::min(*safeRam, *gpuFree) : *safeRam;
    return weights.peakPhaseMiB + minWork <= capacity;
}

// stable-diffusion.cpp aligns dimensions to each architecture's multiple
// (up to 64 for UNet models). Round up to 64, then take a centered crop.
struct NagiPicture {
    int width, height, steps, seed, clipSkip;
    float cfg;
    std::string sampler, schedule, prompt, negative;
    NagiAdapters adapters{};
    static int aligned(int n) { return (n + 63) & ~63; }

    // The engine normally decodes overlapping 256 px tiles. With ample
    // memory, cover each axis with fewer tiles. Keep at least 128 px of
    // overlap and never exceed the untiled 512 x 512 working size.
    static int tileSize(int side, NagiMiB room, bool boost) {
        if (sizeof(void*) < 8 || !boost || !room || *room < 4096) return 0;
        if (side <= 512) return side;
        constexpr int overlap = 128, stride = 512 - overlap;
        const int count = (side - overlap + stride - 1) / stride;
        const int total = side + overlap * (count - 1);
        return aligned((total + count - 1) / count);
    }

    bool configure(sd_opt_t* model, sd_opt_t* gen, const NagiImageInputs& inputs,
                   const NagiDevice& device = {},
                   NagiMiB available = nagiAvailableMiB(), bool boost = false,
                   NagiMiB safeRam = {}, NagiMiB gpuFree = {}) const {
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
        const auto winfo = nagiImageWeights(inputs, adapters);
        const auto effectiveAvail = nagiMinimum(available, safeRam);
        const auto room = nagiRemaining(effectiveAvail, winfo.totalMiB);
        const bool multiPhaseTight = safeRam && winfo.totalMiB > *safeRam;
        const bool tight = (room && *room < 1024) || multiPhaseTight;
        int w = aligned(width), h = aligned(height);
        // Avoid materializing the full attention matrix and full-size VAE for
        // larger canvases or whenever physical RAM is tight.
        const bool large = w * h > 512 * 512;
        const bool flashAttn = large || tight;
        const bool vaeTile = large || (tight && (w > 256 || h > 256));
        const int tileW = tileSize(w, room, large && boost);
        const int tileH = tileSize(h, room, large && boost);
        std::string maxRamStr;
        if (safeRam && *safeRam > 0) {
            const uint64_t capMiB = *safeRam > 512 ? *safeRam - 256 : std::max<uint64_t>(1, (*safeRam * 3) / 4);
            maxRamStr = nagiFormatGiB(capMiB);
        }
        std::string maxVramStr;
        if (device.devices[0] && std::strcmp(device.kind, "integrated") == 0 && safeRam && *safeRam > 0) {
            const uint64_t unifiedMiB = gpuFree ? std::min(*gpuFree, *safeRam) : *safeRam;
            if (unifiedMiB > 0) {
                const uint64_t capMiB = unifiedMiB > 512 ? unifiedMiB - 256 : std::max<uint64_t>(1, (unifiedMiB * 3) / 4);
                maxVramStr = nagiFormatGiB(capMiB);
            }
        }
        // Pin computation to the selected device, but allow the engine to
        // manage weight placement within physical RAM. Each worker generates one image.
        return !(sd_opt_set_string(model, "backend", device.backend()) ||
                 sd_opt_set_int(model, "n_threads", nagiThreads()) ||
                 sd_opt_set_bool(model, "enable_mmap", true) ||
                 sd_opt_set_bool(model, "run_once", true) ||
                 sd_opt_set_int(model, "conditioning_cache_size", 0) ||
                 (!maxRamStr.empty() && sd_opt_set_string(model, "max_ram", maxRamStr.c_str())) ||
                 (!maxVramStr.empty() && sd_opt_set_string(model, "max_vram", maxVramStr.c_str())) ||
                 (tight && sd_opt_set_bool(model, "disable_prefetch", true)) ||
                 (tight && sd_opt_set_bool(model, "batched_cfg", false)) ||
                 (flashAttn && sd_opt_set_bool(model, "diffusion_flash_attn", true)) ||
                 (vaeTile && sd_opt_set_bool(gen, "vae_tiling.enabled", true)) ||
                 (tileW && sd_opt_set_int(gen, "vae_tiling.tile_size_w", tileW)) ||
                 (tileH && sd_opt_set_int(gen, "vae_tiling.tile_size_h", tileH)) ||
                 sd_opt_set_string(gen, "prompt", prompt.c_str()) ||
                 sd_opt_set_string(gen, "negative_prompt", negative.c_str()) ||
                 sd_opt_set_int(gen, "width", w) || sd_opt_set_int(gen, "height", h) ||
                 sd_opt_set_int(gen, "seed", seed) || sd_opt_set_int(gen, "sample.steps", steps) ||
                 sd_opt_set_float(gen, "sample.guidance.txt_cfg", cfg) ||
                 (clipSkip && sd_opt_set_int(gen, "clip_skip", clipSkip)) ||
                 (sampler != "auto" && sd_opt_set_string(gen, "sample.method", sampler.c_str())) ||
                 (schedule != "auto" && sd_opt_set_string(gen, "sample.scheduler", schedule.c_str())));
    }

    NagiRgbView pixels(const sd_tensor_t* t) const {
        if (width < 256 || width > 1024 || height < 256 || height > 1024) return {};
        int w = aligned(width), h = aligned(height);
        if (!t || sd_tensor_type(t) != SD_TENSOR_U8 || sd_tensor_rank(t) != 3 ||
            sd_tensor_dim(t, 0) != 3 || sd_tensor_dim(t, 1) != w || sd_tensor_dim(t, 2) != h ||
            sd_tensor_byte_size(t) != size_t(w * h * 3)) return {};
        auto src = static_cast<const unsigned char*>(sd_tensor_data(t));
        if (!src) return {};
        int left = (w - width) / 2, top = (h - height) / 2;
        return {src + (top * w + left) * 3, w * 3, width};
    }
};
