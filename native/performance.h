#pragma once

#include "compute.h"
#include <algorithm>
#include <atomic>
#include <charconv>
#include <chrono>
#include <cstdint>
#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <filesystem>
#include <fstream>
#include <mutex>
#include <optional>
#include <string>
#include <thread>
#ifdef __linux__
#include <pthread.h>
#include <sched.h>
#include <sys/resource.h>
#include <unistd.h>
#elif defined(_WIN32)
#ifndef NOMINMAX
#define NOMINMAX
#endif
#include <windows.h>
#elif defined(__APPLE__)
#include <mach/mach.h>
#include <sys/sysctl.h>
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

// Locale-independent GiB formatting for stable-diffusion.cpp max_ram / max_vram.
inline std::string nagiFormatGiB(uint64_t mib) {
    if (!mib) return "0";
    const uint64_t whole = mib / 1024;
    uint64_t frac = ((mib % 1024) * 1000) / 1024;
    if (!whole && !frac) frac = 1;
    char buf[32];
    std::snprintf(buf, sizeof(buf), "%llu.%03llu",
                  static_cast<unsigned long long>(whole),
                  static_cast<unsigned long long>(frac));
    return buf;
}

// Leave enough physical RAM free so Nagi's worker fits without pushing itself
// out to SSD/flash swap. OS/system-side swap is left untouched.
inline uint64_t nagiSwapReserveMiB(uint64_t availMiB, NagiMiB explicitReserve = {}) {
    if (explicitReserve) return std::min(*explicitReserve, availMiB);
#ifdef __ANDROID__
    // Android's launcher already subtracts ActivityManager.MemoryInfo.threshold.
    const uint64_t reserve = std::min<uint64_t>(256, availMiB / 8);
#else
    const uint64_t reserve = std::clamp<uint64_t>(availMiB / 10, 128, 512);
#endif
    return std::min(reserve, availMiB);
}

inline NagiMiB nagiParseProcKiB(const std::string& text, const char* key) {
    const size_t keyLen = std::strlen(key);
    size_t pos = 0;
    while (pos < text.size()) {
        size_t end = text.find('\n', pos);
        if (end == std::string::npos) end = text.size();
        if (end - pos > keyLen && text.compare(pos, keyLen, key) == 0) {
            size_t i = pos + keyLen;
            while (i < end && (text[i] == ' ' || text[i] == '\t')) ++i;
            size_t numEnd = i;
            while (numEnd < end && text[numEnd] >= '0' && text[numEnd] <= '9') ++numEnd;
            uint64_t kib = 0;
            const auto parsed = std::from_chars(text.data() + i, text.data() + numEnd, kib);
            if (parsed.ec == std::errc{} && parsed.ptr == text.data() + numEnd) {
                size_t unit = numEnd;
                while (unit < end && (text[unit] == ' ' || text[unit] == '\t')) ++unit;
                if (end - unit >= 2 && text[unit] == 'k' && text[unit + 1] == 'B')
                    return kib / 1024;
            }
            return {};
        }
        pos = end + 1;
    }
    return {};
}

// Pure RAM-backed zram devices do not write to SSD unless a backing_dev is attached.
inline bool nagiLinuxHasDiskSwapText(const std::string& swapsText,
                                     const std::string& sysBlockRoot = "/sys/block") {
    size_t pos = swapsText.find('\n');
    if (pos == std::string::npos) return false;
    ++pos;
    while (pos < swapsText.size()) {
        size_t end = swapsText.find('\n', pos);
        if (end == std::string::npos) end = swapsText.size();
        size_t start = pos;
        while (start < end && (swapsText[start] == ' ' || swapsText[start] == '\t')) ++start;
        size_t tokEnd = start;
        while (tokEnd < end && swapsText[tokEnd] != ' ' && swapsText[tokEnd] != '\t') ++tokEnd;
        if (tokEnd > start) {
            const std::string dev = swapsText.substr(start, tokEnd - start);
            constexpr const char* zramPrefix = "/dev/zram";
            if (dev.rfind(zramPrefix, 0) != 0) return true;
            const std::string name = dev.substr(5); // "zram0"
            if (!name.empty() && name.find('/') == std::string::npos && name.find("..") == std::string::npos) {
                std::ifstream backing(sysBlockRoot + "/" + name + "/backing_dev");
                std::string value;
                if (std::getline(backing, value)) {
                    while (!value.empty() && (value.back() == '\r' || value.back() == '\n' || value.back() == ' '))
                        value.pop_back();
                    if (!value.empty() && value != "none") return true;
                }
            }
        }
        pos = end + 1;
    }
    return false;
}

