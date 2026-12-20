#pragma once

#include <ggml.h>
#include <algorithm>
#include <cstdlib>
#include <thread>

// The host supplies the CPU budget for this job only. Zero selects the
// original limits, including when Android declines a boost due to heat.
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
    const char* value = std::getenv("NAGI_PERFORMANCE_THREADS");
    if (!value || *value < '1' || *value > '9') return 0;
    char* end = nullptr;
    auto n = std::strtoul(value, &end, 10);
    return *end ? 0 : std::min<unsigned long>(n, GGML_MAX_N_THREADS);
}

inline unsigned nagiThreads() {
    unsigned requested = nagiPerformanceThreads();
    unsigned available = std::thread::hardware_concurrency();
    return nagiThreadCount(available ? available : requested, requested);
}

// Only increase the prompt batch when the prompt can benefit and the host
// estimates enough memory left after reserving space for model weights.
inline unsigned nagiPromptBatch(size_t tokens, size_t headroomMiB) {
    if (tokens > 256 && headroomMiB >= 2048) return 512;
    if (tokens > 128 && headroomMiB >= 1024) return 256;
    return 128;
}
