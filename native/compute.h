#pragma once
#include <ggml-backend.h>
#include <cstdlib>
#include <cstring>
#include <cstdio>
#include <string>

#ifdef __APPLE__
bool nagiMetalIntegrated();
#endif

// Each inference process serves one job. Only pass the selected device to
// llama.cpp, even on hybrid systems where ggml enumerates several GPUs.
struct NagiDevice {
    ggml_backend_dev_t devices[2] = {};
    const char* kind = "cpu";

    const char* backend() const {
        return devices[0] ? ggml_backend_dev_name(devices[0]) : "CPU";
    }
};

inline bool nagiDistributed() {
    const char* peers = std::getenv("NAGI_WIFI");
    return peers && *peers;
}

inline const char* nagiComputeMode() {
    if (nagiDistributed()) return "cpu";
    const char* mode = std::getenv("NAGI_COMPUTE");
    return mode ? mode : "auto";
}

inline const char* nagiGpuKind(ggml_backend_dev_t dev) {
    const auto type = ggml_backend_dev_type(dev);
    if (type != GGML_BACKEND_DEVICE_TYPE_IGPU && type != GGML_BACKEND_DEVICE_TYPE_GPU) return nullptr;
    // Forcing Vulkan devices visible can expose CPU rasterizers as GPUs.
    // List them for diagnostics but never select one as a physical card.
    if (const char* description = ggml_backend_dev_description(dev)) {
        std::string name(description);
        for (char& c : name) if (c >= 'A' && c <= 'Z') c += 'a' - 'A';
        if (name.find("llvmpipe") != std::string::npos ||
            name.find("lavapipe") != std::string::npos ||
            name.find("swiftshader") != std::string::npos) return "software";
    }
    if (type == GGML_BACKEND_DEVICE_TYPE_IGPU) return "integrated";
#ifdef __APPLE__
    if (nagiMetalIntegrated()) return "integrated";
#endif
    return "discrete";
}

// Use the same printable label for the picker and the saved choice.
inline std::string nagiGpuLabel(ggml_backend_dev_t dev) {
    const char* raw = ggml_backend_dev_description(dev);
    if (!raw) return {};
    std::string name(raw, std::strcspn(raw, "\r\n\t"));
    const auto first = name.find_first_not_of(' ');
    if (first == std::string::npos) return {};
    return name.substr(first, name.find_last_not_of(' ') - first + 1);
}

inline NagiDevice nagiSelectDevice(const char* mode) {
    NagiDevice selected;
    if (!std::strcmp(mode, "cpu")) return selected;
    const bool automatic = !std::strcmp(mode, "auto");
    // Desktop preferences use kind:ordinal:model. Count only matching names so
    // hot-plugging a different GPU cannot silently retarget a saved selection.
    const char* ordinal = std::strchr(mode, ':');
    const char* model = ordinal ? std::strchr(ordinal + 1, ':') : nullptr;
    size_t matching = 0;
    for (size_t i = 0; i < ggml_backend_dev_count(); ++i) {
        auto dev = ggml_backend_dev_get(i);
        const char* kind = nagiGpuKind(dev);
        if (!kind || !std::strcmp(kind, "software")) continue;
        const bool integrated = !std::strcmp(kind, "integrated");
        if (model) {
            if (nagiGpuLabel(dev) != model + 1) continue;
            if (size_t(ordinal - mode) != std::strlen(kind) ||
                std::strncmp(mode, kind, ordinal - mode)) continue;
            if (std::to_string(matching++) != std::string(ordinal + 1, model)) continue;
        } else if (!automatic && std::strcmp(mode, kind)) continue;
        if (!selected.devices[0] || !integrated) {
            selected.devices[0] = dev;
            selected.kind = kind;
        }
        if (!integrated || !automatic) break;
    }
    return selected;
}

#ifndef __ANDROID__
// Same enumeration as inference, without loading weights or creating a context.
inline int nagiListGpus() {
    for (size_t i = 0; i < ggml_backend_dev_count(); ++i) {
        auto dev = ggml_backend_dev_get(i);
        const char* kind = nagiGpuKind(dev);
        if (!kind) continue;
        const auto name = nagiGpuLabel(dev);
        if (!name.empty()) std::printf("%s\t%s\n", kind, name.c_str());
    }
    return 0;
}

// Drivers may enumerate a physical GPU but fail to create a logical device.
// Desktop runs this check in a short-lived process before starting inference.
inline int nagiProbeGpu() {
    auto choice = nagiSelectDevice(nagiComputeMode());
    if (!choice.devices[0]) return 1;
    auto backend = ggml_backend_dev_init(choice.devices[0], nullptr);
    if (!backend) return 1;
    ggml_backend_free(backend);
    return 0;
}

inline void nagiReportDevice(const NagiDevice& device) {
    std::printf("D %s\n", device.kind);
    std::fflush(stdout);
}
#else
#include <jni.h>
inline void nagiReportDevice(JNIEnv* env, jobject service, const NagiDevice& device) {
    auto method = env->GetMethodID(env->GetObjectClass(service), "device", "(Ljava/lang/String;)V");
    auto kind = env->NewStringUTF(device.kind);
    env->CallVoidMethod(service, method, kind);
    env->DeleteLocalRef(kind);
}
#endif
