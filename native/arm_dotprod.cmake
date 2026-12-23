# Compile just the quantized dot products a second time. Never raise the
# instruction set for the library that Android loads on every arm64 device.
set(cpu_src "${ENGINES}/${ENGINE}/ggml/src/ggml-cpu")
add_library(nagi_dotprod OBJECT "${cpu_src}/arch/arm/quants.c")
target_include_directories(nagi_dotprod PRIVATE "$<TARGET_PROPERTY:ggml-cpu,INCLUDE_DIRECTORIES>")
target_compile_options(nagi_dotprod PRIVATE -march=armv8-a+dotprod -fvisibility=hidden)
# These three row quantizers are in the same source file. Keep using the
# original ones and let the linker discard the unused copies.
target_compile_definitions(nagi_dotprod PRIVATE
  quantize_row_q8_0=nagi_quantize_row_q8_0
  quantize_row_q8_1=nagi_quantize_row_q8_1
  quantize_row_q8_K=nagi_quantize_row_q8_K)

# Both pinned ggml versions expose the same set of ARM dot products.
set(dispatch "")
set(wrappers "")
foreach(pair
    q1_0_q8_0 q2_0_q8_0 q4_0_q8_0 q4_1_q8_1 q5_0_q8_0 q5_1_q8_1 q8_0_q8_0
    q2_K_q8_K q3_K_q8_K q4_K_q8_K q5_K_q8_K q6_K_q8_K
    iq1_s_q8_K iq1_m_q8_K iq2_xxs_q8_K iq2_xs_q8_K iq2_s_q8_K
    iq3_xxs_q8_K iq3_s_q8_K iq4_nl_q8_0 iq4_xs_q8_K
    tq1_0_q8_K tq2_0_q8_K mxfp4_q8_0 nvfp4_q8_0)
  set(fn "ggml_vec_dot_${pair}")
  target_compile_definitions(nagi_dotprod PRIVATE "${fn}=nagi_${fn}")
  list(APPEND wrappers "-Wl,--wrap=${fn}")
  string(APPEND dispatch "NAGI_DOT(${fn})\n")
endforeach()
file(GENERATE OUTPUT "${CMAKE_CURRENT_BINARY_DIR}/arm_dotprod.inc" CONTENT "${dispatch}")
add_executable(nagi_dotprod_check EXCLUDE_FROM_ALL ../tests/arm_dotprod.cpp)
target_link_libraries(nagi_dotprod_check PRIVATE ggml)
foreach(target nagi_${ENGINE} nagi_dotprod_check)
  target_link_options(${target} PRIVATE ${wrappers})
  target_include_directories(${target} PRIVATE "${CMAKE_CURRENT_BINARY_DIR}")
  target_sources(${target} PRIVATE arm_dotprod.cpp $<TARGET_OBJECTS:nagi_dotprod>)
endforeach()
