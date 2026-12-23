cmake_minimum_required(VERSION 3.20)
project(nagi_desktop_inference C CXX)

if(NOT ENGINE STREQUAL "llama" AND NOT ENGINE STREQUAL "sd")
  message(FATAL_ERROR "Specify -DENGINE=llama or -DENGINE=sd")
endif()

set(CMAKE_CXX_STANDARD 17)
set(CMAKE_CXX_STANDARD_REQUIRED ON)
set(CMAKE_POSITION_INDEPENDENT_CODE ON)
set(BUILD_SHARED_LIBS OFF)

# Portable desktop binaries: avoid AVX-512 SIGILL on older/consumer CPUs.
set(GGML_NATIVE OFF CACHE BOOL "" FORCE)
set(GGML_OPENMP OFF CACHE BOOL "" FORCE)
# Accelerate supported matrix products within the same CPU instruction set.
set(GGML_LLAMAFILE ON CACHE BOOL "" FORCE)
set(GGML_CCACHE OFF CACHE BOOL "" FORCE)
set(GGML_BACKEND_DL OFF CACHE BOOL "" FORCE)

if(APPLE)
  # Metal subdirectories also compile Objective-C++ sources.
  enable_language(OBJC OBJCXX)
  set(GGML_METAL ON CACHE BOOL "" FORCE)
  set(GGML_METAL_EMBED_LIBRARY ON CACHE BOOL "" FORCE)
else()
  set(GGML_AVX ON CACHE BOOL "" FORCE)
  set(GGML_AVX2 ON CACHE BOOL "" FORCE)
  set(GGML_FMA ON CACHE BOOL "" FORCE)
  set(GGML_F16C ON CACHE BOOL "" FORCE)
  set(GGML_AVX512 OFF CACHE BOOL "" FORCE)
  set(GGML_AVX512_VBMI OFF CACHE BOOL "" FORCE)
  set(GGML_AVX512_VNNI OFF CACHE BOOL "" FORCE)
  set(GGML_AVX512_BF16 OFF CACHE BOOL "" FORCE)
  set(GGML_AVX_VNNI OFF CACHE BOOL "" FORCE)
endif()

if(ENGINE STREQUAL "llama")
  set(LLAMA_BUILD_COMMON OFF CACHE BOOL "" FORCE)
  set(LLAMA_BUILD_TESTS OFF CACHE BOOL "" FORCE)
  set(LLAMA_BUILD_TOOLS OFF CACHE BOOL "" FORCE)
  set(LLAMA_BUILD_EXAMPLES OFF CACHE BOOL "" FORCE)
  set(LLAMA_BUILD_SERVER OFF CACHE BOOL "" FORCE)
  set(LLAMA_CURL OFF CACHE BOOL "" FORCE)
  set(link_lib llama)
  set(worker_src llama_worker.cpp)
else()
  set(SD_BUILD_EXAMPLES OFF CACHE BOOL "" FORCE)
  set(SD_WEBP OFF CACHE BOOL "" FORCE)
  set(SD_WEBM OFF CACHE BOOL "" FORCE)
  set(SD_OPENSSL OFF CACHE BOOL "" FORCE)
  set(SD_BUILD_PCH OFF CACHE BOOL "" FORCE)
  set(link_lib stable-diffusion)
  set(worker_src sd_worker.cpp)
endif()

if(MINGW)
  include(CheckSymbolExists)
  set(CMAKE_REQUIRED_DEFINITIONS "-D_WIN32_WINNT=0x0A00")
  check_symbol_exists(THREAD_POWER_THROTTLING_CURRENT_VERSION "windows.h" HAVE_THREAD_POWER_THROTTLING)
  add_compile_definitions(_WIN32_WINNT=0x0A00)
  if(NOT HAVE_THREAD_POWER_THROTTLING)
    add_compile_definitions(
      THREAD_POWER_THROTTLING_STATE=PROCESS_POWER_THROTTLING_STATE
      THREAD_POWER_THROTTLING_CURRENT_VERSION=PROCESS_POWER_THROTTLING_CURRENT_VERSION
      THREAD_POWER_THROTTLING_EXECUTION_SPEED=PROCESS_POWER_THROTTLING_EXECUTION_SPEED)
  endif()
endif()

include(../../native/engine.cmake)

if(MINGW)
  set(worker_rc "${CMAKE_CURRENT_SOURCE_DIR}/../win/worker.rc")
  if(ENGINE STREQUAL "llama")
    set_source_files_properties("${worker_rc}" PROPERTIES COMPILE_DEFINITIONS "NAGI_ENGINE_LLAMA")
  else()
    set_source_files_properties("${worker_rc}" PROPERTIES COMPILE_DEFINITIONS "NAGI_ENGINE_SD")
  endif()
  add_executable(nagi-${ENGINE} ${worker_src} "${worker_rc}")
  target_link_options(nagi-${ENGINE} PRIVATE -static -static-libgcc -static-libstdc++)
else()
  add_executable(nagi-${ENGINE} ${worker_src})
endif()

target_include_directories(nagi-${ENGINE} PRIVATE
  "${CMAKE_CURRENT_SOURCE_DIR}"
  "${CMAKE_CURRENT_SOURCE_DIR}/../../native")

if(ENGINE STREQUAL "sd")
  target_include_directories(nagi-${ENGINE} PRIVATE "${ENGINES}/sd/thirdparty")
endif()

target_link_libraries(nagi-${ENGINE} PRIVATE ${link_lib})

if((MINGW OR CMAKE_SYSTEM_NAME STREQUAL "Linux") AND
   CMAKE_SYSTEM_PROCESSOR MATCHES "^(x86_64|AMD64|amd64)$" AND
   CMAKE_CXX_COMPILER_ID MATCHES "^(GNU|Clang)$")
  include(../../native/fast_matmul.cmake)
  nagi_use_fast_matmul(nagi-${ENGINE})
endif()

if(APPLE)
  target_sources(nagi-${ENGINE} PRIVATE metal_device.mm)
  set_source_files_properties(metal_device.mm PROPERTIES COMPILE_OPTIONS "-fobjc-arc")
  target_link_libraries(nagi-${ENGINE} PRIVATE "-framework Metal")
endif()
