#pragma once

#include "performance.h"
#include <gguf.h>
#include <llama.h>
#include <memory>
#include <string>
#include <vector>

// Each job pays the repacking cost again. Only the longest replies can
// amortize it. Budget for a full extra copy and leave 1 GiB for other work.
inline bool nagiCanRepack(bool boost, int budget, uint64_t modelMiB, NagiMiB room) {
    return sizeof(void*) >= 8 && boost && budget >= 1024 && modelMiB && room &&
           *room >= 1024 && *room - 1024 >= modelMiB;
}

// Scale context window with available memory so longer chats stay coherent
// on capable machines while constrained devices keep the compact 2048 window.
inline int nagiChatContextLimit(int trainCtx, NagiMiB room) {
    int cap = 2048;
    if (sizeof(void*) >= 8 && room) {
        if (*room >= 3072) cap = 8192;
        else if (*room >= 1024) cap = 4096;
    }
    return trainCtx > 0 ? std::min(cap, trainCtx) : cap;
}

// Cap thinking tokens on small models so reasoning improves accuracy without
// starving the visible reply or looping indefinitely.
inline int nagiThoughtBudget(int budget) {
    const int half = std::max(96, budget / 2);
    return std::min(half, 384);
}

struct NagiGpuPlan {
    int layers = 0;
    uint64_t cpuBytes = 0;
    bool knownCpuBytes = false;
};

// llama.cpp places the output layer first, then consecutive blocks from the
// end. Sum real tensor sizes: quantization and expert counts can vary by block.
// Count non-block tensors with the output except CPU-only input tables.
inline NagiGpuPlan nagiPlanFittingLayers(const gguf_context* meta, uint64_t budgetBytes) {
    const auto arch = gguf_find_key(meta, "general.architecture");
    if (arch < 0 || gguf_get_kv_type(meta, arch) != GGUF_TYPE_STRING) return {};
    const std::string key = std::string(gguf_get_val_str(meta, arch)) + ".block_count";
    const auto count = gguf_find_key(meta, key.c_str());
    if (count < 0 || gguf_get_kv_type(meta, count) != GGUF_TYPE_UINT32) return {};
    const auto blocks = gguf_get_val_u32(meta, count);
    if (!blocks || blocks > gguf_get_n_tensors(meta) || blocks > INT32_MAX - 1) return {};

    std::vector<uint64_t> bytes(blocks + 1);
    uint64_t cpuOnly = 0;
    const bool tied = gguf_find_tensor(meta, "output.weight") < 0;
    for (int64_t i = 0; i < gguf_get_n_tensors(meta); ++i) {
        const char* name = gguf_get_tensor_name(meta, i);
        const uint64_t size = gguf_get_tensor_size(meta, i);
        if (!std::strcmp(name, "per_layer_token_embd.weight") ||
            (!tied && !std::strcmp(name, "token_embd.weight"))) {
            cpuOnly += size;
            continue;
        }
        uint32_t layer = blocks;
        if (!std::strncmp(name, "blk.", 4)) {
            const auto n = std::from_chars(name + 4, name + std::strlen(name), layer);
            if (n.ec != std::errc{} || *n.ptr != '.' || layer >= blocks) return {};
        }
        bytes[layer] += size;
    }
    // Missing blocks make the file layout ambiguous. Do not count them as
    // zero-cost layers or accidentally skip past an unrecognized tensor.
    if (std::find(bytes.begin(), bytes.end(), 0) != bytes.end()) return {};
    int layers = 0;
    uint64_t remainingCpu = cpuOnly;
    for (auto it = bytes.rbegin(); it != bytes.rend(); ++it) {
        if (*it <= budgetBytes) {
            budgetBytes -= *it;
            ++layers;
        } else {
            for (; it != bytes.rend(); ++it) remainingCpu += *it;
            break;
        }
    }
    return {layers, remainingCpu, true};
}

