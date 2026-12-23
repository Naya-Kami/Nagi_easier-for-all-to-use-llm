#include <asm/hwcap.h>
#include <sys/auxv.h>
#include <ggml-cpu.h>
#include <type_traits>

// Linux only advertises ASIMDDP when the process can safely use it on
// every core. Check once at library load, outside the matrix inner loops.
static const bool hasDotProd = (getauxval(AT_HWCAP) & HWCAP_ASIMDDP) != 0;

extern "C" {
using Dot = std::remove_pointer_t<ggml_vec_dot_t>;
#define NAGI_DOT(fn)                                                            \
    Dot __real_##fn, nagi_##fn;                                                \
    __attribute__((visibility("hidden")))                                       \
    void __wrap_##fn(int n, float* s, size_t bs, const void* x, size_t bx,      \
                     const void* y, size_t by, int rows) {                      \
        if (hasDotProd) nagi_##fn(n, s, bs, x, bx, y, by, rows);                \
        else __real_##fn(n, s, bs, x, bx, y, by, rows);                         \
    }
#include "arm_dotprod.inc"
#undef NAGI_DOT
}
