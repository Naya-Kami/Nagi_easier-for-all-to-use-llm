#include <llamafile/sgemm.h>

#ifdef __aarch64__
#include <asm/hwcap.h>
#include <sys/auxv.h>
#else
#include <tiled/tiled.h>
#endif

// Keep this dispatcher and the rest of the worker on the baseline ISA.
// On x86 the compiler's CPU check also tests OS support for the register state.
static bool supported() {
#ifdef __aarch64__
    return (getauxval(AT_HWCAP) & HWCAP_ASIMDDP) != 0;
#else
    return __builtin_cpu_supports("avx512f") && __builtin_cpu_supports("avx512vl") &&
           __builtin_cpu_supports("avx512bw") && __builtin_cpu_supports("avx512dq") &&
           __builtin_cpu_supports("avx512vnni");
#endif
}

extern "C" {
decltype(llamafile_sgemm) __real_llamafile_sgemm, nagi_fast_sgemm;

bool __wrap_llamafile_sgemm(const ggml_compute_params* params, int64_t m, int64_t n, int64_t k,
                            const void* a, int64_t lda, const void* b, int64_t ldb, void* c,
                            int64_t ldc, int typeA, int typeB, int typeC) {
    static const auto multiply = supported() ? nagi_fast_sgemm : __real_llamafile_sgemm;
    return multiply(params, m, n, k, a, lda, b, ldb, c, ldc, typeA, typeB, typeC);
}

#ifndef __aarch64__
// Keep the workspace estimate, ordinary layers and expert layers on the
// same implementation, including on systems without AVX-512 register state.
#define NAGI_TILED(fn) decltype(fn) __real_##fn, nagi_##fn
NAGI_TILED(ggml_tiled_wdata_size);
NAGI_TILED(ggml_compute_forward_mul_mat_tiled);
NAGI_TILED(ggml_compute_forward_mul_mat_id_tiled);
#undef NAGI_TILED

size_t __wrap_ggml_tiled_wdata_size(int tasks, ggml_tensor* dst) {
    static const auto size = supported() ? nagi_ggml_tiled_wdata_size : __real_ggml_tiled_wdata_size;
    return size(tasks, dst);
}

bool __wrap_ggml_compute_forward_mul_mat_tiled(const ggml_compute_params* params, ggml_tensor* dst) {
    static const auto multiply = supported() ? nagi_ggml_compute_forward_mul_mat_tiled
                                              : __real_ggml_compute_forward_mul_mat_tiled;
    return multiply(params, dst);
}

bool __wrap_ggml_compute_forward_mul_mat_id_tiled(const ggml_compute_params* params, ggml_tensor* dst,
                                                int64_t expert, int64_t n, const int32_t* rows, char* scratch) {
    static const auto multiply = supported() ? nagi_ggml_compute_forward_mul_mat_id_tiled
                                              : __real_ggml_compute_forward_mul_mat_id_tiled;
    return multiply(params, dst, expert, n, rows, scratch);
}
#endif
}
