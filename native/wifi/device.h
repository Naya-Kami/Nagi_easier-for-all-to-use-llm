#pragma once
#include "channel.h"
#include "gpu.h"
#include "parallel.h"
#include "protocol.h"

namespace wifi {
inline double micros(Clock::time_point start) {
    return std::max(1., duration<double, std::micro>(Clock::now()-start).count());
}

inline Capacity capacityFrom(const Report& r) {
    return {uint64_t(r.ramKiB)*1024, uint64_t(r.vramKiB)*1024, uint64_t(r.budgetKiB)*1024,
            double(std::clamp(r.cpuRate, 1u, 100000000u)), double(std::min(r.gpuRate, 100000000u))};
}

struct Part {
    ggml_type type;
    uint32_t k, rows;
    std::unique_ptr<GpuBlock> gpu;
    uint32_t cpuRows() const { return rows - (gpu ? uint32_t(gpu->tensor->ne[1]) : 0); }
    size_t cpuBytes() const { return ggml_row_size(type, k)*cpuRows(); }
    uint64_t bytes() const { return cpuBytes() + (gpu ? gpu->bytes : 0); }
};

// One per inference job or authenticated helper session. Every Part must be
// destroyed before its Device so the backend outlives the cached GPU blocks.
struct Device {
    Cpu cpu;
    Gpu gpu;
    Lane gpuLane;
    double cpuRate, gpuRate = 0;
    const bool local;
    Clock::time_point nextCheck{};
    uint64_t ram = 0;
    bool low = false;

    void refresh(bool force = false) {
        if (!force && Clock::now() < nextCheck) return;
        const auto live = nagiLiveAvailableMiB();
        const auto free = local ? nagiMinimum(live, nagiAvailableMiB()) : live;
        low = live && *live < 128;
        const uint64_t mib = free.value_or(512);
        ram = mib > 256 ? (mib-256)*nagiMiB : 0;
        nextCheck = Clock::now()+milliseconds(500);
    }

    Device(const char* mode, bool host, unsigned threads)
        : cpu(threads), cpuRate(cpu.threads*1500.), local(host) {
        refresh();
        if (low) return;
        // Use the same small product on both engines. Exclude thread startup
        // and shader compilation. Real model timings refine both estimates.
        try {
            constexpr size_t width = 512, cols = 16;
            std::vector<float> data(width*width, 0.01f), out(width*cols);
            const auto* weights = reinterpret_cast<const uint8_t*>(data.data());
            auto measure = [](size_t w, size_t c, auto product, double fallback) {
                if (!product()) return fallback;
                const auto start = Clock::now();
                if (!product()) return fallback;
                return std::max(1., double(w)*w*c/micros(start));
            };
            cpuRate = measure(width, cols, [&] {
                return cpu.multiply(GGML_TYPE_F32, width, width, cols, weights,
                                    data.data(), out.data(), width);
            }, cpuRate);

            gpu.start(mode, ram);
            const auto room = gpu.room(ram);
            if (!room) return;
            const size_t gpuWidth = room >= (16ull << 20) ? 1024 : width;
            const size_t gpuCols = room >= (16ull << 20) ? 32 : cols;
            std::vector<float> gpuData(gpuWidth*gpuWidth, 0.01f), gpuOut(gpuWidth*gpuCols);
            const auto* gpuWeights = reinterpret_cast<const uint8_t*>(gpuData.data());
            auto block = gpu.allocate(GGML_TYPE_F32, uint32_t(gpuWidth), uint32_t(gpuWidth), uint32_t(gpuCols), room);
            if (!block) {
                // A backend may support the actual model type but not F32.
                gpuRate = cpuRate;
                return;
            }
            block->write(gpuWeights, 0, gpuData.size()*sizeof(float));
            gpuRate = measure(gpuWidth, gpuCols, [&] {
                return gpu.multiply(*block, gpuData.data(), gpuOut.data(), gpuWidth, gpuCols, batchValues(ram));
            }, 0);
        } catch (...) {
            // CPU execution remains available if sampling or the driver fails.
            gpuRate = 0;
        }
    }

    Capacity capacity(uint64_t budget = 16384*nagiMiB, bool fresh = false) {
        refresh(fresh);
        if (gpu.integrated()) budget = std::min(budget, ram);
        const uint64_t video = gpuRate && !low ? gpu.room(ram) : 0;
        return {ram, video, budget, cpuRate, gpuRate};
    }

    Report report(uint64_t budget, double elapsed = 0, bool retryCpu = false) {
        auto c = capacity(budget);
        auto kib = [](uint64_t bytes) { return uint32_t(std::min<uint64_t>(bytes/1024, UINT32_MAX)); };
        return {kib(c.ram), kib(c.vram), kib(c.budget), uint32_t(std::clamp(cpuRate,1.,1e8)),
                uint32_t(std::clamp(gpuRate,0.,1e8)), uint32_t(std::clamp(elapsed,0.,4e9)), retryCpu};
    }

    void prepare(Part& part, uint32_t cols, const Capacity& c) {
        const auto stride = ggml_row_size(part.type, part.k);
        const auto rows = gpuRows(c, part.rows, stride);
        if (!rows) return;
        const auto cpuBytes = uint64_t(part.rows-rows)*stride;
        if (!local && c.budget < cpuBytes) return;
        const auto limit = std::min({c.vram, maxWeight, local ? maxWeight : c.budget-cpuBytes});
        part.gpu = gpu.allocate(part.type, part.k, rows, cols, limit);
    }

    bool multiply(Part& part, const uint8_t* weights, const float* x, float* out, size_t pitch,
                  uint32_t n, const std::atomic<bool>* stop = nullptr) {
        if (part.gpu && !gpuRate && !local) return false;
        const uint32_t rows = part.cpuRows();
        double gpuTime = 0;
        auto accelerate = [&] {
            const auto start = Clock::now();
            if (!gpuRate || !gpu.multiply(*part.gpu, x, out+rows, pitch, n, batchValues(ram))) return false;
            gpuTime = micros(start);
            return true;
        };
        Lane::Ticket pending;
        if (part.gpu) gpuLane.submit(pending, accelerate);
        const auto start = Clock::now();
        if (!cpu.multiply(part.type, part.k, rows, n, weights, x, out, pitch, stop)) return false;
        if (rows) cpuRate = smooth(cpuRate, double(rows)*part.k*n/micros(start));
        if (!part.gpu) return true;
        if (pending.wait()) {
            gpuRate = smooth(gpuRate, double(part.rows-rows)*part.k*n/gpuTime);
            return true;
        }
        // On a recoverable GPU failure, the initiator retains its file map.
        // A helper holds no duplicate RAM copy. Request the missing weights
        // again for CPU execution if its driver no longer accepts work.
        gpuRate = 0;
        if (!local) return false;
        const auto offset = part.cpuBytes();
        part.gpu.reset();
        return cpu.multiply(part.type, part.k, part.rows-rows, n, weights+offset, x, out+rows, pitch, stop);
    }
};
} // namespace wifi