inline int nagiFittingLayers(const gguf_context* meta, uint64_t budgetBytes) {
    return nagiPlanFittingLayers(meta, budgetBytes).layers;
}

inline NagiGpuPlan nagiGpuPlan(const std::string& path, uint64_t modelMiB, uint64_t loraMiB,
                               NagiMiB freeMiB, bool integrated = false) {
    if (!freeMiB) return {-1, 0, false}; // No driver estimate: retain the usual GPU attempt.
    // Leave room for KV cache, compute buffers and driver/WDDM overhead so
    // dedicated VRAM does not spill into shared system RAM or pagefile.sys.
    uint64_t reserve = 0;
    if (integrated) {
#ifdef __APPLE__
        reserve = std::max<uint64_t>(768, *freeMiB / 5);
#else
        reserve = std::max<uint64_t>(1024, *freeMiB / 4);
        // Non-Apple integrated Vulkan copies weights into writable shared RAM;
        // prefer read-only mmap on CPU when headroom is too tight.
        if (*freeMiB <= reserve + 512) return {0, 0, false};
#endif
    } else {
#ifdef _WIN32
        constexpr uint64_t minReserve = 1024;
#else
        constexpr uint64_t minReserve = 768;
#endif
        reserve = std::max<uint64_t>(minReserve, *freeMiB / 5);
    }
    if (*freeMiB <= reserve || *freeMiB - reserve <= loraMiB) return {0, 0, false};
    const uint64_t budget = *freeMiB - reserve - loraMiB;
    if (modelMiB && modelMiB <= budget) return {-1, 0, false};

    // Only inspect the GGUF directory for constrained GPUs. No weight data is
    // read or allocated here; the metadata is gone before the real load.
    std::unique_ptr<gguf_context, decltype(&gguf_free)> meta(
        gguf_init_from_file(path.c_str(), {true, nullptr}), gguf_free);
    return meta ? nagiPlanFittingLayers(meta.get(), budget * nagiMiB) : NagiGpuPlan{};
}

inline int nagiGpuLayers(const std::string& path, uint64_t modelMiB, uint64_t loraMiB,
                         NagiMiB freeMiB, bool integrated = false) {
    return nagiGpuPlan(path, modelMiB, loraMiB, freeMiB, integrated).layers;
}

// Compute the host-RAM weight footprint in MiB as a sizing hint. Integrated GPUs
// share physical RAM, while discrete GPUs hold offloaded layers in dedicated VRAM.
inline uint64_t nagiChatHostWeightMiB(const std::string& path, uint64_t modelMiB, uint64_t loraMiB,
                                      const NagiDevice& device, const NagiGpuPlan& plan,
                                      NagiMiB availRam) {
    if (!device.devices[0] || !plan.layers || std::strcmp(device.kind, "discrete") != 0)
        return modelMiB + loraMiB;
    if (plan.layers > 0 && plan.knownCpuBytes)
        return plan.cpuBytes / nagiMiB + (plan.cpuBytes % nagiMiB != 0) + loraMiB;
    if (plan.layers < 0) {
        // Full discrete offload keeps only untied CPU-only embedding tables in RAM.
        if (!availRam || modelMiB <= *availRam) return 0;
        std::unique_ptr<gguf_context, decltype(&gguf_free)> meta(
            gguf_init_from_file(path.c_str(), {true, nullptr}), gguf_free);
        if (!meta) return 0;
        const auto full = nagiPlanFittingLayers(meta.get(), UINT64_MAX);
        return full.knownCpuBytes
            ? full.cpuBytes / nagiMiB + (full.cpuBytes % nagiMiB != 0)
            : 0;
    }
    return modelMiB + loraMiB;
}

inline NagiMiB nagiGpuRoom(NagiMiB before, NagiMiB after, uint64_t modelMiB,
                           uint64_t loraMiB, int layers) {
    // Vulkan without memory-budget support reports the entire heap on
    // both calls. Bound the second reading by the expected full upload.
    if (layers < 0) after = nagiMinimum(after, nagiRemaining(before, modelMiB));
    return nagiRemaining(after, loraMiB);
}

