// Optional arm64 device test. Use the exact dispatch table and quantizers
// from the selected ggml build, including formats with packed block sums.
#include <asm/hwcap.h>
#include <sys/auxv.h>
#include <ggml-cpu.h>
#include <cmath>
#include <cstdio>
#include <type_traits>

extern "C" {
using Dot = std::remove_pointer_t<ggml_vec_dot_t>;
#define NAGI_DOT(fn) Dot __real_##fn, nagi_##fn, fn;
#include "arm_dotprod.inc"
#undef NAGI_DOT
}

struct Kernel {
    const char* name;
    ggml_vec_dot_t original, fast, selected;
};
static const Kernel kernels[] = {
#define NAGI_DOT(fn) {#fn, __real_##fn, nagi_##fn, fn},
#include "arm_dotprod.inc"
#undef NAGI_DOT
};

static bool check(const Kernel& kernel, bool supported) {
    constexpr int n = 1024;
    float x[n], y[n], weights[n];
    alignas(64) unsigned char a[2*n], b[2*n];
    for (int i = 0; i < n; ++i) {
        x[i] = ((i * 37) % 101 - 50) / 200.f;
        y[i] = ((i * 17) % 113 - 56) / 150.f;
        weights[i] = 1.f;
    }
    for (int i = 0; i < GGML_TYPE_COUNT; ++i) {
        auto type = static_cast<ggml_type>(i);
        auto* traits = ggml_get_type_traits_cpu(type);
        if (traits->vec_dot != kernel.selected) continue;
        ggml_quantize_chunk(type, x, a, 0, 1, n, weights);
        ggml_get_type_traits_cpu(traits->vec_dot_type)->from_float(y, b, n);
        auto call = [&](ggml_vec_dot_t fn) {
            float result = NAN;
            fn(n, &result, 0, a, 0, b, 0, 1);
            return result;
        };
        float base = call(kernel.original);
        float expected = supported ? call(kernel.fast) : base;
        return std::isfinite(base) && std::abs(expected - base) < 1e-4f &&
               call(traits->vec_dot) == expected;
    }
    return false;
}

int main() {
    ggml_cpu_init();
    const bool supported = (getauxval(AT_HWCAP) & HWCAP_ASIMDDP) != 0;
    for (const auto& kernel : kernels) {
        if (!check(kernel, supported)) {
            std::fprintf(stderr, "failed: %s\n", kernel.name);
            return 1;
        }
    }
    std::printf("arm64 quantized dot products OK (ASIMDDP=%d)\n", supported);
}
