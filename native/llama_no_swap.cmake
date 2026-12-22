# Avoid aggressive full-file prefetching in llama.cpp when free physical RAM
# does not have ample headroom above the model size, so model loading does not
# force the OS to evict anonymous pages to SSD swap.

set(llama_mmap_src "${ENGINES}/llama/src/llama-mmap.cpp")
nagi_patch_source(llama "${llama_mmap_src}" nagi-llama-mmap.cpp
[=[        // MAP_POPULATE would fault in the lazy ranges too
        if (prefetch && lazy_ranges.empty()) { flags |= MAP_POPULATE; }]=]
[=[        // Skip eager full-file faulting when physical RAM headroom is tight so
        // loading a model does not push other processes or buffers into OS swap.
        if (prefetch) {
            uint64_t avail_bytes = 0;
            bool have_avail = false;
            if (FILE * f = fopen("/proc/meminfo", "r")) {
                char line[256];
                while (fgets(line, sizeof(line), f)) {
                    unsigned long long kib = 0;
                    if (sscanf(line, "MemAvailable: %llu kB", &kib) == 1) {
                        avail_bytes = kib * 1024ULL;
                        have_avail = true;
                        break;
                    }
                }
                fclose(f);
            }
            if (have_avail && file->size() > avail_bytes / 2) {
                prefetch = 0;
            }
        }
        // MAP_POPULATE would fault in the lazy ranges too
        if (prefetch && lazy_ranges.empty()) { flags |= MAP_POPULATE; }]=])

# Apply macOS and Windows prefetch guards to the already-copied build-local file.
set(llama_mmap_copy "${CMAKE_CURRENT_BINARY_DIR}/nagi-llama-mmap.cpp")
if(EXISTS "${llama_mmap_copy}")
  file(READ "${llama_mmap_copy}" llama_mmap_body)

  set(llama_mac_hdr_orig [=[#if defined(__APPLE__)
#include <TargetConditionals.h>
#endif]=])
  set(llama_mac_hdr_new [=[#if defined(__APPLE__)
#include <TargetConditionals.h>
#include <mach/mach.h>
#endif]=])
  string(REPLACE "${llama_mac_hdr_orig}" "${llama_mac_hdr_new}" llama_mmap_step1 "${llama_mmap_body}")
  if(llama_mmap_step1 STREQUAL llama_mmap_body)
    message(WARNING "Unknown llama-mmap.cpp __APPLE__ header block. Check llama_no_swap customization.")
  endif()

  set(llama_mac_pf_orig [=[        if (prefetch > 0) {
            for (const auto & range : ranges_complement(lazy_ranges, std::min(file->size(), prefetch))) {]=])
  set(llama_mac_pf_new [=[#if defined(__APPLE__)
        if (prefetch > 0) {
            const mach_port_t host = mach_host_self();
            vm_size_t page_size = 0;
            vm_statistics64_data_t vm{};
            mach_msg_type_number_t count = HOST_VM_INFO64_COUNT;
            if (host_page_size(host, &page_size) == KERN_SUCCESS &&
                host_statistics64(host, HOST_VM_INFO64, (host_info64_t) &vm, &count) == KERN_SUCCESS) {
                const uint64_t avail_bytes = (uint64_t(vm.free_count) + uint64_t(vm.inactive_count)) * uint64_t(page_size);
                if (file->size() > avail_bytes / 2) {
                    prefetch = 0;
                }
            }
            mach_port_deallocate(mach_task_self(), host);
        }
#endif
        if (prefetch > 0) {
            for (const auto & range : ranges_complement(lazy_ranges, std::min(file->size(), prefetch))) {]=])
  string(REPLACE "${llama_mac_pf_orig}" "${llama_mac_pf_new}" llama_mmap_step2 "${llama_mmap_step1}")
  if(llama_mmap_step2 STREQUAL llama_mmap_step1)
    message(WARNING "Unknown llama-mmap.cpp POSIX prefetch block. Check llama_no_swap customization.")
  endif()

  set(llama_win_pf_orig [=[        if (prefetch > 0) {
#if _WIN32_WINNT >= 0x602]=])
  set(llama_win_pf_new [=[        if (prefetch > 0) {
            MEMORYSTATUSEX st{};
            st.dwLength = sizeof(st);
            if (GlobalMemoryStatusEx(&st) && size > st.ullAvailPhys / 2) {
                prefetch = 0;
            }
        }
        if (prefetch > 0) {
#if _WIN32_WINNT >= 0x602]=])
  string(REPLACE "${llama_win_pf_orig}" "${llama_win_pf_new}" llama_mmap_step3 "${llama_mmap_step2}")
  if(llama_mmap_step3 STREQUAL llama_mmap_step2)
    message(WARNING "Unknown llama-mmap.cpp Windows PrefetchVirtualMemory block. Check llama_no_swap customization.")
  endif()

  if(NOT llama_mmap_step3 STREQUAL llama_mmap_body)
    file(CONFIGURE OUTPUT "${llama_mmap_copy}" CONTENT "${llama_mmap_step3}" @ONLY)
  endif()
endif()
