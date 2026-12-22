# Avoid aggressive MAP_POPULATE / MADV_WILLNEED full-file faulting in llama.cpp
# when free physical RAM does not have ample headroom above the model size, so
# model loading does not force kswapd to swap anonymous pages to SSD.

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
            if (const char * env_lim = getenv("NAGI_RAM_LIMIT_MIB"); env_lim && *env_lim) {
                char * endp = nullptr;
                const unsigned long long mib = strtoull(env_lim, &endp, 10);
                if (endp != env_lim && *endp == '\0' && mib <= (UINT64_MAX >> 20)) {
                    const uint64_t lim_bytes = mib * 1024ULL * 1024ULL;
                    avail_bytes = have_avail ? std::min(avail_bytes, lim_bytes) : lim_bytes;
                    have_avail = true;
                }
            }
            if (have_avail && file->size() > avail_bytes / 2) {
                prefetch = 0;
            }
        }
        // MAP_POPULATE would fault in the lazy ranges too
        if (prefetch && lazy_ranges.empty()) { flags |= MAP_POPULATE; }]=])
