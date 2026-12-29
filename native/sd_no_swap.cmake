# Memory and SSD-swap suppression patches for stable-diffusion.cpp.
# Applied to build-local copies so the downloaded engine sources stay untouched.
# 1. Clamp available_host_memory() to Linux cgroup v2 limits so eviction/prefetch
#    accounting is accurate without refusing allocations.
# 2. Give Windows Vulkan the same 1 GiB WDDM safety margin as CUDA, and clamp
#    integrated GPU free_bytes to live host RAM to trigger segmented compute
#    and block eviction before spilling into shared RAM / pagefile.sys.
# 3. Never inflate or re-quantize already-compact weights when wtype is set.
# 4. Evict clean model file pages on Windows (VirtualUnlock) and avoid eager
#    read-ahead on Linux (POSIX_FADV_RANDOM when dontneed is set).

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
    message(FATAL_ERROR "Unknown memory_budget.cpp available_host_memory(). Check sd_no_swap customization.")
  else()
    file(CONFIGURE OUTPUT "${sd_mem_copy}" CONTENT "${sd_mem_body2}" @ONLY)
  endif()
endif()

# Patch A: Windows Vulkan WDDM safety margin + integrated GPU host-RAM clamping.
set(sd_cap_src "${ENGINES}/sd/src/weights/residency_capacity.cpp")
nagi_patch_source(stable-diffusion "${sd_cap_src}" nagi-sd-residency-capacity.cpp
[=[        if (sd_backend_is(request.compute_backend, "CUDA"))
            demand.safety_margin = 1024ULL * 1024ULL * 1024ULL;]=]
[=[        if (sd_backend_is(request.compute_backend, "CUDA") || sd_backend_is(request.compute_backend, "Vulkan"))
            demand.safety_margin = 1024ULL * 1024ULL * 1024ULL;]=])

set(sd_cap_copy "${CMAKE_CURRENT_BINARY_DIR}/nagi-sd-residency-capacity.cpp")
if(EXISTS "${sd_cap_copy}")
  file(READ "${sd_cap_copy}" sd_cap_body)
  set(sd_cap_igpu_orig [=[            item.integrated = ggml_backend_dev_type(device) == GGML_BACKEND_DEVICE_TYPE_IGPU;]=])
  set(sd_cap_igpu_new [=[            item.integrated = ggml_backend_dev_type(device) == GGML_BACKEND_DEVICE_TYPE_IGPU;
            if (item.integrated) {
                const auto host_free = available_host_memory().available_bytes();
                if (host_free >= 0) {
                    item.free_bytes = std::min<size_t>(item.free_bytes, static_cast<size_t>(host_free));
                }
            }]=])
  string(REPLACE "${sd_cap_igpu_orig}" "${sd_cap_igpu_new}" sd_cap_body2 "${sd_cap_body}")
  if(sd_cap_body2 STREQUAL sd_cap_body)
    message(FATAL_ERROR "Unknown residency_capacity.cpp item.integrated line. Check sd_no_swap customization.")
  else()
    file(CONFIGURE OUTPUT "${sd_cap_copy}" CONTENT "${sd_cap_body2}" @ONLY)
  endif()
endif()

# Patch B: Never inflate or re-quantize already-compact weights when wtype is set.
set(sd_loader_src "${ENGINES}/sd/src/model_loader.cpp")
nagi_patch_source(stable-diffusion "${sd_loader_src}" nagi-sd-model-loader.cpp
[=[    if (tensor_storage.is_int8_tensorwise || tensor_storage.w4_convrot_kind != 0 ||
        ends_with(name, ".weight_codebook") || ends_with(name, ".weight_s_channel") || ends_with(name, ".weight_s_rel")) {
        return false;
    }]=]
[=[    if (tensor_storage.is_int8_tensorwise || tensor_storage.w4_convrot_kind != 0 ||
        ends_with(name, ".weight_codebook") || ends_with(name, ".weight_s_channel") || ends_with(name, ".weight_s_rel")) {
        return false;
    }
    // Never inflate or re-quantize already-compact or integer/bool tensors.
    if (ggml_is_quantized(tensor_storage.type) || tensor_storage.is_f8_e4m3 || tensor_storage.is_f8_e5m2 ||
        tensor_storage.type == GGML_TYPE_I8 || tensor_storage.type == GGML_TYPE_I16 ||
        tensor_storage.type == GGML_TYPE_I32) {
        return false;
    }
    if (type != GGML_TYPE_COUNT &&
        ggml_type_size(tensor_storage.type) * ggml_blck_size(type) <=
        ggml_type_size(type) * ggml_blck_size(tensor_storage.type)) {
        return false;
    }]=])

# Patch C: Windows VirtualUnlock on unmap + Linux POSIX_FADV_RANDOM under dontneed.
set(sd_util_src "${ENGINES}/sd/src/core/util.cpp")
nagi_patch_source(stable-diffusion "${sd_util_src}" nagi-sd-util.cpp
[=[    ~MmapWrapperImpl() override {
        UnmapViewOfFile(data_);]=]
[=[    ~MmapWrapperImpl() override {
        VirtualUnlock(data_, size_);
        UnmapViewOfFile(data_);]=])

set(sd_util_copy "${CMAKE_CURRENT_BINARY_DIR}/nagi-sd-util.cpp")
if(EXISTS "${sd_util_copy}")
  file(READ "${sd_util_copy}" sd_util_body)
  set(sd_util_mmap_orig [=[static MmapFlags get_mmap_flags() {
    MmapFlags result          = {};
    const char* SD_MMAP_FLAGS = std::getenv("SD_MMAP_FLAGS");]=])
  set(sd_util_mmap_new [=[static MmapFlags get_mmap_flags() {
    MmapFlags result          = {};
    const char* SD_MMAP_FLAGS = std::getenv("SD_MMAP_FLAGS");
#if defined(__linux__)
    if (!SD_MMAP_FLAGS || !*SD_MMAP_FLAGS) {
        result.dontneed = true;
    }
#endif]=])
  string(REPLACE "${sd_util_mmap_orig}" "${sd_util_mmap_new}" sd_util_body1 "${sd_util_body}")
  if(sd_util_body1 STREQUAL sd_util_body)
    message(FATAL_ERROR "Unknown util.cpp get_mmap_flags block. Check sd_no_swap customization.")
  endif()
  set(sd_util_fadv_orig [=[    if (cfg_flags.sequential) {
        posix_fadvise(file_descriptor, 0, 0, POSIX_FADV_SEQUENTIAL);
    }]=])
  set(sd_util_fadv_new [=[    if (cfg_flags.sequential) {
        posix_fadvise(file_descriptor, 0, 0, POSIX_FADV_SEQUENTIAL);
    } else if (cfg_flags.dontneed) {
        posix_fadvise(file_descriptor, 0, 0, POSIX_FADV_RANDOM);
    }]=])
  string(REPLACE "${sd_util_fadv_orig}" "${sd_util_fadv_new}" sd_util_body2 "${sd_util_body1}")
  if(sd_util_body2 STREQUAL sd_util_body1)
    message(FATAL_ERROR "Unknown util.cpp POSIX_FADV_SEQUENTIAL block. Check sd_no_swap customization.")
  else()
    file(CONFIGURE OUTPUT "${sd_util_copy}" CONTENT "${sd_util_body2}" @ONLY)
  endif()
endif()
