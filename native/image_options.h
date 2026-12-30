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

// Automatically compress oversized F32/F16/BF16 image weights on load when
// the peak stage exceeds available memory (or on CPU when headroom is modest,
// where Q8_0 halves RAM and unlocks AVX2/AVX-512 VNNI int8 SIMD).
// Already-quantized and FP8 weights stay untouched (enforced by sd_no_swap.cmake).
// For v-pred / edm_v checkpoints, auto-quantization caps at q8_0 so 4/5-bit
// quantization does not degrade velocity predictions.
inline const char* nagiImageQuantType(const NagiImageWeights& winfo,
                                      NagiMiB available, NagiMiB room, bool keepMapped = false,
                                      bool cpuOnly = false, bool preserveVPred = false,
                                      bool compactRetry = false) {
    // A type conversion replaces the immutable mapping with an anonymous
    // copy. Keep the source representation during distributed placement.
    if (keepMapped) return nullptr;
    if (compactRetry) {
        return preserveVPred ? "q8_0" : "q4_K";
    }
    if (!available || winfo.peakPhaseMiB < 1536) return nullptr;
    if (winfo.peakPhaseMiB > *available * 2) return preserveVPred ? "q8_0" : "q4_K";
    if (!preserveVPred && winfo.peakPhaseMiB * 2 > *available * 3) return "q5_K";
    if (winfo.peakPhaseMiB > *available || (room && *room < 512)) return "q8_0";
    if (cpuOnly && winfo.peakPhaseMiB >= 2048 && room && *room < 1536) return "q8_0";
    return nullptr;
}

// stable-diffusion.cpp aligns dimensions to each architecture's multiple
// (up to 64 for UNet models). Round up to 64, then take a centered crop.
struct NagiPicture {
    int width, height, steps, seed, clipSkip;
    float cfg;
    std::string sampler, schedule, prompt, negative;
    NagiAdapters adapters{};
    std::string prediction = "auto", rngType = "auto", samplerRngType = "auto";
    std::string cache = "off", weightType = "auto";
    float flowShift = 0.0f, eta = 0.0f, distilledGuidance = 0.0f;
    float cfgRescale = 0.0f;
    std::string ztsnr = "auto", detectedPrediction;
    static int aligned(int n) { return (n + 63) & ~63; }

    static bool validPrediction(const std::string& p) {
        return p.empty() || p == "auto" || p == "eps" || p == "v" ||
               p == "edm_v" || p == "flow" || p == "flux_flow";
    }

    static bool validRng(const std::string& r) {
        return r.empty() || r == "auto" || r == "cuda" || r == "cpu" || r == "std_default";
    }

    static bool validCache(const std::string& c) {
        return c.empty() || c == "off" || c == "fast" || c == "spectrum";
    }

    static bool validWeightType(const std::string& w) {
        return w.empty() || w == "auto" || w == "none" ||
               w == "q8_0" || w == "q5_K" || w == "q4_K" || w == "q4_0";
    }

    static bool validZtsnr(const std::string& z) {
        return z.empty() || z == "auto" || z == "on" || z == "off";
    }

    bool isVPred() const {
        if (prediction == "v" || prediction == "edm_v") return true;
        if (prediction.empty() || prediction == "auto")
            return detectedPrediction == "v" || detectedPrediction == "edm_v";
        return false;
    }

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

    static bool validDimensions(int w, int h) {
        return w >= 256 && w <= 2048 && h >= 256 && h <= 2048;
    }

