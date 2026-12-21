#pragma once

#include "compute.h"
#include <algorithm>
#include <charconv>
#include <cstdint>
#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <filesystem>
#include <optional>
#include <string>
#include <thread>
#ifdef __linux__
#include <pthread.h>
#include <sched.h>
#include <sys/resource.h>
#include <unistd.h>
#endif

// An absent reading and a real zero (e.g. Android's low-memory warning)
// require different decisions. Never treat a malformed value as spare RAM.
using NagiMiB = std::optional<uint64_t>;
constexpr uint64_t nagiMiB = 1024 * 1024;

inline std::optional<uint64_t> nagiLimit(const char* key) {
    const char* value = std::getenv(key);
    if (!value || !*value) return {};
    const char* end = value + std::strlen(value);
    uint64_t n;
    const auto parsed = std::from_chars(value, end, n);
    if (parsed.ec != std::errc{} || parsed.ptr != end) return {};
    return n;
}

// Zero selects the normal limits, including when Android declines a boost.
inline unsigned nagiThreadCount(unsigned available, unsigned requested) {
#ifdef __ANDROID__
    constexpr unsigned normal = 4;
#else
    constexpr unsigned normal = 8;
#endif
    const unsigned limit = requested ? std::min(requested, unsigned(GGML_MAX_N_THREADS)) : normal;
    return std::max(1u, std::min(available, limit));
}

inline unsigned nagiPerformanceThreads() {
    return std::min<uint64_t>(nagiLimit("NAGI_PERFORMANCE_THREADS").value_or(0), GGML_MAX_N_THREADS);
}

inline unsigned nagiThreads() {
    const unsigned requested = nagiPerformanceThreads();
    unsigned available = std::thread::hardware_concurrency();
#ifdef __linux__
    // Android can move background services into a smaller CPU set.
    // New worker threads inherit the calling thread's current affinity.
    cpu_set_t allowed;
    if (sched_getaffinity(0, sizeof(allowed), &allowed) == 0)
        available = CPU_COUNT(&allowed);
#endif
    // The OS can also impose a CPU quota below the size of that set.
    const auto quota = nagiLimit("NAGI_CPU_THREADS").value_or(0);
    if (quota && (!available || quota < available)) available = std::min<uint64_t>(quota, GGML_MAX_N_THREADS);
    return nagiThreadCount(available ? available : requested, requested);
}

inline uint64_t nagiFileMiB(const std::string& path) {
    std::error_code ec;
    const auto bytes = std::filesystem::file_size(std::filesystem::u8path(path), ec);
    return ec ? 0 : bytes / nagiMiB + (bytes % nagiMiB != 0);
}

inline NagiMiB nagiGpuMiB(ggml_backend_dev_t gpu) {
    if (!gpu) return {};
    size_t free = 0, total = 0;
    ggml_backend_dev_memory(gpu, &free, &total);
    if (!total && !free) return {};
    // Some drivers wrap the unsigned subtraction when usage exceeds budget.
    if (total && free > total) return 0;
    return free / nagiMiB;
}

inline NagiMiB nagiRemaining(NagiMiB available, uint64_t weights) {
    if (!available) return {};
    return *available > weights ? *available - weights : 0;
}

inline NagiMiB nagiMinimum(NagiMiB a, NagiMiB b) {
    if (!a || !b) return a ? a : b;
    return std::min(*a, *b);
}

inline NagiMiB nagiAddressSpaceMiB() {
#ifdef __linux__
    // File mappings and scratch buffers also need virtual address space.
    // RLIMIT_AS can be much smaller than the host or container RAM budget.
    struct rlimit limit;
    if (getrlimit(RLIMIT_AS, &limit) == 0 && limit.rlim_cur != RLIM_INFINITY) {
        uint64_t bytes = limit.rlim_cur;
        if (auto* file = std::fopen("/proc/self/statm", "r")) {
            unsigned long pages;
            const long pageSize = sysconf(_SC_PAGESIZE);
            if (pageSize > 0 && std::fscanf(file, "%lu", &pages) == 1)
                bytes = pages > bytes / pageSize ? 0 : bytes - uint64_t(pages) * pageSize;
            std::fclose(file);
        }
        return bytes / nagiMiB;
    }
#endif
    return {};
}

inline NagiMiB nagiAvailableMiB() {
    const auto ram = nagiLimit("NAGI_AVAILABLE_MIB");
    return ram && *ram ? nagiMinimum(ram, nagiAddressSpaceMiB()) : ram;
}

// After mapping weights and allocating the context, each additional CPU
// worker still needs its own stack. Keep space for sampling and output.
inline unsigned nagiPoolThreads(unsigned requested, NagiMiB remaining) {
    if (!remaining || requested <= 1) return requested;
    if (*remaining <= 16) return 1;
    size_t stack = 8 * nagiMiB;
#ifdef __linux__
    pthread_attr_t attr;
    if (pthread_attr_init(&attr) == 0) {
        pthread_attr_getstacksize(&attr, &stack);
        pthread_attr_destroy(&attr);
    }
#endif
    const size_t perWorker = stack / nagiMiB + 1; // include guard pages
    return std::min<uint64_t>(requested, 1 + (*remaining - 16) / perWorker);
}

inline NagiMiB nagiDeviceMiB(const NagiDevice& device, NagiMiB ram) {
    const auto gpu = nagiGpuMiB(device.devices[0]);
    return std::strcmp(device.kind, "integrated") == 0 ? nagiMinimum(gpu, ram) : gpu;
}

// Reserve only what this prompt can use. Larger batches are opt-in, and
// smaller batches help under pressure even when the boost is turned off.
inline unsigned nagiPromptBatch(size_t tokens, NagiMiB room, bool boost) {
    unsigned limit = 128;
    if (room && *room < 256) limit = 32;
    else if (room && *room < 512) limit = 64;
    else if (sizeof(void*) >= 8 && boost && room) {
        if (*room >= 4096) limit = 1024;
        else if (*room >= 2048) limit = 512;
        else if (*room >= 1024) limit = 256;
    }
    return std::max<size_t>(1, std::min<size_t>(tokens, limit));
}
