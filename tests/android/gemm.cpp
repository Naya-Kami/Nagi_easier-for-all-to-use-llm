#include "../../native/gles_product.h"
#include <chrono>
#include <cmath>
#include <cstring>
using namespace nagi_gl;
using Clock = std::chrono::steady_clock;
float val(int row, int col) { return float(((row * 7 + col * 5 + row * col * 3) % 23) - 11) / 32; }
bool check(Product &prod, int rows, int cols, int k, Type type) {
    std::vector<uint16_t> a(rows * k);
    std::vector<float> b(cols * k), result(rows * cols, -111);
    for (int i = 0; i < rows; i++)
        for (int j = 0; j < k; j++) {
            const float f = val(i, j);
            if (type == Type::Half) {
                const _Float16 half = f;
                memcpy(&a[i * k + j], &half, 2);
            } else {
                uint32_t bits;
                memcpy(&bits, &f, 4);
                a[i * k + j] = bits >> 16;
            }
        }
    for (int i = 0; i < cols; i++)
        for (int j = 0; j < k; j++)
            b[i * k + j] = val(i * 3, j);
    const auto t = Clock::now();
    if (!prod.multiply({a.data(), type, rows, k}, {b.data(), Type::Float, cols, k}, result.data())) {
        fprintf(stderr, "GL error 0x%x\n", glGetError());
        return false;
    }
    const auto dt = std::chrono::duration<double>(Clock::now() - t).count();
    float maxdiff = 0;
    for (int j = 0; j < cols; j += std::max(1, cols / 10))
        for (int i = 0; i < rows; i += std::max(1, rows / 12)) {
            float e = 0;
            for (int s = 0; s < k; ++s)
                e += val(i, s) * b[j * k + s];
            if (!std::isfinite(result[j * rows + i]))
                return false;
            maxdiff = std::max(maxdiff, std::abs(e - result[j * rows + i]));
        }
    printf("%dx%dx%d type=%d dt=%.4fs speed=%.3f GFLOPS maxdiff=%g\n", rows, cols, k, (int)type, dt,
           2. * rows * cols * k * 1.e-9 / dt, maxdiff);
    fflush(stdout);
    return maxdiff < .0001;
}
int main() {
    Product prod;
    if (!prod.start() || !prod.check()) {
        fprintf(stderr, "EGL unavailable\n");
        return 1;
    }
    for (auto t : {Type::Half, Type::BFloat}) {
        if (!check(prod, 16, 11, 64, t))
            return 2;
        if (!check(prod, 768, 77, 768, t))
            return 3;
        if (!check(prod, 320, 1024, 320, t))
            return 4;
        if (!check(prod, 16384, 8, 64, t))
            return 5;
        if (!check(prod, 77, 1024, 40, t) || !check(prod, 40, 1024, 77, t))
            return 6;
    }
}
