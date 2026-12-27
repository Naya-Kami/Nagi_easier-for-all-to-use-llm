#pragma once
#include <algorithm>
#include <array>
#include <cmath>
#include <cstddef>
#include <cstdint>

namespace wifi {
constexpr unsigned maxPeers = 4;
constexpr uint32_t maxSlots = 8192;
constexpr uint64_t maxWeight = 512ull << 20;
constexpr uint64_t maxValues = 2ull << 20;

// Float elements per input or result buffer, after reserving OS headroom.
// The smallest buffer still fits one column of the widest supported matrix.
inline uint64_t batchValues(uint64_t spareRam) {
    if (spareRam < (32ull << 20)) return maxValues/8;
    if (spareRam < (128ull << 20)) return maxValues/2;
    return maxValues;
}

// Rates are multiply-accumulates or bytes per microsecond, and times are
// microseconds. Smooth samples so one slow packet cannot move an entire layer.
inline double smooth(double previous, double sample) {
    if (!(previous > 0)) return sample;
    return previous*0.75 + std::clamp(sample, previous/4, previous*4)*0.25;
}

struct Link {
    double bandwidth = 0, latency = 0;
    // Avoid giving a slow connection a giant upload just because it has
    // plenty of RAM. Keep a new shard near two seconds of measured traffic.
    uint64_t uploadBytes() const {
        return uint64_t(std::clamp(bandwidth*2e6, 0., double(maxWeight)));
    }
    uint64_t columns(uint32_t k, uint32_t rows) const {
        // Aim for a second of activation + output traffic per batch.
        return uint64_t(std::clamp(bandwidth*1e6/(4.*(k+rows)), 1., 4096.));
    }
    void measure(uint64_t bytes, double elapsed, double work, unsigned trips) {
        const double transfer = elapsed-work;
        if (transfer <= 0) return;
        if (bytes >= 32768) {
            const double rate = bytes / std::max(1., transfer-latency*trips);
            bandwidth = smooth(bandwidth, std::clamp(rate, 0.05, 10000.));
        } else if (bandwidth > 0 && trips) {
            const double delay = (transfer-bytes/bandwidth)/trips;
            latency = smooth(latency, std::clamp(delay, 1., 8000000.));
        }
    }
};

struct Capacity {
    uint64_t ram = 0, vram = 0, budget = 0;
    double cpu = 0, gpu = 0;
    uint64_t bytes() const { return std::min(budget, ram+(gpu ? vram : 0)); }
    double rate() const { return cpu + (vram ? gpu : 0); }
};

// Choose a contiguous GPU suffix. Keep a CPU prefix so the two engines can
// overlap. A helper with no room for a CPU tile can still use dedicated VRAM.
inline uint32_t gpuRows(const Capacity& c, uint32_t rows, size_t stride) {
    if (!c.gpu || !c.vram || rows < 16) return 0;
    const auto room = std::min(c.vram, maxWeight)/stride;
    if (c.ram/stride < 16 && rows <= room && rows%16 == 0) return rows;
    if (rows < 32) return 0;
    const auto maxRows = std::min<uint64_t>(rows-16, room);
    const auto preferred = uint32_t(rows*c.gpu/c.rate());
    const auto need = rows - std::min<uint64_t>(rows, c.ram/stride);
    const auto result = std::min<uint64_t>(maxRows, std::max<uint64_t>(preferred, need+15))/16*16;
    return (result*stride >= 65536 || need) ? uint32_t(result) : 0;
}

// Only count throughput the device can actually use for this matrix. A GPU
// with space for a few rows cannot accelerate the whole CPU-bound prefix.
inline double effectiveRate(const Capacity& c, uint32_t rows, size_t stride) {
    const auto video = gpuRows(c, rows, stride);
    if (!video) return c.cpu;
    const double cpuTime = (rows-video)/std::max(1., c.cpu);
    return rows/std::max(cpuTime, video/c.gpu);
}

inline double splitComputeUs(uint32_t k, uint32_t cpuRows, uint32_t gpuRows, uint32_t n,
                             double cpuRate, double gpuRate) {
    if (gpuRows && !(gpuRate > 0)) {
        cpuRows += gpuRows;
        gpuRows = 0;
    }
    const double cpuUs = cpuRows ? double(k) * double(cpuRows) * double(n) / std::max(1., cpuRate) : 0.;
    const double gpuUs = gpuRows ? double(k) * double(gpuRows) * double(n) / gpuRate : 0.;
    return std::max(cpuUs, gpuUs);
}

// When remote weights are already cached and the host still holds its clean
// file mapping with ample spare RAM, skip network dispatch on tiny-batch (e.g.
// single-token decode) steps whose round-trip latency exceeds local execution
// of the entire matrix.
inline bool fasterLocalOnlyTime(uint32_t n, double localUs, double worstRemoteUs) {
    if (n > 8 || worstRemoteUs <= 0 || !(localUs > 0)) return false;
    return worstRemoteUs > localUs * 1.25 && (worstRemoteUs - localUs) > 500.;
}

inline bool fasterLocalOnly(uint32_t k, uint32_t m, uint32_t n, size_t stride,
                            const Capacity& local, double worstRemoteUs) {
    if (n > 8 || worstRemoteUs <= 0) return false;
    const double rate = std::max(1., effectiveRate(local, m, stride));
    const double localUs = double(k) * double(m) * double(n) / rate;
    return fasterLocalOnlyTime(n, localUs, worstRemoteUs);
}

struct Candidate {
    Capacity capacity;
    Link link;
    uint64_t uploadRoom() const { return std::min(capacity.bytes(), link.uploadBytes()); }
};
using Division = std::array<uint32_t, maxPeers+1>; // local first, then helpers

// Each pair of bits records a substantial increase or decrease for a node.
// Require a second estimate in the same direction before moving cached data.
inline unsigned changes(const Division& current, const Division& target, uint32_t rows) {
    unsigned mask = 0;
    for (unsigned i = 0; i <= maxPeers; ++i) {
        const auto small = std::min(current[i], target[i]);
        const auto large = std::max(current[i], target[i]);
        if (large-small >= std::max(64u, rows/8) && 2*large >= 3*small)
            mask |= (target[i] > current[i] ? 1u : 2u) << (2*i);
    }
    return mask;
}

inline Division divide(uint32_t k, uint32_t m, uint32_t n, size_t stride,
                       const std::array<Candidate, maxPeers+1>& nodes) {
    // Estimate each helper's cost for one equal share. The activation is
    // broadcast, only that share's output travels back. Amortize the initial
    // weight upload across 64 uses.
    unsigned active = 1;
    for (unsigned i = 1; i <= maxPeers; ++i)
        if (nodes[i].uploadRoom() >= 16*stride) ++active;
    const double share = double(m)/active;
    std::array<double, maxPeers+1> score{};
    Division caps{}, result{};
    for (unsigned i = 0; i <= maxPeers; ++i) {
        const auto& node = nodes[i];
        const auto& cap = node.capacity;
        const auto room = i ? node.uploadRoom() : cap.bytes();
        if (i && (room < 16*stride || !cap.rate())) continue;
        caps[i] = i ? uint32_t(std::min<uint64_t>(m, room/stride)/16*16) : m;
        const auto sampleRows = std::min(caps[i], std::max(16u, uint32_t(share)/16*16));
        const double rate = std::max(1., effectiveRate(cap, sampleRows, stride));
        const double memory = std::clamp(room/(share*stride), i ? 0.125 : 0.25, 1.);
        score[i] = rate * memory;
        if (i) {
            const double network = node.link.latency +
                (4.*n*(k+share) + share*stride/64.)/node.link.bandwidth;
            const double compute = k*share*n/rate;
            score[i] /= 1. + network/std::max(1., compute);
        }
    }
    // Reserve a small local tile and redistribute each capped share among
    // the remaining participants. Only the local tail may be unaligned.
    result[0] = std::min<uint32_t>(m, 16);
    uint32_t left = m-result[0];
    for (unsigned i = 1; i <= maxPeers && left >= 16; ++i) {
        if (!caps[i]) continue;
        result[i] = 16;
        left -= 16;
    }
    while (left >= 16) {
        double sum = score[0];
        for (unsigned i = 1; i <= maxPeers; ++i)
            if (result[i] < caps[i]) sum += score[i];
        const auto available = left;
        bool limited = false;
        for (unsigned i = 1; i <= maxPeers; ++i) {
            if (result[i] >= caps[i]) continue;
            uint32_t count = uint32_t(available*score[i]/sum)/16*16;
            if (count > caps[i]-result[i]) {
                count = caps[i]-result[i];
                limited = true;
            }
            result[i] += count;
            left -= count;
        }
        if (!limited) break;
        const uint32_t local = uint32_t(available*score[0]/sum)/16*16;
        result[0] += local;
        left -= local;
    }
    result[0] += left;
    return result;
}
} // namespace wifi
