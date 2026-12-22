# Clamp stable-diffusion.cpp's available_host_memory() to Linux cgroup v2
# limits so residency management evicts idle weight blocks and skips optional
# prefetch accurately without refusing allocations.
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
