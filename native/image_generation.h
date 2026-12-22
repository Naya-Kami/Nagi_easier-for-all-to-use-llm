#pragma once

#include "image_options.h"
#include <condition_variable>
#include <functional>
#include <mutex>
#include <thread>

namespace nagi_image {
using Prepare = std::function<bool(const NagiDevice&, sd_opt_t*)>;
using Progress = std::function<void(int, int)>;
using Result = std::unique_ptr<sd_result_t, decltype(&sd_result_free)>;

inline bool isHostMemoryError(const char* message) {
    if (!message || !*message) return false;
    return std::strstr(message, "without OS swap") != nullptr ||
           std::strstr(message, "host weight limit") != nullptr ||
           std::strstr(message, "host memory") != nullptr;
}

inline int generate(const NagiPicture& picture, const NagiImageInputs& inputs, Result& result,
                    const Prepare& prepare, const Progress& progress) {
    using Option = std::unique_ptr<sd_opt_t, decltype(&sd_opt_free)>;
    const auto initial = nagiSampleMemory();
    NagiMemoryGuard guard;
    guard.init(initial);
    const auto winfo = nagiImageWeights(inputs, picture.adapters);
    auto device = nagiSelectDevice(nagiComputeMode());
    const auto ram = nagiAvailableMiB();
    auto safeRam = nagiNoSwapRamMiB(initial);
    auto gpuFree = nagiDeviceMiB(device, nagiMinimum(ram, safeRam));
    // The engine reserves 512 MiB of GPU memory for backend scratch buffers.
    if (gpuFree && *gpuFree <= 512) device = {};

    for (;;) {
        safeRam = nagiNoSwapRamMiB();
        gpuFree = nagiDeviceMiB(device, nagiMinimum(ram, safeRam));
        if (!nagiImageFitsPhysicalMemory(winfo, device, safeRam, gpuFree)) {
            if (device.devices[0] && std::strcmp(device.kind, "integrated") == 0 &&
                nagiImageFitsPhysicalMemory(winfo, {}, safeRam, {})) {
                device = {};
                continue;
            }
            return 6;
        }
        const auto hostBudget = nagiMinimum(ram, safeRam);
        const auto available = device.devices[0] ? nagiMinimum(hostBudget, gpuFree) : hostBudget;
        const bool boost = hostBudget && (!device.devices[0] || gpuFree) && nagiPerformanceThreads();
        Option model(sd_ctx_opt_create(), sd_opt_free), gen(sd_img_gen_opt_create(), sd_opt_free);
        if (!picture.configure(model.get(), gen.get(), inputs, device, available, boost, safeRam, gpuFree) ||
            !prepare(device, model.get())) return 2;

        // The library invokes progress synchronously on the executing thread.
        // A lightweight monitor also polls every 100 ms so spikes during long
        // steps cancel generation before the OS swaps gigabytes to SSD.
        struct Steps {
            const Progress& progress;
            NagiMemoryGuard& guard;
            sd_ctx_t* ctx = nullptr;
            bool sampled = false;
        } steps{progress, guard};
        auto update = [](const sd_generation_progress_t* info, void* data) {
            if (!info || !info->stage) return;
            auto& s = *static_cast<Steps*>(data);
            if (s.ctx && s.guard.poll(100)) {
                sd_cancel_generation(s.ctx, SD_CANCEL_ALL);
                return;
            }
            if (std::strcmp(info->stage, "sampling")) return;
            if (info->completed > 0) s.sampled = true;
            s.progress(info->completed, info->total);
        };
        sd_ctx_t* raw = nullptr;
        auto status = sd_ctx_create(model.get(), &raw);
        std::unique_ptr<sd_ctx_t, decltype(&sd_ctx_free)> ctx(raw, sd_ctx_free);
        if (status == SD_STATUS_OK && ctx) {
            steps.ctx = raw;
            if (sd_ctx_set_progress_callback(raw, update, &steps, nullptr) != SD_STATUS_OK) return 3;
            std::mutex monMutex;
            std::condition_variable monCv;
            bool monStop = false;
            std::thread monitor([&] {
                std::unique_lock<std::mutex> lock(monMutex);
                while (!monCv.wait_for(lock, std::chrono::milliseconds(100), [&] { return monStop; })) {
                    if (guard.poll(0)) {
                        sd_cancel_generation(raw, SD_CANCEL_ALL);
                        break;
                    }
                }
            });
            sd_result_t* output = nullptr;
            status = sd_generate_image(raw, gen.get(), &output);
            {
                std::lock_guard<std::mutex> lock(monMutex);
                monStop = true;
            }
            monCv.notify_one();
            monitor.join();
            result.reset(output);
            if (guard.aborted()) {
                result.reset();
                return 6;
            }
            if (status == SD_STATUS_OK && result && sd_result_get_image_count(output)) return 0;
        }
        if (guard.aborted() || guard.poll(0)) {
            result.reset();
            return 6;
        }
        // A GPU can run out of memory when the graph is first allocated.
        // Retry only that case, before completing a step, and only if CPU
        // physical RAM can hold the job without swapping to SSD.
        if (!device.devices[0] || status != SD_STATUS_OUT_OF_MEMORY || steps.sampled) {
            if (status == SD_STATUS_OUT_OF_MEMORY && isHostMemoryError(sd_get_last_error()))
                return 6;
            return ctx ? 4 : 3;
        }
        result.reset();
        ctx.reset();
        device = {};
    }
}
} // namespace nagi_image