inline std::string nagiReadFileSmall(const std::string& path, size_t maxBytes = 65536) {
    std::ifstream in(path, std::ios::binary);
    if (!in) return {};
    std::string out(maxBytes, '\0');
    in.read(out.data(), static_cast<std::streamsize>(maxBytes));
    out.resize(static_cast<size_t>(in.gcount()));
    return out;
}

struct NagiMemorySnapshot {
    NagiMiB totalRamMiB;
    NagiMiB availRamMiB;
    NagiMiB processRssMiB;
    NagiMiB processSwapMiB;
    bool diskSwapActive = false;
};

#ifdef __linux__
inline void nagiLinuxApplyCgroup(NagiMemorySnapshot& snap,
                                 const std::string& cgroupRoot = "/sys/fs/cgroup",
                                 const std::string& membership = nagiReadFileSmall("/proc/self/cgroup")) {
    size_t pos = 0;
    std::string group;
    while (pos < membership.size()) {
        size_t end = membership.find('\n', pos);
        if (end == std::string::npos) end = membership.size();
        if (end - pos >= 4 && membership.compare(pos, 4, "0::/") == 0) {
            group = membership.substr(pos + 4, end - pos - 4);
            while (!group.empty() && (group.back() == '\r' || group.back() == '/')) group.pop_back();
            break;
        }
        pos = end + 1;
    }
    if (group.empty() && membership.find("0::/") == std::string::npos) return;
    // Reject traversal components.
    if (group.find("..") != std::string::npos) return;

    auto readU64 = [](const std::string& path) -> std::optional<uint64_t> {
        std::string text = nagiReadFileSmall(path, 256);
        while (!text.empty() && (text.back() == '\n' || text.back() == '\r' || text.back() == ' '))
            text.pop_back();
        if (text.empty()) return {};
        uint64_t val = 0;
        const auto p = std::from_chars(text.data(), text.data() + text.size(), val);
        if (p.ec != std::errc{} || p.ptr != text.data() + text.size()) return {};
        return val;
    };

    std::string cur = group;
    for (;;) {
        const std::string dir = cur.empty() ? cgroupRoot : (cgroupRoot + "/" + cur);
        if (const auto maxBytes = readU64(dir + "/memory.max")) {
            if (const auto curBytes = readU64(dir + "/memory.current")) {
                uint64_t inactiveFile = 0;
                const std::string stat = nagiReadFileSmall(dir + "/memory.stat");
                size_t sp = 0;
                while (sp < stat.size()) {
                    size_t se = stat.find('\n', sp);
                    if (se == std::string::npos) se = stat.size();
                    constexpr const char* prefix = "inactive_file ";
                    constexpr size_t plen = 14;
                    if (se - sp > plen && stat.compare(sp, plen, prefix) == 0) {
                        uint64_t v = 0;
                        const auto p = std::from_chars(stat.data() + sp + plen, stat.data() + se, v);
                        if (p.ec == std::errc{}) inactiveFile = v;
                        break;
                    }
                    sp = se + 1;
                }
                const uint64_t effective = *curBytes > inactiveFile ? *curBytes - inactiveFile : 0;
                const uint64_t remMiB = (*maxBytes > effective ? *maxBytes - effective : 0) / nagiMiB;
                snap.availRamMiB = nagiMinimum(snap.availRamMiB, remMiB);
            }
        }
        if (cur.empty()) break;
        const size_t slash = cur.rfind('/');
        if (slash == std::string::npos) cur.clear();
        else cur.resize(slash);
    }
}
#endif

