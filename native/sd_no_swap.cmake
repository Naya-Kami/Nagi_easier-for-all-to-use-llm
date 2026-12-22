# Prevent stable-diffusion.cpp from ignoring physical RAM exhaustion and
# spilling weights or CPU compute workspaces into OS swap on SSD.
# Applied to build-local copies so the downloaded engine sources stay untouched.

set(sd_mem_budget "${ENGINES}/sd/src/weights/memory_budget.cpp")
nagi_patch_source(stable-diffusion "${sd_mem_budget}" nagi-sd-memory-budget.cpp
[=[#include <vector>

#if defined(_WIN32)]=]
[=[#include <cstdlib>
#include <vector>

#if defined(_WIN32)]=])

set(sd_mem_orig [=[    HostMemory available_host_memory() {
#if defined(_WIN32)
        MEMORYSTATUSEX status{};
        status.dwLength = sizeof(status);
        if (GlobalMemoryStatusEx(&status)) {
            return {static_cast<int64_t>(status.ullAvailPhys), static_cast<int64_t>(status.ullAvailPageFile)};
        }
#elif defined(__linux__)
        std::ifstream meminfo("/proc/meminfo");
        std::string key, unit;
        int64_t kib = 0;
        while (meminfo >> key >> kib >> unit) {
            if (key == "MemAvailable:" && unit == "kB" && kib >= 0) {
                return {kib * 1024};
            }
        }
#elif defined(__APPLE__)
        const mach_port_t host = mach_host_self();
        vm_size_t page_size    = 0;
        vm_statistics64_data_t stats{};
        mach_msg_type_number_t count = HOST_VM_INFO64_COUNT;
        const bool ok                = host_page_size(host, &page_size) == KERN_SUCCESS &&
                                       host_statistics64(host, HOST_VM_INFO64, (host_info64_t)&stats, &count) == KERN_SUCCESS;
        mach_port_deallocate(mach_task_self(), host);
        if (ok) {
            return {static_cast<int64_t>((stats.free_count + uint64_t{stats.inactive_count}) * page_size)};
        }
#endif
        return {};
    }]=])

set(sd_mem_patched [=[    static int64_t nagi_clamp_host_bytes(int64_t bytes) {
        auto read_env_mib = [](const char* name) -> int64_t {
            const char* raw = std::getenv(name);
            if (!raw || !*raw) return -1;
            char* endp = nullptr;
            const unsigned long long v = std::strtoull(raw, &endp, 10);
            if (endp == raw || *endp != '\0' || v > (UINT64_MAX >> 20)) return -1;
            return static_cast<int64_t>(v * 1024ULL * 1024ULL);
        };
#if defined(__linux__)
        {
            std::ifstream cg("/proc/self/cgroup");
            std::string line, group;
            while (std::getline(cg, line)) {
                if (line.rfind("0::/", 0) == 0) {
                    group = line.substr(4);
                    while (!group.empty() && (group.back() == '\r' || group.back() == '/')) group.pop_back();
                    break;
                }
            }
            if ((!group.empty() || line.rfind("0::/", 0) == 0) && group.find("..") == std::string::npos) {
                auto read_u64 = [](const std::string& p, uint64_t& out) {
                    std::ifstream f(p);
                    std::string s;
                    if (!std::getline(f, s) || s.empty()) return false;
                    char* endp = nullptr;
                    const unsigned long long v = std::strtoull(s.c_str(), &endp, 10);
                    if (endp == s.c_str() || (*endp != '\0' && *endp != '\r' && *endp != ' ')) return false;
                    out = static_cast<uint64_t>(v);
                    return true;
                };
                std::string cur = group;
                for (;;) {
                    const std::string dir = cur.empty() ? "/sys/fs/cgroup" : ("/sys/fs/cgroup/" + cur);
                    uint64_t max_b = 0, cur_b = 0;
                    if (read_u64(dir + "/memory.max", max_b) && read_u64(dir + "/memory.current", cur_b)) {
                        uint64_t inactive = 0;
                        std::ifstream st(dir + "/memory.stat");
                        std::string k;
                        uint64_t val = 0;
                        while (st >> k >> val) {
                            if (k == "inactive_file") {
                                inactive = val;
                                break;
                            }
                        }
                        const uint64_t eff = cur_b > inactive ? cur_b - inactive : 0;
                        const int64_t rem  = static_cast<int64_t>(max_b > eff ? max_b - eff : 0);
                        bytes = bytes < 0 ? rem : std::min(bytes, rem);
                    }
                    if (cur.empty()) break;
                    const size_t slash = cur.rfind('/');
                    if (slash == std::string::npos) cur.clear();
                    else cur.resize(slash);
                }
            }
        }
#endif
        const int64_t limit_b = read_env_mib("NAGI_RAM_LIMIT_MIB");
        if (limit_b >= 0) {
            int64_t rss_b = 0;
#if defined(__linux__)
            std::ifstream st("/proc/self/status");
            std::string k, u;
            int64_t v = 0;
            while (st >> k >> v >> u) {
                if (k == "VmRSS:" && u == "kB" && v >= 0) {
                    rss_b = v * 1024;
                    break;
                }
            }
#elif defined(_WIN32)
            struct NagiPmcEx {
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
            using GetMemFn = BOOL(WINAPI*)(HANDLE, void*, DWORD);
            static const auto fn = reinterpret_cast<GetMemFn>(
                GetProcAddress(GetModuleHandleA("kernel32.dll"), "K32GetProcessMemoryInfo"));
            if (fn) {
                NagiPmcEx pmc{};
                pmc.cb = sizeof(pmc);
                if (fn(GetCurrentProcess(), &pmc, pmc.cb))
                    rss_b = static_cast<int64_t>(pmc.WorkingSetSize);
            }
#elif defined(__APPLE__)
            task_vm_info_data_t tvm{};
            mach_msg_type_number_t tcount = TASK_VM_INFO_COUNT;
            if (task_info(mach_task_self(), TASK_VM_INFO, reinterpret_cast<task_info_t>(&tvm), &tcount) == KERN_SUCCESS)
                rss_b = static_cast<int64_t>(tvm.phys_footprint);
#endif
            const int64_t rem = limit_b > rss_b ? limit_b - rss_b : 0;
            bytes = bytes < 0 ? rem : std::min(bytes, rem);
        }
        return bytes;
    }

    HostMemory available_host_memory() {
        HostMemory result{};
#if defined(_WIN32)
        MEMORYSTATUSEX status{};
        status.dwLength = sizeof(status);
        if (GlobalMemoryStatusEx(&status)) {
            result = {static_cast<int64_t>(status.ullAvailPhys), static_cast<int64_t>(status.ullAvailPageFile)};
        }
#elif defined(__linux__)
        std::ifstream meminfo("/proc/meminfo");
        std::string key, unit;
        int64_t kib = 0;
        while (meminfo >> key >> kib >> unit) {
            if (key == "MemAvailable:" && unit == "kB" && kib >= 0) {
                result = {kib * 1024};
                break;
            }
        }
#elif defined(__APPLE__)
        const mach_port_t host = mach_host_self();
        vm_size_t page_size    = 0;
        vm_statistics64_data_t stats{};
        mach_msg_type_number_t count = HOST_VM_INFO64_COUNT;
        const bool ok                = host_page_size(host, &page_size) == KERN_SUCCESS &&
                                       host_statistics64(host, HOST_VM_INFO64, (host_info64_t)&stats, &count) == KERN_SUCCESS;
        mach_port_deallocate(mach_task_self(), host);
        if (ok) {
            result = {static_cast<int64_t>((stats.free_count + uint64_t{stats.inactive_count}) * page_size)};
        }
#endif
        result.physical_bytes = nagi_clamp_host_bytes(result.physical_bytes);
        return result;
    }]=])

# Patch available_host_memory on the already-copied build-local file.
set(sd_mem_copy "${CMAKE_CURRENT_BINARY_DIR}/nagi-sd-memory-budget.cpp")
if(EXISTS "${sd_mem_copy}")
  file(READ "${sd_mem_copy}" sd_mem_body)
  string(REPLACE "${sd_mem_orig}" "${sd_mem_patched}" sd_mem_body2 "${sd_mem_body}")
  if(sd_mem_body2 STREQUAL sd_mem_body)
    message(WARNING "Unknown memory_budget.cpp available_host_memory(). Check sd_no_swap customization.")
  else()
    file(CONFIGURE OUTPUT "${sd_mem_copy}" CONTENT "${sd_mem_body2}" @ONLY)
  endif()
endif()

set(sd_res_cap "${ENGINES}/sd/src/weights/residency_capacity.cpp")
nagi_patch_source(stable-diffusion "${sd_res_cap}" nagi-sd-residency-capacity.cpp
[=[#include <algorithm>
#include <chrono>]=]
[=[#include <algorithm>
#include <chrono>
#include <cstdlib>]=])

set(sd_cap_orig [=[        if (fits_configured_limit) {
            const auto memory   = available_host_memory();
            const auto raw_free = memory.available_bytes();
            // GGML's scheduler cannot report failure for all of its host allocations.
            if (policy == HostCapacityPolicy::Advisory || raw_free < 0 || static_cast<uint64_t>(raw_free) >= pending) {
                if (pending == 0 && pending_device_commit == 0)
                    return true;
                LOG_WARN(
                    "host memory precheck estimated %zu bytes available for %zu host bytes and %zu pending device commit bytes "
                    "(latest available physical RAM %lld bytes, process commit %lld bytes). Trying allocation",
                    available, pending, pending_device_commit, static_cast<long long>(memory.physical_bytes),
                    static_cast<long long>(memory.commit_bytes));
                return true;
            }
            available = static_cast<size_t>(raw_free);
        }
        const char* reason = policy == HostCapacityPolicy::Required && fits_configured_limit
                                 ? "Insufficient reported host memory for scheduler metadata"
                                 : "Configured host weight limit exceeded";]=])

set(sd_cap_patched [=[        if (fits_configured_limit) {
            if (pending == 0 && pending_device_commit == 0)
                return true;
            const auto memory   = available_host_memory();
            const auto raw_free = memory.available_bytes();
            uint64_t no_swap_reserve = 256ULL * 1024ULL * 1024ULL;
            if (const char* env_res = std::getenv("NAGI_RAM_RESERVE_MIB"); env_res && *env_res) {
                char* endp = nullptr;
                const unsigned long long v = std::strtoull(env_res, &endp, 10);
                if (endp != env_res && *endp == '\0' && v <= (UINT64_MAX >> 20))
                    no_swap_reserve = v * 1024ULL * 1024ULL;
            } else if (const char* env_lim = std::getenv("NAGI_RAM_LIMIT_MIB"); env_lim && *env_lim) {
                no_swap_reserve = 0;
            }
            const uint64_t req    = std::max<uint64_t>(pending, pending_device_commit);
            const uint64_t needed = req > UINT64_MAX - no_swap_reserve ? UINT64_MAX : req + no_swap_reserve;
            if (raw_free < 0 || static_cast<uint64_t>(raw_free) >= needed) {
                LOG_WARN(
                    "host memory precheck estimated %zu bytes available for %zu host bytes and %zu pending device commit bytes "
                    "(latest available physical RAM %lld bytes, process commit %lld bytes). Trying allocation",
                    available, pending, pending_device_commit, static_cast<long long>(memory.physical_bytes),
                    static_cast<long long>(memory.commit_bytes));
                return true;
            }
            const uint64_t usable = static_cast<uint64_t>(raw_free) > no_swap_reserve
                                        ? static_cast<uint64_t>(raw_free) - no_swap_reserve
                                        : 0;
            available = static_cast<size_t>(usable);
        }
        const char* reason = fits_configured_limit
                                 ? "Insufficient physical RAM to allocate without OS swap"
                                 : "Configured host weight limit exceeded";]=])

set(sd_cap_copy "${CMAKE_CURRENT_BINARY_DIR}/nagi-sd-residency-capacity.cpp")
if(EXISTS "${sd_cap_copy}")
  file(READ "${sd_cap_copy}" sd_cap_body)
  string(REPLACE "${sd_cap_orig}" "${sd_cap_patched}" sd_cap_body2 "${sd_cap_body}")
  if(sd_cap_body2 STREQUAL sd_cap_body)
    message(WARNING "Unknown residency_capacity.cpp ensure_host_capacity(). Check sd_no_swap customization.")
  else()
    file(CONFIGURE OUTPUT "${sd_cap_copy}" CONTENT "${sd_cap_body2}" @ONLY)
  endif()
endif()
