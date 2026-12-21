#pragma once

#include "image_options.h"
#include <functional>

namespace nagi_image {
using Prepare = std::function<bool(const NagiDevice&, sd_opt_t*)>;
using Progress = std::function<void(int, int)>;
using Result = std::unique_ptr<sd_result_t, decltype(&sd_result_free)>;

inline int generate(const NagiPicture& picture, const NagiImageInputs& inputs, Result& result,
                    const Prepare& prepare, const Progress& progress) {
    using Option = std::unique_ptr<sd_opt_t, decltype(&sd_opt_free)>;
    auto device = nagiSelectDevice(nagiComputeMode());
    const auto ram = nagiAvailableMiB();
    const auto gpuFree = nagiDeviceMiB(device, ram);
    // The engine reserves 512 MiB of GPU memory for backend scratch buffers.
    if (gpuFree && *gpuFree <= 512) device = {};

    for (;;) {
        const auto available = device.devices[0] ? nagiMinimum(ram, gpuFree) : ram;
        const bool boost = ram && (!device.devices[0] || gpuFree) && nagiPerformanceThreads();
        Option model(sd_ctx_opt_create(), sd_opt_free), gen(sd_img_gen_opt_create(), sd_opt_free);
        if (!picture.configure(model.get(), gen.get(), inputs, device, available, boost) ||
            !prepare(device, model.get())) return 2;

        // The library invokes progress synchronously on the executing thread.
        struct Steps {
            const Progress& progress;
            bool sampled = false;
        } steps{progress};
        auto update = [](const sd_generation_progress_t* info, void* data) {
            if (!info || !info->stage || std::strcmp(info->stage, "sampling")) return;
            auto& s = *static_cast<Steps*>(data);
            if (info->completed > 0) s.sampled = true;
            s.progress(info->completed, info->total);
        };
        sd_ctx_t* raw = nullptr;
        auto status = sd_ctx_create(model.get(), &raw);
        std::unique_ptr<sd_ctx_t, decltype(&sd_ctx_free)> ctx(raw, sd_ctx_free);
        if (status == SD_STATUS_OK && ctx) {
            if (sd_ctx_set_progress_callback(raw, update, &steps, nullptr) != SD_STATUS_OK) return 3;
            sd_result_t* output = nullptr;
            status = sd_generate_image(raw, gen.get(), &output);
            result.reset(output);
            if (status == SD_STATUS_OK && result && sd_result_get_image_count(output)) return 0;
        }
        // A GPU can run out of memory when the graph is first allocated.
        // Retry only that case, before completing a step. Keep every input,
        // adapter, seed and generation setting, and release this attempt first.
        if (!device.devices[0] || status != SD_STATUS_OUT_OF_MEMORY || steps.sampled)
            return ctx ? 4 : 3;
        result.reset();
        device = {};
    }
}
} // namespace nagi_image