inline NagiMemorySnapshot nagiSampleMemory() {
    NagiMemorySnapshot snap;
#ifdef __linux__
    const std::string mem = nagiReadFileSmall("/proc/meminfo");
    snap.totalRamMiB = nagiParseProcKiB(mem, "MemTotal:");
    snap.availRamMiB = nagiParseProcKiB(mem, "MemAvailable:");
    const auto swapTotal = nagiParseProcKiB(mem, "SwapTotal:");
    const std::string status = nagiReadFileSmall("/proc/self/status");
    snap.processRssMiB = nagiParseProcKiB(status, "VmRSS:");
    snap.processSwapMiB = nagiParseProcKiB(status, "VmSwap:");
    const std::string swaps = nagiReadFileSmall("/proc/swaps");
    if (!swaps.empty()) {
        snap.diskSwapActive = nagiLinuxHasDiskSwapText(swaps);
    } else {
#ifndef __ANDROID__
        snap.diskSwapActive = swapTotal && *swapTotal > 0;
#endif
    }
    nagiLinuxApplyCgroup(snap);
    snap.availRamMiB = nagiMinimum(snap.availRamMiB, nagiAddressSpaceMiB());
#elif defined(_WIN32)
    MEMORYSTATUSEX st{};
    st.dwLength = sizeof(st);
    if (GlobalMemoryStatusEx(&st)) {
        snap.totalRamMiB = st.ullTotalPhys / nagiMiB;
        snap.availRamMiB = st.ullAvailPhys / nagiMiB;
        snap.diskSwapActive = st.ullTotalPageFile > st.ullTotalPhys;
    }
    struct NagiWinMemCountersEx {
        DWORD cb;
        DWORD PageFaultCount;
        SIZE_T PeakWorkingSetSize;
        SIZE_T WorkingSetSize;
        SIZE_T QuotaPeakPagedPoolUsage;
        SIZE_T QuotaPagedPoolUsage;
        SIZE_T QuotaPeakNonPagedPoolUsage;
        SIZE_T QuotaNonPagedPoolUsage;
        SIZE_T PagefileUsage;
        SIZE_T PeakPagefileUsage;
        SIZE_T PrivateUsage;
    };
    using GetMemInfoFn = BOOL(WINAPI*)(HANDLE, void*, DWORD);
    static const auto getMemInfo = reinterpret_cast<GetMemInfoFn>(
        GetProcAddress(GetModuleHandleA("kernel32.dll"), "K32GetProcessMemoryInfo"));
    if (getMemInfo) {
        NagiWinMemCountersEx pmc{};
        pmc.cb = sizeof(pmc);
        if (getMemInfo(GetCurrentProcess(), &pmc, pmc.cb)) {
            snap.processRssMiB = pmc.WorkingSetSize / nagiMiB;
            snap.processSwapMiB = pmc.PrivateUsage > pmc.WorkingSetSize
                ? (pmc.PrivateUsage - pmc.WorkingSetSize) / nagiMiB : 0;
        }
    }
#elif defined(__APPLE__)
    uint64_t memsize = 0;
    size_t memLen = sizeof(memsize);
    if (sysctlbyname("hw.memsize", &memsize, &memLen, nullptr, 0) == 0 && memsize > 0)
        snap.totalRamMiB = memsize / nagiMiB;
    const mach_port_t host = mach_host_self();
    vm_size_t pageSize = 0;
    vm_statistics64_data_t vm{};
    mach_msg_type_number_t count = HOST_VM_INFO64_COUNT;
    if (host_page_size(host, &pageSize) == KERN_SUCCESS &&
        host_statistics64(host, HOST_VM_INFO64, reinterpret_cast<host_info64_t>(&vm), &count) == KERN_SUCCESS) {
        snap.availRamMiB = (static_cast<uint64_t>(vm.free_count) + vm.inactive_count) * pageSize / nagiMiB;
    }
    mach_port_deallocate(mach_task_self(), host);
    task_vm_info_data_t tvm{};
    mach_msg_type_number_t tcount = TASK_VM_INFO_COUNT;
    if (task_info(mach_task_self(), TASK_VM_INFO, reinterpret_cast<task_info_t>(&tvm), &tcount) == KERN_SUCCESS)
        snap.processRssMiB = tvm.phys_footprint / nagiMiB;
#endif
    return snap;
}

