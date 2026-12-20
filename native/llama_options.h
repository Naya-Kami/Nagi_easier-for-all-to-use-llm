#pragma once

#include "performance.h"
#include <llama.h>

inline llama_context* nagiCreateContext(llama_model* model, llama_context_params& cp,
                                        ggml_backend_dev_t gpu, size_t tokens) {
    cp.n_threads = cp.n_threads_batch = nagiThreads();
    cp.n_batch = cp.n_ubatch = 128;
    if (sizeof(void*) >= 8 && tokens > 128 && nagiPerformanceThreads()) {
        const char* value = std::getenv("NAGI_HEADROOM_MIB");
        size_t room = value ? std::strtoul(value, nullptr, 10) : 0;
        if (gpu) {
            // The selected GPU has already loaded its share of the weights.
            size_t freeBytes = 0, totalBytes = 0;
            ggml_backend_dev_memory(gpu, &freeBytes, &totalBytes);
            room = std::min(room, freeBytes / (1024 * 1024));
        }
        cp.n_batch = cp.n_ubatch = nagiPromptBatch(tokens, room);
    }
    auto* ctx = llama_init_from_model(model, cp);
    if (!ctx && cp.n_batch > 128) {
        // Available memory can change between the estimate and allocation.
        cp.n_batch = cp.n_ubatch = 128;
        ctx = llama_init_from_model(model, cp);
    }
    return ctx;
}
