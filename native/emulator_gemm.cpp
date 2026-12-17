// CPU emulation makes a single large matrix product extremely slow on a
// software AVD. Use the Android graphics driver there only. No other process
// receives weights, prompts or images. Other ggml operators stay on the CPU.
#include "ggml-cpu-impl.h"
#include "gles_product.h"
#include <android/log.h>
#include <sys/system_properties.h>

namespace {
using nagi_gl::Product;
using nagi_gl::Type;
thread_local Product product;
thread_local bool enabled = false;
thread_local bool reported = false;

bool type(ggml_type t, Type &out) {
    switch (t) {
    case GGML_TYPE_F16:
        out = Type::Half;
        return true;
    case GGML_TYPE_BF16:
        out = Type::BFloat;
        return true;
    case GGML_TYPE_F32:
        out = Type::Float;
        return true;
    default:
        return false;
    }
}
bool multiply(ggml_tensor *dst) {
    const ggml_tensor *a = dst->src[0], *b = dst->src[1];
    Type at, bt;
    if (!a || !b || !a->data || !b->data || !dst->data || !type(a->type, at) || !type(b->type, bt) ||
        dst->type != GGML_TYPE_F32 || dst->op_params[1] != 0 || !ggml_is_contiguous(a) ||
        !ggml_is_contiguous(b) || !ggml_is_contiguous(dst))
        return false;
    const auto m = a->ne[1], n = b->ne[1], k = a->ne[0];
    if (m <= 0 || n <= 0 || k <= 0 || m > 1048576 || n > 1048576 || k > 32768 ||
        ((m % 4 || k % 4) && (m > 4096 || n > 4096 || k > 4096)) ||
        m * n * k < 65536 || k != b->ne[0] || m != dst->ne[0] || n != dst->ne[1])
        return false;
    for (int dim = 2; dim <= 3; dim++) {
        if (a->ne[dim] <= 0 || b->ne[dim] <= 0 || b->ne[dim] != dst->ne[dim] || b->ne[dim] % a->ne[dim] != 0)
            return false;
    }
    const auto r2 = b->ne[2] / a->ne[2], r3 = b->ne[3] / a->ne[3];
    for (int64_t z = 0; z < b->ne[3]; ++z)
        for (int64_t y = 0; y < b->ne[2]; ++y) {
            const auto *left =
                static_cast<const uint8_t *>(a->data) + (y / r2) * a->nb[2] + (z / r3) * a->nb[3];
            const auto *right = static_cast<const uint8_t *>(b->data) + y * b->nb[2] + z * b->nb[3];
            auto *dest = static_cast<uint8_t *>(dst->data) + y * dst->nb[2] + z * dst->nb[3];
            if (!product.multiply({left, at, int(m), int(k)}, {right, bt, int(n), int(k)},
                                  reinterpret_cast<float *>(dest))) {
                enabled = false;
                __android_log_print(ANDROID_LOG_WARN, "NagiGemm", "GLES unavailable, falling back to CPU");
                return false;
            }
        }
    if (!reported) {
        __android_log_print(ANDROID_LOG_INFO, "NagiGemm", "Android GLES matrix products active");
        reported = true;
    }
    return true;
}
} // namespace

bool nagiStartEmulatorGemm() {
    char emulator[PROP_VALUE_MAX] = {};
    if (__system_property_get("ro.kernel.qemu", emulator) != 1 || emulator[0] != '1')
        return false;
    enabled = product.start() && product.check();
    return enabled;
}

// ggml offers an optional CPU extension point before its reference kernel.
// Link only the diffusion library's extension dispatch here. Delegating to
// the original dispatcher on failure lets ggml recompute the entire output.
extern "C" bool __real_ggml_cpu_extra_compute_forward(ggml_compute_params *, ggml_tensor *);
extern "C" bool __wrap_ggml_cpu_extra_compute_forward(ggml_compute_params *params, ggml_tensor *t) {
    if (enabled && params->nth == 1 && !params->use_ref && t->op == GGML_OP_MUL_MAT) {
        try {
            if (multiply(t))
                return true;
        } catch (...) {
            enabled = false;
        }
    }
    return __real_ggml_cpu_extra_compute_forward(params, t);
}
