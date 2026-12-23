# Compile optimized kernels separately so a portable worker can
# take advantage of newer CPUs without requiring them for startup.
set(cpu_src "${ENGINES}/${ENGINE}/ggml/src/ggml-cpu")
add_library(nagi_fast_matmul OBJECT "${cpu_src}/llamafile/sgemm.cpp")
target_include_directories(nagi_fast_matmul PRIVATE "$<TARGET_PROPERTY:ggml-cpu,INCLUDE_DIRECTORIES>")
target_compile_definitions(nagi_fast_matmul PRIVATE llamafile_sgemm=nagi_fast_sgemm)
if(CMAKE_SYSTEM_PROCESSOR MATCHES "^(aarch64|arm64)$")
  target_compile_options(nagi_fast_matmul PRIVATE -march=armv8-a+dotprod)
else()
  target_compile_options(nagi_fast_matmul PRIVATE -mavx2 -mf16c -mfma
    -mavx512f -mavx512vl -mavx512bw -mavx512dq -mavx512vnni)
  # K and IQ weights use ggml's tiled path before it tries llamafile.
  # The VNNI path packs its input differently. Give the packing routines
  # and template instantiations unique names so the linker keeps both.
  target_sources(nagi_fast_matmul PRIVATE
    "${cpu_src}/tiled/tiled.cpp" "${cpu_src}/tiled/tiled-kernel.cpp")
  set(tiled_api ggml_tiled_wdata_size ggml_compute_forward_mul_mat_tiled
    ggml_compute_forward_mul_mat_id_tiled)
  foreach(symbol ${tiled_api} tiled_run_microtile tiled_repack_src0 tiled_repack_src1)
    target_compile_definitions(nagi_fast_matmul PRIVATE "${symbol}=nagi_${symbol}")
  endforeach()
endif()

function(nagi_use_fast_matmul target)
  target_sources(${target} PRIVATE "${CMAKE_CURRENT_FUNCTION_LIST_DIR}/fast_matmul.cpp"
    $<TARGET_OBJECTS:nagi_fast_matmul>)
  target_include_directories(${target} PRIVATE "${cpu_src}")
  target_link_options(${target} PRIVATE "-Wl,--wrap=llamafile_sgemm")
  foreach(symbol IN LISTS tiled_api)
    target_link_options(${target} PRIVATE "-Wl,--wrap=${symbol}")
  endforeach()
endfunction()

add_executable(nagi_matmul_check EXCLUDE_FROM_ALL "${CMAKE_CURRENT_LIST_DIR}/../tests/matmul.cpp")
target_link_libraries(nagi_matmul_check PRIVATE ggml)
if(MINGW)
  target_link_options(nagi_matmul_check PRIVATE -static -static-libgcc -static-libstdc++)
endif()
nagi_use_fast_matmul(nagi_matmul_check)