// Maximum additional physical RAM (in MiB) this job may consume without
// pushing itself into swap. Combines live physical RAM (minus reserve) and
// any explicit launcher/test ceiling NAGI_RAM_LIMIT_MIB (minus current RSS).
inline NagiMiB nagiNoSwapRamMiB(const NagiMemorySnapshot& snap,
                                NagiMiB explicitLimit = nagiLimit("NAGI_RAM_LIMIT_MIB"),
                                NagiMiB explicitReserve = nagiLimit("NAGI_RAM_RESERVE_MIB")) {
    NagiMiB live;
    if (snap.availRamMiB) {
        const uint64_t reserve = nagiSwapReserveMiB(*snap.availRamMiB, explicitReserve);
        live = *snap.availRamMiB > reserve ? *snap.availRamMiB - reserve : 0;
    }
    NagiMiB capped;
    if (explicitLimit) {
        const uint64_t rss = snap.processRssMiB.value_or(0);
        capped = *explicitLimit > rss ? *explicitLimit - rss : 0;
    }
    return nagiMinimum(live, capped);
}

inline NagiMiB nagiNoSwapRamMiB() {
    return nagiNoSwapRamMiB(nagiSampleMemory());
}

// Runtime guard scoped strictly to this inference worker process: aborts if
// this worker exceeds its physical RAM budget or starts swapping itself out
// to SSD. Unrelated OS/background swap is ignored.
struct NagiMemoryGuard {
    NagiMemorySnapshot baseline;
    NagiMiB explicitLimit;
    uint64_t softPressureMiB = 512;
    std::atomic<bool> tripped{false};
    std::chrono::steady_clock::time_point lastPoll{};
    std::mutex mu;

    void init(const NagiMemorySnapshot& initial,
              NagiMiB limit = nagiLimit("NAGI_RAM_LIMIT_MIB"),
              NagiMiB reserve = nagiLimit("NAGI_RAM_RESERVE_MIB")) {
        std::lock_guard<std::mutex> lock(mu);
        baseline = initial;
        explicitLimit = limit;
        softPressureMiB = std::max<uint64_t>(reserve.value_or(0) * 2, 512);
        tripped.store(false, std::memory_order_relaxed);
        lastPoll = std::chrono::steady_clock::now();
    }

    bool evaluate(const NagiMemorySnapshot& now) {
        if (tripped.load(std::memory_order_relaxed)) return true;
        if (explicitLimit && now.processRssMiB && *now.processRssMiB > *explicitLimit) {
            tripped.store(true, std::memory_order_relaxed);
            return true;
        }
        if (now.diskSwapActive && now.processSwapMiB && baseline.processSwapMiB) {
            const uint64_t delta = *now.processSwapMiB > *baseline.processSwapMiB
                ? *now.processSwapMiB - *baseline.processSwapMiB : 0;
#ifdef _WIN32
            const bool underPressure = now.availRamMiB && *now.availRamMiB <= softPressureMiB;
            if (delta >= 64 && underPressure) {
                tripped.store(true, std::memory_order_relaxed);
                return true;
            }
#else
            if (delta >= 32) {
                tripped.store(true, std::memory_order_relaxed);
                return true;
            }
#endif
        }
        return false;
    }

    bool poll(int minIntervalMs = 100) {
        if (tripped.load(std::memory_order_relaxed)) return true;
        std::lock_guard<std::mutex> lock(mu);
        if (tripped.load(std::memory_order_relaxed)) return true;
        const auto now = std::chrono::steady_clock::now();
        if (minIntervalMs > 0 &&
            std::chrono::duration_cast<std::chrono::milliseconds>(now - lastPoll).count() < minIntervalMs)
            return false;
        lastPoll = now;
        return evaluate(nagiSampleMemory());
    }

    bool aborted() const { return tripped.load(std::memory_order_relaxed); }
};
