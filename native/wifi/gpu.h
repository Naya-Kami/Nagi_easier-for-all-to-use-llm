#pragma once
#include "../performance.h"
#include "planner.h"
#include <ggml-alloc.h>
#include <memory>
#include <vector>

namespace wifi {
using GgmlContext = std::unique_ptr<ggml_context, decltype(&ggml_free)>;
using Buffer = std::unique_ptr<ggml_backend_buffer, decltype(&ggml_backend_buffer_free)>;

// Each immutable suffix lives once on the selected device. The rest of the
// matrix can remain on the CPU without allocating a second GPU-sized RAM copy.
struct GpuBlock {
    uint64_t& reserved;
    uint64_t bytes = 0;
    std::vector<uint8_t> metadata;
    GgmlContext context{nullptr, ggml_free};
    Buffer buffer{nullptr, ggml_backend_buffer_free};
    ggml_tensor* tensor = nullptr;

    explicit GpuBlock(uint64_t& total) : reserved(total), metadata(ggml_tensor_overhead()+256) {}
    ~GpuBlock() { reserved -= bytes; }
    void write(const uint8_t* data, size_t offset, size_t size) {
        // Bound the driver's temporary upload buffer for local mappings too.
        while (size) {
            const auto count = std::min<size_t>(nagiMiB, size);
            ggml_backend_tensor_set(tensor, data, offset, count);
            data += count;
            offset += count;
            size -= count;
        }
    }
};

// Use the normal ggml Vulkan or Metal backend. The graph is entirely local
// and constructed from validated dimensions. Only data crosses the network.
class Gpu {
    std::unique_ptr<ggml_backend, decltype(&ggml_backend_free)> backend{nullptr, ggml_backend_free};
    std::unique_ptr<ggml_gallocr, decltype(&ggml_gallocr_free)> scratch{nullptr, ggml_gallocr_free};
    NagiDevice choice;
    uint64_t ceiling = 0;
    std::vector<float> output;
    std::vector<uint8_t> metadata;

    static size_t batchSize(uint64_t k, uint64_t m, uint64_t values = maxValues) {
        return std::min<uint64_t>({4096, values/k, values/m, (1ull<<31)/(k*m)});
    }

    uint64_t available(uint64_t ram) const {
        if (!choice.devices[0]) return 0;
        auto free = nagiGpuMiB(choice.devices[0]);
        if (!free) return 0;
        const uint64_t reserve = 512;
        const auto bytes = *free > reserve ? (*free-reserve)*nagiMiB : 0;
        return integrated() ? std::min(ram, bytes) : bytes;
    }

public:
    uint64_t reserved = 0;
    bool integrated() const { return !std::strcmp(choice.kind, "integrated"); }

    void start(const char* mode, uint64_t ram) {
#ifdef NAGI_WIFI_GPU
        if (!std::strcmp(mode, "cpu")) return;
        auto resetAll = [&]() {
            ceiling = 0;
            metadata.clear();
            scratch.reset();
            backend.reset();
            choice = {};
        };
        try {
            choice = nagiSelectDevice(mode);
            if (!available(ram)) { resetAll(); return; }
            backend.reset(ggml_backend_dev_init(choice.devices[0], nullptr));
            if (!backend) { resetAll(); return; }
            scratch.reset(ggml_gallocr_new(ggml_backend_get_default_buffer_type(backend.get())));
            if (!scratch) { resetAll(); return; }
            metadata.resize(ggml_graph_overhead_custom(8, false) + ggml_tensor_overhead()*2 + 1024);
            ceiling = available(ram);
        } catch (...) { resetAll(); }
#else
        (void)mode;
        (void)ram;
#endif
    }
    uint64_t room(uint64_t ram) const {
        if (ceiling <= reserved) return 0;
        return std::min(ceiling-reserved, available(ram));
    }

    std::unique_ptr<GpuBlock> allocate(ggml_type type, uint32_t k, uint32_t m,
                                       uint32_t n, uint64_t limit) {
        if (!m || !backend || !scratch) return {};
        try {
            auto block = std::make_unique<GpuBlock>(reserved);
            block->context.reset(ggml_init({block->metadata.size(), block->metadata.data(), true}));
            if (!block->context) return {};
            auto* w = ggml_new_tensor_2d(block->context.get(), type, k, m);
            block->tensor = w;
            // Check the operation before committing VRAM or requesting an upload.
            GgmlContext ctx(ggml_init({metadata.size(), metadata.data(), true}), ggml_free);
            if (!ctx) return {};
            const auto cols = std::min<size_t>(n, batchSize(k, m));
            if (!cols) return {};
            auto* x = ggml_new_tensor_2d(ctx.get(), GGML_TYPE_F32, k, cols);
            auto* y = ggml_mul_mat(ctx.get(), w, x);
            if (!ggml_backend_supports_op(backend.get(), y)) return {};
            const size_t size = ggml_backend_buft_get_alloc_size(
                ggml_backend_get_default_buffer_type(backend.get()), w);
            if (size > limit || size > ggml_backend_get_max_size(backend.get())) return {};
            block->buffer.reset(ggml_backend_alloc_ctx_tensors(block->context.get(), backend.get()));
            if (!block->buffer) return {};
            const size_t actual = ggml_backend_buffer_get_size(block->buffer.get());
            if (actual > limit) return {};
            ggml_backend_buffer_set_usage(block->buffer.get(), GGML_BACKEND_BUFFER_USAGE_WEIGHTS);
            block->bytes = actual;
            reserved += actual;
            return block;
        } catch (...) { return {}; }
    }

    bool multiply(GpuBlock& block, const float* x, float* dst, size_t pitch, size_t cols, uint64_t values) {
        const auto k = size_t(block.tensor->ne[0]), m = size_t(block.tensor->ne[1]);
        const size_t chunkCols = batchSize(k, m, values);
        if (!chunkCols) return false;
        for (size_t first = 0; first < cols; first += chunkCols) {
            const auto n = std::min(cols-first, chunkCols);
            GgmlContext ctx(ggml_init({metadata.size(), metadata.data(), true}), ggml_free);
            if (!ctx) return false;
            auto* input = ggml_new_tensor_2d(ctx.get(), GGML_TYPE_F32, k, n);
            auto* out = ggml_mul_mat(ctx.get(), block.tensor, input);
            ggml_set_input(input);
            ggml_set_output(out);
            auto* graph = ggml_new_graph_custom(ctx.get(), 8, false);
            ggml_build_forward_expand(graph, out);
            if (!ggml_gallocr_alloc_graph(scratch.get(), graph)) return false;
            ggml_backend_tensor_set(input, x+first*k, 0, n*k*sizeof(float));
            if (ggml_backend_graph_compute(backend.get(), graph) != GGML_STATUS_SUCCESS) return false;
            if (pitch == m) {
                float* direct = dst + first*pitch;
                ggml_backend_tensor_get(out, direct, 0, n*m*sizeof(float));
                for (size_t idx = 0, total = n*m; idx < total; ++idx)
                    if (!(direct[idx] >= -1e30f && direct[idx] <= 1e30f)) return false;
            } else {
                if (output.size() < n*m) output.resize(n*m);
                ggml_backend_tensor_get(out, output.data(), 0, n*m*sizeof(float));
                for (size_t j = 0; j < n; ++j) {
                    const float* row = output.data()+j*m;
                    for (size_t i = 0; i < m; ++i)
                        if (!(row[i] >= -1e30f && row[i] <= 1e30f)) return false;
                    std::copy_n(row, m, dst+(first+j)*pitch);
                }
            }
        }
        return true;
    }
};
} // namespace wifi
