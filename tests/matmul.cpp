// Compare the same matrix graph as inference with individual ggml dot products.
// Uneven dimensions exercise the remainder kernels as well as the main tiles.
#include <ggml-cpu.h>
#include <cmath>
#include <cstdio>
#include <memory>
#include <vector>

static bool check(ggml_type type, bool experts = false) {
    // Split an uneven batch between two experts, large enough for both
    // to take the tiled path. Each output must use only its selected rows.
    const int n = experts ? 43 : 11, k = experts ? 512 : 256;
    const int matrices = experts ? 2 : 1;
    const int m = ggml_is_quantized(type) ? 21 : 24;
    std::unique_ptr<ggml_context, decltype(&ggml_free)> ctx(
        ggml_init({4 * 1024 * 1024, nullptr, false}), ggml_free);
    auto* a = ggml_new_tensor_3d(ctx.get(), type, k, m, matrices);
    auto* b = ggml_new_tensor_3d(ctx.get(), GGML_TYPE_F32, k, experts ? 1 : n, experts ? n : 1);
    auto* ids = ggml_new_tensor_2d(ctx.get(), GGML_TYPE_I32, 1, n);
    for (int j = 0; j < n; ++j) static_cast<int32_t*>(ids->data)[j] = j % matrices;
    auto* c = experts ? ggml_mul_mat_id(ctx.get(), a, b, ids) : ggml_mul_mat(ctx.get(), a, b);
    auto* graph = ggml_new_graph_custom(ctx.get(), 32, false);
    ggml_build_forward_expand(graph, c);
    auto* traits = ggml_get_type_traits_cpu(type);
    auto* left = static_cast<unsigned char*>(a->data);
    auto* right = static_cast<float*>(b->data);
    std::vector<float> row(k), weights(k, 1.f);
    for (int i = 0; i < m * matrices + n; ++i) {
        for (int j = 0; j < k; ++j) row[j] = ((i * 37 + j * 17) % 113 - 56) / 150.f;
        if (i < m * matrices)
            ggml_quantize_chunk(type, row.data(), left + i * a->nb[1], 0, 1, k, weights.data());
        else
            ggml_get_type_traits_cpu(GGML_TYPE_F32)->from_float(row.data(), right + (i - m * matrices) * k, k);
    }
    if (ggml_graph_compute_with_ctx(ctx.get(), graph, 2) != GGML_STATUS_SUCCESS) return false;
    std::vector<unsigned char> packed(ggml_row_size(traits->vec_dot_type, k));
    auto* out = static_cast<float*>(c->data);
    for (int j = 0; j < n; ++j) {
        ggml_get_type_traits_cpu(traits->vec_dot_type)->from_float(right + j * k, packed.data(), k);
        for (int i = 0; i < m; ++i) {
            float expected = NAN;
            const int index = (j % matrices) * m + i;
            traits->vec_dot(k, &expected, 0, left + index * a->nb[1], 0, packed.data(), 0, 1);
            if (!(std::abs(out[j * m + i] - expected) < 1e-4f)) return false;
        }
    }
    return true;
}

int main() {
    ggml_cpu_init();
    for (auto type : {GGML_TYPE_Q4_0, GGML_TYPE_Q8_0, GGML_TYPE_F16, GGML_TYPE_F32}) {
        if (!check(type)) {
            std::fprintf(stderr, "matrix product failed for %s\n", ggml_type_name(type));
            return 1;
        }
    }
    for (auto type : {GGML_TYPE_Q2_K, GGML_TYPE_Q3_K, GGML_TYPE_Q4_K, GGML_TYPE_Q5_K,
                      GGML_TYPE_Q6_K, GGML_TYPE_IQ4_XS, GGML_TYPE_IQ2_XXS, GGML_TYPE_IQ2_XS,
                      GGML_TYPE_IQ2_S, GGML_TYPE_IQ3_XXS, GGML_TYPE_IQ3_S,
                      GGML_TYPE_IQ1_S, GGML_TYPE_IQ1_M}) {
        if (!check(type) || !check(type, true)) {
            std::fprintf(stderr, "quantized matrix product failed for %s\n", ggml_type_name(type));
            return 1;
        }
    }
    ggml_quantize_free();
    std::puts("Float, quantized and expert matrix products OK");
}
