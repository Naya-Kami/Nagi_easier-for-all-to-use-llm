include("${CMAKE_CURRENT_LIST_DIR}/gpu.cmake")
add_subdirectory("${ENGINES}/${ENGINE}" core)

# Apply small changes to the pinned engines in the build directory. Keep
# upstream sources intact, including when building multiple ABIs in parallel.
function(nagi_patch_source target source output pattern replacement)
  set_property(DIRECTORY APPEND PROPERTY CMAKE_CONFIGURE_DEPENDS "${source}")
  file(READ "${source}" original)
  string(REPLACE "${pattern}" "${replacement}" patched "${original}")
  if(patched STREQUAL original)
    # Subsequent patches read the generated copy. Never reuse one left
    # behind by a build against another engine revision.
    message(FATAL_ERROR "Cannot patch ${source} for ${output}. Restore the pinned sources with fetch-engines.sh.")
  endif()
  set(generated "${CMAKE_CURRENT_BINARY_DIR}/${output}")
  file(CONFIGURE OUTPUT "${generated}" CONTENT "${patched}" @ONLY)
  get_filename_component(source_dir "${source}" DIRECTORY)
  set_property(SOURCE "${generated}" TARGET_DIRECTORY ${target} APPEND PROPERTY INCLUDE_DIRECTORIES "${source_dir}")
  set_source_files_properties("${source}" TARGET_DIRECTORY ${target} PROPERTIES HEADER_FILE_ONLY TRUE)
  target_sources(${target} PRIVATE "${generated}")
endfunction()

# Keep short barriers entirely in userspace. If a worker is preempted,
# periodically give it a chance to run, without changing the atomic fences.
nagi_patch_source(ggml-cpu "${ENGINES}/${ENGINE}/ggml/src/ggml-cpu/ggml-cpu.c" nagi-ggml-cpu.c
  [=[    while (atomic_load_explicit(&tp->n_barrier_passed, memory_order_relaxed) == n_passed) {
        ggml_thread_cpu_relax();
    }]=]
  [=[    unsigned spins = 0;
    int64_t since = 0;
    while (atomic_load_explicit(&tp->n_barrier_passed, memory_order_relaxed) == n_passed) {
        ggml_thread_cpu_relax();
        if (++spins == 256) {
            spins = 0;
            const int64_t now = ggml_time_us();
            if (!since) {
                since = now;
            } else if (now - since >= 64) {
                sched_yield();
            }
        }
    }]=])

set(backend_src "${ENGINES}/${ENGINE}/ggml/src/ggml-backend.cpp")
nagi_patch_source(ggml-base "${backend_src}" nagi-ggml-backend.cpp
  [=[#include "ggml-backend.h"]=]
  [=[#include "resident.h"
#include "ggml-backend.h"]=])
set(backend_copy "${CMAKE_CURRENT_BINARY_DIR}/nagi-ggml-backend.cpp")
target_include_directories(ggml-base PRIVATE "${CMAKE_CURRENT_LIST_DIR}" "${ENGINES}/${ENGINE}/ggml/src")
file(READ "${backend_copy}" backend)
string(REPLACE "    ggml_aligned_free(buffer->context, buffer->size);"
  "    nagi_resident::unpin(buffer->context);\n    ggml_aligned_free(buffer->context, buffer->size);" backend "${backend}")
string(REPLACE "    return ggml_backend_buffer_init(buft, ggml_backend_cpu_buffer_i, data, size);"
  "    nagi_resident::pin(data, size);\n    return ggml_backend_buffer_init(buft, ggml_backend_cpu_buffer_i, data, size);" backend "${backend}")
if(NOT backend MATCHES "nagi_resident::pin" OR NOT backend MATCHES "nagi_resident::unpin")
  message(FATAL_ERROR "Cannot apply memory residency hooks to ${backend_src}. Restore the pinned sources with fetch-engines.sh.")
endif()
file(CONFIGURE OUTPUT "${backend_copy}" CONTENT "${backend}" @ONLY)

if(GGML_AVAILABLE_BACKENDS STREQUAL "ggml-cpu")
  # ggml otherwise reserves space for 30 cross-device inputs per graph
  # node. A CPU-only worker has no device boundaries. Keep a nonzero
  # initial capacity for the scheduler's growable lists.
  set_property(SOURCE "${backend_copy}"
    TARGET_DIRECTORY ggml-base APPEND PROPERTY COMPILE_DEFINITIONS GGML_SCHED_MAX_SPLIT_INPUTS=1)
endif()

if(ENGINE STREQUAL "sd")
  include("${CMAKE_CURRENT_LIST_DIR}/sd_single_step.cmake")
  include("${CMAKE_CURRENT_LIST_DIR}/sd_compat.cmake")
  include("${CMAKE_CURRENT_LIST_DIR}/sd_no_swap.cmake")
elseif(ENGINE STREQUAL "llama")
  include("${CMAKE_CURRENT_LIST_DIR}/llama_no_swap.cmake")
endif()
include("${CMAKE_CURRENT_LIST_DIR}/wifi.cmake")
