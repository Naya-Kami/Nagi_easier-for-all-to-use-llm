# Only the read-only mappings registered by each loader are cacheable. In
# particular ggml also labels some mutable KV buffers as WEIGHTS.
set(wifi_dir "${CMAKE_CURRENT_LIST_DIR}/wifi")
target_sources(ggml-cpu PRIVATE "${wifi_dir}/wifi.cpp" "${wifi_dir}/monocypher.c")
target_include_directories(ggml-cpu PRIVATE "${wifi_dir}")
if(NAGI_VULKAN OR GGML_METAL)
  target_compile_definitions(ggml-cpu PRIVATE NAGI_WIFI_GPU)
endif()
if(WIN32)
  target_link_libraries(ggml-cpu PRIVATE ws2_32 iphlpapi bcrypt)
endif()
function(nagi_wifi_patch path pattern replacement)
  file(READ "${path}" before)
  string(REPLACE "${pattern}" "${replacement}" after "${before}")
  if(before STREQUAL after)
    message(FATAL_ERROR "Wi-Fi integration needs updating for ${path}")
  endif()
  file(CONFIGURE OUTPUT "${path}" CONTENT "${after}" @ONLY)
endfunction()

set(cpu_file "${CMAKE_CURRENT_BINARY_DIR}/nagi-ggml-cpu.c")
nagi_wifi_patch("${cpu_file}" "struct ggml_threadpool {" [=[
#include "dispatch.h"
struct ggml_threadpool {
    bool nagi_remote, nagi_ready;
]=])
# All threads see the same result before entering the local kernels (which
# have their own barriers). The graph's next-node barrier protects reuse.
nagi_wifi_patch("${cpu_file}" "                ggml_compute_forward_mul_mat(params, tensor);" [=[
                if (nagi_wifi_enabled() && !params->use_ref && ggml_is_matrix(tensor->src[0]) &&
                    ggml_nbytes(tensor->src[0]) >= 256*1024) {
                    struct ggml_threadpool * pool = params->threadpool;
                    if (params->ith == 0) pool->nagi_ready = false;
                    ggml_barrier(pool);
                    // A network round trip can take much longer than a CPU
                    // kernel. Sleep peer threads instead of spinning through it.
                    if (params->ith == 0) {
                        bool done = nagi_wifi_compute(tensor, params->nth);
                        ggml_mutex_lock(&pool->mutex);
                        pool->nagi_remote = done;
                        pool->nagi_ready = true;
                        ggml_cond_broadcast(&pool->cond);
                        ggml_mutex_unlock(&pool->mutex);
                    } else {
                        ggml_mutex_lock_shared(&pool->mutex);
                        while (!pool->nagi_ready) ggml_cond_wait(&pool->cond, &pool->mutex);
                        ggml_mutex_unlock_shared(&pool->mutex);
                    }
                    if (pool->nagi_remote) break;
                }
                ggml_compute_forward_mul_mat(params, tensor);]=])

target_include_directories(${link_lib} PRIVATE "${wifi_dir}")
if(ENGINE STREQUAL "llama")
  nagi_wifi_patch("${llama_mmap_copy}" "struct llama_mmap::impl {" [=[#include "dispatch.h"
struct llama_mmap::impl {]=])
  nagi_wifi_patch("${llama_mmap_copy}" "        if (munmap(next_page_start, len)) {" [=[        nagi_wifi_trim(this, next_page_start, len);
        if (munmap(next_page_start, len)) {]=])
  # Remote placement is demand-driven. A full eager read would pull the
  # helper's share into the initiating device's working set before upload.
  nagi_wifi_patch("${llama_mmap_copy}" "file, prefetch, numa, lazy_ranges)) {}"
    "file, nagi_wifi_enabled() ? 0 : prefetch, numa, lazy_ranges)) {}")
  nagi_wifi_patch("${llama_mmap_copy}" [=[numa, lazy_ranges)) {}
llama_mmap::~llama_mmap() = default;]=] [=[numa, lazy_ranges)) {
    nagi_wifi_map(pimpl.get(), addr(), size());
}
llama_mmap::~llama_mmap() { nagi_wifi_unmap(pimpl.get()); }]=])
else()
  nagi_wifi_patch("${sd_util_copy}" "class MmapWrapperImpl :" [=[#include "dispatch.h"
class MmapWrapperImpl :]=])
  nagi_wifi_patch("${sd_util_copy}" "~MmapWrapperImpl() override {" [=[~MmapWrapperImpl() override {
        nagi_wifi_unmap(this);]=])
  foreach(handles IN ITEMS "file_handle, mapping_handle" "file_descriptor")
    nagi_wifi_patch("${sd_util_copy}" "return std::make_unique<MmapWrapperImpl>(mapped_data, file_size, ${handles});"
      "auto result = std::make_unique<MmapWrapperImpl>(mapped_data, file_size, ${handles});\n    if (!writable) nagi_wifi_map(result.get(), mapped_data, file_size);\n    return result;")
  endforeach()
endif()
