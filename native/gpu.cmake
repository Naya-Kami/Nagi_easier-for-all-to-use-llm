# Vulkan builds live alongside CPU builds so a missing driver/loader never
# prevents the CPU worker from starting. Metal ships with macOS.
option(NAGI_VULKAN "Enable Vulkan inference in this engine build" OFF)
set(GGML_VULKAN ${NAGI_VULKAN} CACHE BOOL "" FORCE)
if(ENGINE STREQUAL "sd")
  set(SD_VULKAN ${NAGI_VULKAN} CACHE BOOL "" FORCE)
  if(APPLE)
    set(SD_METAL ON CACHE BOOL "" FORCE)
  endif()
endif()

if(NAGI_VULKAN AND CMAKE_CROSSCOMPILING)
  # Reuse platform-neutral SDK headers without putting the host's system
  # include directory (and libc headers) on a cross compiler's search path.
  # MinGW's target prefixes can omit the host's /usr even when the Debian
  # Vulkan development package is installed. Prefer an explicit SDK.
  find_path(NAGI_VK_HEADERS vulkan/vulkan.hpp HINTS "$ENV{VULKAN_SDK}/include"
            PATHS /usr/local/include /usr/include
            NO_CMAKE_FIND_ROOT_PATH REQUIRED)
  get_filename_component(nagi_vk_prefix "${NAGI_VK_HEADERS}" DIRECTORY)
  set(vk_include "${CMAKE_BINARY_DIR}/vk-include")
  file(COPY "${NAGI_VK_HEADERS}/vulkan" "${NAGI_VK_HEADERS}/vk_video" DESTINATION "${vk_include}")
  set(Vulkan_INCLUDE_DIR "${vk_include}" CACHE PATH "" FORCE)
  if(ENGINE STREQUAL "sd")
    find_package(SPIRV-Headers CONFIG REQUIRED HINTS "$ENV{VULKAN_SDK}" "${nagi_vk_prefix}" NO_CMAKE_FIND_ROOT_PATH)
    find_path(NAGI_SPIRV_HEADERS spirv/unified1/spirv.hpp HINTS "${NAGI_VK_HEADERS}"
              PATHS /usr/local/include /usr/include
              NO_CMAKE_FIND_ROOT_PATH REQUIRED)
    file(COPY "${NAGI_SPIRV_HEADERS}/spirv" DESTINATION "${vk_include}")
    find_program(Vulkan_GLSLC_EXECUTABLE glslc HINTS "$ENV{VULKAN_SDK}/bin" "${nagi_vk_prefix}/bin"
                 NO_CMAKE_FIND_ROOT_PATH REQUIRED)
  endif()
  if(MINGW AND (NOT Vulkan_LIBRARY OR NOT EXISTS "${Vulkan_LIBRARY}"))
    # MinGW does not ship a Vulkan import library. Only the export list
    # is needed at build time. The installed graphics driver supplies the DLL.
    set(vk_def "${CMAKE_BINARY_DIR}/vulkan-1.def")
    file(DOWNLOAD "https://raw.githubusercontent.com/KhronosGroup/Vulkan-Loader/v1.4.309/loader/vulkan-1.def"
           "${vk_def}" TLS_VERIFY ON
           EXPECTED_HASH SHA256=9ba339b7f5ee2df28487698a6840ecf095fac58b415c2c89ad9f161e9d316378)
    set(Vulkan_LIBRARY "${CMAKE_BINARY_DIR}/libvulkan-1.a" CACHE FILEPATH "" FORCE)
    execute_process(COMMAND "${CMAKE_DLLTOOL}" -d "${vk_def}" -l "${Vulkan_LIBRARY}"
                    COMMAND_ERROR_IS_FATAL ANY)
  endif()
endif()