inline bool nagiReduceContextMemory(llama_context_params& cp, bool allowCompactCache) {
    if (cp.n_batch > 32) {
        cp.n_batch = cp.n_ubatch = cp.n_batch > 128 ? 128 : cp.n_batch > 64 ? 64 : 32;
        return true;
    }
    // Leave the model, retained turns and reply budget intact. llama.cpp
    // checks head dimensions and Flash Attention support when creating a
    // quantized KV cache. Step down F16 -> Q8_0 -> Q4_0 only when allocation fails.
    if (!allowCompactCache) return false;
    if (cp.type_k == GGML_TYPE_F16 && cp.type_v == GGML_TYPE_F16) {
        cp.type_k = cp.type_v = GGML_TYPE_Q8_0;
        return true;
    }
    if (cp.type_k == GGML_TYPE_Q8_0 && cp.type_v == GGML_TYPE_Q8_0) {
        cp.type_k = cp.type_v = GGML_TYPE_Q4_0;
        return true;
    }
    return false;
}

// After the ordinary retries, shrink the physical microbatch down to one
// token. Keep logical prompt chunks, context length and reply budget intact.
inline bool nagiReduceMicrobatch(llama_context_params& cp) {
    if (cp.n_ubatch <= 1) return false;
    cp.n_ubatch = cp.n_ubatch > 8 ? 8 : cp.n_ubatch > 2 ? 2 : 1;
    return true;
}

inline llama_context* nagiCreateContext(llama_model* model, llama_context_params& cp,
                                        size_t tokens, unsigned budget, NagiMiB room,
                                        bool boost, bool allowCompactCache = false,
                                        bool proactiveCompactCache = false) {
    // Trim history against the full model limit first. This job only needs
    // space for the retained prompt and its requested reply.
    cp.n_ctx = std::min<size_t>(cp.n_ctx, tokens + budget);
    cp.n_threads = cp.n_threads_batch = nagiComputeThreads();
    cp.n_seq_max = 1;
    cp.n_outputs_max = 1; // Only the last prompt token produces sampling logits.
    // Single-sequence chat never needs full-context storage for SWA layers.
    cp.swa_full = false;
    cp.n_batch = cp.n_ubatch = nagiPromptBatch(tokens, room, boost);
    if (room && *room < 128) cp.n_ubatch = std::min(cp.n_ubatch, 8u);
    if (proactiveCompactCache && room &&
        cp.type_k == GGML_TYPE_F16 && cp.type_v == GGML_TYPE_F16) {
        if (*room < 384) {
            for (ggml_type kv : {GGML_TYPE_Q8_0, GGML_TYPE_Q4_0}) {
                auto compact = cp;
                compact.type_k = compact.type_v = kv;
                if (auto* ctx = llama_init_from_model(model, compact)) {
                    cp = compact;
                    return ctx;
                }
            }
        } else if (*room < 1024) {
            auto compact = cp;
            compact.type_k = compact.type_v = GGML_TYPE_Q8_0;
            if (auto* ctx = llama_init_from_model(model, compact)) {
                cp = compact;
                return ctx;
            }
        }
    }
    const auto original = cp;
    do {
        if (auto* ctx = llama_init_from_model(model, cp)) return ctx;
        // Available memory can change between the estimate and allocation.
    } while (nagiReduceContextMemory(cp, allowCompactCache));
    // Quantized caches can be unsupported. Also retry the original type.
    while (nagiReduceMicrobatch(cp)) {
        auto small = cp;
        small.type_k = original.type_k;
        small.type_v = original.type_v;
        do {
            if (auto* ctx = llama_init_from_model(model, small)) {
                cp = small;
                return ctx;
            }
        } while (nagiReduceContextMemory(small, allowCompactCache));
    }
    return nullptr;
}
