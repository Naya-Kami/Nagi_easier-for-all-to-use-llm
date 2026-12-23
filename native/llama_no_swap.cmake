# Avoid aggressive full-file prefetching and read-ahead in llama.cpp when free
# physical RAM does not have ample headroom above the model size, and release
# clean model file pages on unmap/unload so the OS keeps writable RAM off SSD swap.

set(llama_mmap_src "${ENGINES}/llama/src/llama-mmap.cpp")
nagi_patch_source(llama "${llama_mmap_src}" nagi-llama-mmap.cpp
[=[#ifdef _POSIX_MAPPED_FILES
    std::vector<std::pair<size_t, size_t>> mapped_fragments;

    impl(struct llama_file * file, size_t prefetch, bool numa, const llama_mmap::ranges & lazy_ranges) {
        size = file->size();
        int fd = file->file_id();
        int flags = MAP_SHARED;
        if (numa) { prefetch = 0; }
#ifdef __linux__
        if (posix_fadvise(fd, 0, 0, POSIX_FADV_SEQUENTIAL)) {
            LLAMA_LOG_WARN("warning: posix_fadvise(.., POSIX_FADV_SEQUENTIAL) failed: %s\n",
                    strerror(errno));
        }
        // MAP_POPULATE would fault in the lazy ranges too
        if (prefetch && lazy_ranges.empty()) { flags |= MAP_POPULATE; }
#endif]=]
[=[#ifdef _POSIX_MAPPED_FILES
    std::vector<std::pair<size_t, size_t>> mapped_fragments;
#ifdef __linux__
    int mapped_fd = -1;
#endif

    impl(struct llama_file * file, size_t prefetch, bool numa, const llama_mmap::ranges & lazy_ranges) {
        size = file->size();
        int fd = file->file_id();
        int flags = MAP_SHARED;
        if (numa) { prefetch = 0; }
#ifdef __linux__
        bool tight_ram = false;
        {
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
                tight_ram = true;
                prefetch = 0;
            }
        }
        if (posix_fadvise(fd, 0, 0, tight_ram ? POSIX_FADV_RANDOM : POSIX_FADV_SEQUENTIAL)) {
            LLAMA_LOG_WARN("warning: posix_fadvise failed: %s\n",
                    strerror(errno));
        }
        // MAP_POPULATE would fault in the lazy ranges too
        if (prefetch && lazy_ranges.empty()) { flags |= MAP_POPULATE; }
#endif]=])

# Apply POSIX pagecache eviction, macOS prefetch guard, and Windows Working Set
# eviction / prefetch guard to the already-copied build-local file.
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
    message(FATAL_ERROR "Unknown llama-mmap.cpp __APPLE__ header block. Check llama_no_swap customization.")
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
    message(FATAL_ERROR "Unknown llama-mmap.cpp POSIX prefetch block. Check llama_no_swap customization.")
  endif()

  set(llama_posix_unmap_orig [=[        void * next_page_start = (uint8_t *) addr + first;

        if (munmap(next_page_start, len)) {]=])
  set(llama_posix_unmap_new [=[        void * next_page_start = (uint8_t *) addr + first;

#ifdef __linux__
        posix_madvise(next_page_start, len, POSIX_MADV_DONTNEED);
        if (mapped_fd >= 0) {
            posix_fadvise(mapped_fd, first, len, POSIX_FADV_DONTNEED);
        }
#endif
        if (munmap(next_page_start, len)) {]=])
  string(REPLACE "${llama_posix_unmap_orig}" "${llama_posix_unmap_new}" llama_mmap_step3 "${llama_mmap_step2}")
  if(llama_mmap_step3 STREQUAL llama_mmap_step2)
    message(FATAL_ERROR "Unknown llama-mmap.cpp POSIX unmap_fragment block. Check llama_no_swap customization.")
  endif()

  set(llama_posix_dtor_orig [=[    ~impl() {
        for (const auto & frag : mapped_fragments) {
            if (munmap((char *) addr + frag.first, frag.second - frag.first)) {
                LLAMA_LOG_WARN("warning: munmap failed: %s\n", strerror(errno));
            }
        }
    }]=])
  set(llama_posix_dtor_new [=[    ~impl() {
        for (const auto & frag : mapped_fragments) {
#ifdef __linux__
            posix_madvise((char *) addr + frag.first, frag.second - frag.first, POSIX_MADV_DONTNEED);
#endif
            if (munmap((char *) addr + frag.first, frag.second - frag.first)) {
                LLAMA_LOG_WARN("warning: munmap failed: %s\n", strerror(errno));
            }
        }
#ifdef __linux__
        if (mapped_fd >= 0) {
            posix_fadvise(mapped_fd, 0, 0, POSIX_FADV_DONTNEED);
            close(mapped_fd);
            mapped_fd = -1;
        }
#endif
    }]=])
  string(REPLACE "${llama_posix_dtor_orig}" "${llama_posix_dtor_new}" llama_mmap_step4 "${llama_mmap_step3}")
  if(llama_mmap_step4 STREQUAL llama_mmap_step3)
    message(FATAL_ERROR "Unknown llama-mmap.cpp POSIX destructor block. Check llama_no_swap customization.")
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
  string(REPLACE "${llama_win_pf_orig}" "${llama_win_pf_new}" llama_mmap_step5 "${llama_mmap_step4}")
  if(llama_mmap_step5 STREQUAL llama_mmap_step4)
    message(FATAL_ERROR "Unknown llama-mmap.cpp Windows PrefetchVirtualMemory block. Check llama_no_swap customization.")
  endif()

  set(llama_win_evict_orig [=[    void unmap_fragment(size_t first, size_t last) {
        GGML_UNUSED(first);
        GGML_UNUSED(last);
    }

    ~impl() {
        if (hMapping) {
            if (addr) {
                if (!UnmapViewOfFile(addr)) {]=])
  set(llama_win_evict_new [=[    void unmap_fragment(size_t first, size_t last) {
        if (addr && last > first && first < size) {
            const size_t clamped = std::min(last, size);
            VirtualUnlock((char *) addr + first, clamped - first);
        }
    }

    ~impl() {
        if (hMapping) {
            if (addr) {
                VirtualUnlock(addr, size);
                if (!UnmapViewOfFile(addr)) {]=])
  string(REPLACE "${llama_win_evict_orig}" "${llama_win_evict_new}" llama_mmap_step6 "${llama_mmap_step5}")
  if(llama_mmap_step6 STREQUAL llama_mmap_step5)
    message(FATAL_ERROR "Unknown llama-mmap.cpp Windows unmap/destructor block. Check llama_no_swap customization.")
  endif()

  # impl's destructor is not called if mmap or the fragment allocation
  # throws. Duplicate the descriptor only once construction can succeed.
  set(llama_fragments [=[        mapped_fragments.emplace_back(0, file->size());]=])
  string(REPLACE "${llama_fragments}" [=[        mapped_fragments.emplace_back(0, file->size());
#ifdef __linux__
        mapped_fd = fcntl(fd, F_DUPFD_CLOEXEC, 0);
#endif]=] llama_mmap_final "${llama_mmap_step6}")
  if(llama_mmap_final STREQUAL llama_mmap_step6)
    message(FATAL_ERROR "Unknown llama-mmap.cpp fragment initialization.")
  endif()
  file(CONFIGURE OUTPUT "${llama_mmap_copy}" CONTENT "${llama_mmap_final}" @ONLY)
endif()
