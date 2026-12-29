#pragma once
// Lock a bounded prefix of large, writable ggml CPU buffers. File mappings
// remain reclaimable. Never raise OS limits or make a failed lock fatal.
#include <algorithm>
#include <cstdint>
#include <cstdlib>
#include <map>
#include <mutex>
#ifdef _WIN32
#ifndef WIN32_LEAN_AND_MEAN
#define WIN32_LEAN_AND_MEAN
#endif
#ifndef NOMINMAX
#define NOMINMAX
#endif
#include <windows.h>
#else
#include <sys/mman.h>
#include <unistd.h>
#ifdef __linux__
#include <sys/syscall.h>
#endif
#endif

namespace nagi_resident {
constexpr size_t MiB = 1024*1024;
struct Region { void* start; size_t size; };
static std::mutex guard;
static std::map<void*, Region> locked;
static size_t total = 0;

static void release(Region r) {
#ifdef _WIN32
    VirtualUnlock(r.start, r.size);
#else
    munlock(r.start, r.size);
#endif
}

static void unpin(void* data) {
    std::lock_guard<std::mutex> lock(guard);
    auto it = locked.find(data);
    if (it == locked.end()) return;
    release(it->second);
    total -= it->second.size;
    locked.erase(it);
}

static void pin(void* data, size_t bytes) {
    if (!data || bytes < MiB) return;
    // Avoid locking adjacent allocations sharing the first or last page.
    static const size_t page = []() -> size_t {
#ifdef _WIN32
        SYSTEM_INFO info;
        GetSystemInfo(&info);
        return info.dwPageSize ? size_t(info.dwPageSize) : 0;
#else
        const long pageSize = sysconf(_SC_PAGESIZE);
        return pageSize > 0 ? size_t(pageSize) : 0;
#endif
    }();
    if (!page) return;
    const size_t skip = (page - uintptr_t(data)%page)%page;
    if (bytes <= skip) return;
    std::lock_guard<std::mutex> lock(guard);
    const char* avail = std::getenv("NAGI_AVAILABLE_MIB");
    size_t limit = 64*MiB;
    if (avail && *avail) {
        auto mib = std::strtoull(avail, nullptr, 10);
        if (mib < 1024) limit = 8*MiB;
    }
    if (total >= limit) return;
    Region r{static_cast<char*>(data)+skip, std::min(bytes-skip, limit-total)/page*page};
    // Small OS quotas are common. Decrease the request down to one page.
    for (; r.size; r.size = (r.size/2)/page*page) {
#ifdef _WIN32
        if (!VirtualLock(r.start, r.size)) continue;
#elif defined(__linux__) && !defined(__ANDROID__) && defined(SYS_mlock2)
        // MLOCK_ONFAULT: untouched scratch pages consume no physical RAM.
        if (syscall(SYS_mlock2, r.start, r.size, 1) != 0) continue;
#else
        if (mlock(r.start, r.size) != 0) continue;
#endif
        try {
            locked.emplace(data, r);
            total += r.size;
        } catch (...) { release(r); }
        break;
    }
}
} // namespace nagi_resident
