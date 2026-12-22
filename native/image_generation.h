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
#ifdef __linux__
    // Drop each stage's file pagecache when run_once releases it so finished
    // text-encoder and diffusion pages do not crowd out the next stage.
    setenv("SD_MMAP_FLAGS", "dontneed", 0);
#endif
    auto device = nagiSelectDevice(nagiComputeMode());
    const auto ram = nagiAvailableMiB();
    auto hostBudget = nagiMinimum(ram, nagiLiveAvailableMiB());
    auto gpuFree = nagiDeviceMiB(device, hostBudget);
    // The engine reserves 512 MiB of GPU memory for backend scratch buffers.
    if (gpuFree && *gpuFree <= 512) device = {};

    bool compactRetry = false;
    for (;;) {
        hostBudget = nagiMinimum(ram, nagiLiveAvailableMiB());
        gpuFree = nagiDeviceMiB(device, hostBudget);
        auto available = device.devices[0] ? nagiMinimum(hostBudget, gpuFree) : hostBudget;
        if (compactRetry) available = 0;
        const bool boost = hostBudget && (!device.devices[0] || gpuFree) && nagiPerformanceThreads();
        Option model(sd_ctx_opt_create(), sd_opt_free), gen(sd_img_gen_opt_create(), sd_opt_free);
        if (!picture.configure(model.get(), gen.get(), inputs, device, available, boost, compactRetry) ||
            !prepare(device, model.get())) return 2;

        struct Steps { const Progress& progress; } steps{progress};
        auto update = [](const sd_generation_progress_t* info, void* data) {
            if (!info || !info->stage || std::strcmp(info->stage, "sampling")) return;
            auto& s = *static_cast<Steps*>(data);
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
        // No pixels have been published. Even a late OOM (e.g. VAE decode)
        // can restart from the same seed on CPU, then with smaller tiles.
        if (status != SD_STATUS_OUT_OF_MEMORY || compactRetry)
            return ctx ? 4 : 3;
        compactRetry = !device.devices[0];
        result.reset();
        ctx.reset();
        device = {};
    }
}
} // namespace nagi_image
