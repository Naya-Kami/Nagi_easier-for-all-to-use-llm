#pragma once
#include <ggml-backend.h>
#include "wifi/control.h"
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
    return !nagiWifiPeers().empty();
}

inline const char* nagiComputeMode() {
    const char* mode = std::getenv("NAGI_COMPUTE");
    return mode ? mode : "auto";
}

// Distributed matrices must reach the CPU dispatcher before individual
// row ranges can run on a GPU. Keep the user's choice for those ranges.
inline const char* nagiGraphMode() {
    return nagiDistributed() ? "cpu" : nagiComputeMode();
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
    std::printf("D %s\n", nagiDistributed() ? "wifi" : device.kind);
    std::fflush(stdout);
}
#else
#include <jni.h>
inline bool nagiSetWifiPeers(JNIEnv* env, jstring value) {
    if (!value || size_t(env->GetStringUTFLength(value)) > nagiMaxWifiConfig) return false;
    const char* raw = env->GetStringUTFChars(value, nullptr);
    if (!raw) return false;
    try { nagiWifiPeers().assign(raw); }
    catch (...) {
        env->ReleaseStringUTFChars(value, raw);
        return false;
    }
    env->ReleaseStringUTFChars(value, raw);
    return true;
}

inline void nagiReportDevice(JNIEnv* env, jobject service, const NagiDevice& device) {
    if (!env || !service) return;
    jclass cls = env->GetObjectClass(service);
    if (!cls) return;
    jmethodID method = env->GetMethodID(cls, "device", "(Ljava/lang/String;)V");
    env->DeleteLocalRef(cls);
    if (!method) return;
    jstring kind = env->NewStringUTF(nagiDistributed() ? "wifi" : device.kind);
    if (!kind) return;
    env->CallVoidMethod(service, method, kind);
    env->DeleteLocalRef(kind);
}
#endif
