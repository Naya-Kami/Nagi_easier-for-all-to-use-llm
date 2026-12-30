#pragma once

#include "image_options.h"
#include <functional>

namespace nagi_image {
using Prepare = std::function<bool(const NagiDevice&, sd_opt_t*)>;
using Progress = std::function<void(int, int)>;
using StageNotify = std::function<void(const char*)>;
using Result = std::unique_ptr<sd_result_t, decltype(&sd_result_free)>;

inline std::string sanitizeError(const char* raw) {
    if (!raw || !*raw) return {};
    std::string out;
    out.reserve(160);
    bool lastSpace = true;
    for (const unsigned char* p = reinterpret_cast<const unsigned char*>(raw); *p; ++p) {
        const unsigned char c = *p;
        if (c == '\r' || c == '\n' || c == '\t' || c == ' ') {
            if (!lastSpace) {
                out.push_back(' ');
                lastSpace = true;
            }
            continue;
        }
        if (c < 0x20 || c == 0x7f) continue;
        out.push_back(static_cast<char>(c));
        lastSpace = false;
        if (out.size() >= 200) break;
    }
    while (!out.empty() && out.back() == ' ') out.pop_back();
    // Avoid splitting a multi-byte UTF-8 sequence at the cap while preserving
    // complete trailing UTF-8 characters.
    if (!out.empty()) {
        size_t cont = 0;
        while (cont < out.size() && cont < 4 &&
               (static_cast<unsigned char>(out[out.size() - 1 - cont]) & 0xC0) == 0x80) {
            ++cont;
        }
        if (cont == out.size()) {
            out.clear();
        } else {
            const size_t leadIdx = out.size() - 1 - cont;
            const unsigned char lead = static_cast<unsigned char>(out[leadIdx]);
            size_t expected = 1;
            if ((lead & 0x80) == 0) expected = 1;
            else if ((lead & 0xE0) == 0xC0) expected = 2;
            else if ((lead & 0xF0) == 0xE0) expected = 3;
            else if ((lead & 0xF8) == 0xF0) expected = 4;
            else expected = 0;
            const size_t have = out.size() - leadIdx;
            if (expected == 0 || have < expected) {
                out.resize(leadIdx);
            }
        }
    }
    return out;
}

inline int generate(const NagiPicture& picture, const NagiImageInputs& inputs, Result& result,
                    const Prepare& prepare, const Progress& progress,
                    std::string* errorOut = nullptr, const StageNotify& onStage = {}) {
    using Option = std::unique_ptr<sd_opt_t, decltype(&sd_opt_free)>;
    // Linux/Android pagecache eviction (dontneed) is defaulted directly in
    // sd_no_swap.cmake's get_mmap_flags() patch to avoid multithreaded setenv().
    auto device = nagiSelectDevice(nagiGraphMode());
    const auto ram = nagiAvailableMiB();
    auto hostBudget = nagiMinimum(ram, nagiLiveAvailableMiB());
    auto gpuFree = nagiDeviceMiB(device, hostBudget);
    // The engine reserves 512 MiB of GPU memory for backend scratch buffers.
    if (gpuFree && *gpuFree <= 512) device = {};

    enum class Stage { Normal, CpuNormal, CpuCompact, CpuDisk };
    Stage stage = Stage::Normal;
    for (;;) {
        const bool compactRetry = (stage == Stage::CpuCompact);
        const bool diskFallback = (stage == Stage::CpuDisk);
        hostBudget = nagiMinimum(ram, nagiLiveAvailableMiB());
        gpuFree = nagiDeviceMiB(device, hostBudget);
        auto available = device.devices[0] ? nagiMinimum(hostBudget, gpuFree) : hostBudget;
        if (compactRetry || diskFallback) available = 0;
        const bool boost = !compactRetry && !diskFallback && hostBudget &&
                           (!device.devices[0] || gpuFree) && nagiPerformanceThreads();
        Option model(sd_ctx_opt_create(), sd_opt_free), gen(sd_img_gen_opt_create(), sd_opt_free);
        if (!picture.configure(model.get(), gen.get(), inputs, device, available, boost,
                               compactRetry, diskFallback) ||
            !prepare(device, model.get())) {
            if (errorOut && errorOut->empty()) *errorOut = sanitizeError(sd_get_last_error());
            return 2;
        }
        if (onStage) {
            if (compactRetry) onStage("cpu-compact");
            else if (diskFallback) onStage("cpu-disk");
        }

        struct Steps {
            const Progress& progress;
            const StageNotify& onStage;
            std::string lastStage;
        } steps{progress, onStage, {}};
        auto update = [](const sd_generation_progress_t* info, void* data) {
            if (!info || !info->stage) return;
            auto& s = *static_cast<Steps*>(data);
            if (std::strcmp(info->stage, "sampling") == 0) {
                s.progress(info->completed, info->total);
                return;
            }
            if (!s.onStage) return;
            if (std::strcmp(info->stage, "loading") == 0 ||
                std::strcmp(info->stage, "preparing") == 0 ||
                std::strcmp(info->stage, "vae_encode") == 0 ||
                std::strcmp(info->stage, "vae_decode") == 0) {
                if (s.lastStage != info->stage) {
                    s.lastStage = info->stage;
                    s.onStage(info->stage);
                }
            }
        };
        sd_ctx_t* raw = nullptr;
        auto status = sd_ctx_create(model.get(), &raw);
        std::unique_ptr<sd_ctx_t, decltype(&sd_ctx_free)> ctx(raw, sd_ctx_free);
        if (status == SD_STATUS_OK && ctx) {
            if (sd_ctx_set_progress_callback(raw, update, &steps, nullptr) != SD_STATUS_OK) {
                if (errorOut) *errorOut = sanitizeError(sd_get_last_error());
                return 3;
            }
            sd_result_t* output = nullptr;
            status = sd_generate_image(raw, gen.get(), &output);
            result.reset(output);
            if (status == SD_STATUS_OK && result && sd_result_get_image_count(output)) return 0;
        }
        const std::string err = sanitizeError(sd_get_last_error());
        if (errorOut && !err.empty()) *errorOut = err;

        const bool retryable =
            status == SD_STATUS_OUT_OF_MEMORY ||
            status == SD_STATUS_LOAD_FAILED ||
            status == SD_STATUS_GENERATION_FAILED;
        const bool hadGpu = (device.devices[0] != nullptr);
        if (status == SD_STATUS_CANCELLED) return ctx ? 4 : 3;

        if (hadGpu && stage == Stage::Normal) {
            stage = Stage::CpuNormal;
        } else if (retryable && (stage == Stage::Normal || stage == Stage::CpuNormal)) {
            stage = Stage::CpuCompact;
        } else if (retryable && stage == Stage::CpuCompact) {
            stage = Stage::CpuDisk;
        } else {
            return ctx ? 4 : 3;
        }
        result.reset();
        ctx.reset();
        device = {};
    }
}
} // namespace nagi_image