    bool configure(sd_opt_t* model, sd_opt_t* gen, const NagiImageInputs& inputs,
                   const NagiDevice& device = {},
                   NagiMiB available = nagiAvailableMiB(), bool boost = false,
                   bool compactRetry = false, bool diskFallback = false) const {
        if (!gen || !bindImageInputs(model, inputs) || !validDimensions(width, height) ||
            steps < 1 || steps > 100 || clipSkip < 0 || clipSkip > 2 ||
            seed < 0 || !std::isfinite(cfg) || cfg < 1 || cfg > 15 ||
            !validPrediction(prediction) || !validRng(rngType) || !validRng(samplerRngType) ||
            !validCache(cache) || !validWeightType(weightType) || !validZtsnr(ztsnr) ||
            !std::isfinite(flowShift) || flowShift < 0.0f || flowShift > 20.0f ||
            !std::isfinite(eta) || eta < 0.0f || eta > 2.0f ||
            !std::isfinite(distilledGuidance) || distilledGuidance < 0.0f || distilledGuidance > 15.0f ||
            !std::isfinite(cfgRescale) || cfgRescale < 0.0f || cfgRescale > 1.0f)
            return false;
        if (adapters.size() > 3) return false;
        std::vector<sd_lora_t> loras;
        for (const auto& a : adapters) {
            if (a.first.empty() || !std::isfinite(a.second) || a.second < .05f || a.second > 2.f)
                return false;
            loras.push_back({false,a.second,a.first.c_str()});
        }
        if (!loras.empty() && sd_opt_set_loras(gen,"loras",loras.data(),loras.size())) return false;
        const auto winfo = nagiImageWeights(inputs, adapters);
        const auto room = nagiRemaining(available, winfo.totalMiB);
        const bool multiPhaseTight = available && winfo.totalMiB > *available;
        const bool tight = diskFallback || nagiDistributed() || (room && *room < 1024) || multiPhaseTight;
        // Disk fallback keeps weights unquantized so stable-diffusion.cpp can
        // zero-copy mmap directly from the file instead of allocating anonymous
        // conversion buffers in RAM.
        const bool keepMapped = nagiDistributed() && !compactRetry;
        const bool cpuOnly = !device.devices[0];
        const bool preserveVPred = isVPred();
        const char* wtype = nullptr;
        if (!diskFallback) {
            if (compactRetry) {
                wtype = nagiImageQuantType(winfo, available, room, false, true, preserveVPred, true);
            } else if ((weightType == "q8_0" || weightType == "q5_K" ||
                        weightType == "q4_K" || weightType == "q4_0") && !keepMapped) {
                wtype = weightType.c_str();
            } else if (weightType != "none") {
                wtype = nagiImageQuantType(winfo, available, room, keepMapped, cpuOnly, preserveVPred, false);
            }
        }
        // Keep VAE tensors in their native floating-point precision when wtype
        // compresses UNet/DiT/text-encoder weights (sd_no_swap prevents inflation).
        const char* tensorRules = wtype ? "^first_stage_model\\.=f32,^vae\\.=f32" : nullptr;
        // On normal GPU runs keep the original model mmap eligible for CPU
        // access. Only enable the engine's disk parameter backend on the final
        // CPU last-resort fallback.
        const bool hostParams = !diskFallback && device.devices[0] && tight;
        const bool diskParams = diskFallback && !device.devices[0];
        const bool compact = compactRetry || diskFallback;
        int w = aligned(width), h = aligned(height);
        // Avoid materializing full attention matrices, im2col scratch buffers,
        // and full-size VAE buffers whenever supported by the backend.
        const bool large = w * h > 512 * 512;
        const bool vaeTile = compact || large || (tight && (w > 256 || h > 256));
        const int tileW = compact ? 128 : tileSize(w, room, large && boost);
        const int tileH = compact ? 128 : tileSize(h, room, large && boost);
        const char* attnMode = diskFallback ? "off" : "auto";
        const char* convMode = diskFallback ? "off" : "auto";
        // Use physical core count for dense SIMD/GEMM to avoid SMT contention.
        // Keep compact retry multi-threaded (up to 4 cores) so on-load
        // quantization and sampling stay responsive; reserve 1 thread for the
        // final disk fallback.
        const unsigned baseThreads = nagiComputeThreads();
        const unsigned threads = diskFallback ? 1u
                               : compactRetry ? std::min(baseThreads, 4u)
                                              : baseThreads;
        const bool customPrediction = !prediction.empty() && prediction != "auto";
        const char* modelArgs = (ztsnr == "on") ? "ztsnr=1" : (ztsnr == "off") ? "ztsnr=0" : nullptr;
        std::string sampleArgs;
        if (cfgRescale > 0.0f) {
            // Locale-independent fixed formatting for cfg_rescale in [0, 1].
            const int milli = static_cast<int>(std::lround(cfgRescale * 1000.0f));
            const int clamped = std::max(0, std::min(1000, milli));
            sampleArgs = "cfg_rescale=" + std::to_string(clamped / 1000) + ".";
            const int frac = clamped % 1000;
            if (frac < 100) sampleArgs.push_back('0');
            if (frac < 10) sampleArgs.push_back('0');
            sampleArgs += std::to_string(frac);
        }
        // Step-skipping cache requires enough steps to warm up cleanly.
        const char* cacheMode = nullptr;
        if (cache == "fast" && steps >= 6) cacheMode = "easycache";
        else if (cache == "spectrum" && steps >= 8) cacheMode = "spectrum";
        // Pin computation to the selected device, and let the engine run even
        // when RAM is tight while minimizing avoidable memory overhead.
        return !(sd_opt_set_string(model, "backend", device.backend()) ||
                 (diskParams && sd_opt_set_string(model, "params_backend", "disk")) ||
                 (hostParams && sd_opt_set_string(model, "params_backend", "CPU")) ||
                 (wtype && sd_opt_set_string(model, "wtype", wtype)) ||
                 (tensorRules && sd_opt_set_string(model, "tensor_type_rules", tensorRules)) ||
                 (modelArgs && sd_opt_set_string(model, "model_args", modelArgs)) ||
                 (customPrediction && sd_opt_set_string(model, "prediction", prediction.c_str())) ||
                 (!rngType.empty() && rngType != "auto" && sd_opt_set_string(model, "rng_type", rngType.c_str())) ||
                 (!samplerRngType.empty() && samplerRngType != "auto" && sd_opt_set_string(model, "sampler_rng_type", samplerRngType.c_str())) ||
                 sd_opt_set_int(model, "n_threads", threads) ||
                 sd_opt_set_bool(model, "enable_mmap", true) ||
                 sd_opt_set_bool(model, "run_once", true) ||
                 sd_opt_set_int(model, "conditioning_cache_size", 0) ||
                 sd_opt_set_string(model, "flash_attn_mode", attnMode) ||
                 sd_opt_set_string(model, "conv_direct_mode", convMode) ||
                 (tight && !loras.empty() && sd_opt_set_string(model, "lora_apply_mode", "forward")) ||
                 (tight && sd_opt_set_bool(model, "disable_prefetch", true)) ||
                 (tight && sd_opt_set_bool(model, "batched_cfg", false)) ||
                 (vaeTile && sd_opt_set_bool(gen, "vae_tiling.enabled", true)) ||
                 (tileW && sd_opt_set_int(gen, "vae_tiling.tile_size_w", tileW)) ||
                 (tileH && sd_opt_set_int(gen, "vae_tiling.tile_size_h", tileH)) ||
                 (cacheMode && sd_opt_set_string(gen, "cache.mode", cacheMode)) ||
                 (!sampleArgs.empty() && sd_opt_set_string(gen, "sample.args", sampleArgs.c_str())) ||
                 (flowShift > 0.0f && sd_opt_set_float(gen, "sample.flow_shift", flowShift)) ||
                 (eta > 0.0f && sd_opt_set_float(gen, "sample.eta", eta)) ||
                 (distilledGuidance > 0.0f && sd_opt_set_float(gen, "sample.guidance.distilled_guidance", distilledGuidance)) ||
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
        if (!validDimensions(width, height)) return {};
        int w = aligned(width), h = aligned(height);
        if (!t || sd_tensor_type(t) != SD_TENSOR_U8 || sd_tensor_rank(t) != 3 ||
            sd_tensor_dim(t, 0) != 3 || sd_tensor_dim(t, 1) != w || sd_tensor_dim(t, 2) != h ||
            sd_tensor_byte_size(t) != size_t(w) * size_t(h) * 3) return {};
        auto src = static_cast<const unsigned char*>(sd_tensor_data(t));
        if (!src) return {};
        int left = (w - width) / 2, top = (h - height) / 2;
        return {src + (top * w + left) * 3, w * 3, width};
    }
};
