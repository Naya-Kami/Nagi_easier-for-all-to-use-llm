// Synthetic ggml graphs over an isolated loopback listener. Build wifi.cpp
// with NAGI_WIFI_TEST, which accepts loopback only and no LAN connections.
#include "wifi/control.h"
#include "wifi/dispatch.h"
#include "wifi/channel.h"
#include <ggml-cpu.h>
#include <cmath>
#include <cstdio>
#include <cstdlib>
#include <memory>
#include <iostream>
#include <sstream>
#include <vector>
#include <sys/mman.h>

static void check(bool ok, const char* message) {
    if (!ok) {
        fprintf(stderr, "%s\n", message);
        exit(1);
    }
}

static unsigned products(int expectedMiB = -1) {
    std::istringstream in(nagiWifiControl("status"));
    std::string code;
    unsigned limit, used, count;
    check(bool(in >> code >> limit >> used >> count) && used <= limit, "status");
    if (expectedMiB >= 0) check(used == unsigned(expectedMiB), "helper cache usage");
    return count;
}

static void product(ggml_type type, bool disconnect, bool large = false, bool backup = false) {
    const int k = large ? 32 : 1024, m = large ? 8192 : 1024, n = large ? 257 : 3;
    const auto bytes = ggml_row_size(type, k)*m;
    // POSIX shared anonymous pages retain contents across MADV_DONTNEED.
    auto* raw = mmap(nullptr, bytes, PROT_READ | PROT_WRITE, MAP_SHARED | MAP_ANONYMOUS, -1, 0);
    check(raw != MAP_FAILED, "map");
    std::unique_ptr<ggml_context, decltype(&ggml_free)> ctx(
        ggml_init({10*1024*1024, nullptr, false}), ggml_free);
    auto* a = ggml_new_tensor_2d(ctx.get(), type, k, m);
    auto* b = ggml_new_tensor_2d(ctx.get(), GGML_TYPE_F32, k, n);
    a->data = raw;
    auto* c = ggml_mul_mat(ctx.get(), a, b);
    auto* graph = ggml_new_graph_custom(ctx.get(), 32, false);
    ggml_build_forward_expand(graph, c);
    std::vector<float> row(k), weights(k, 1.f);
    auto* left = static_cast<unsigned char*>(a->data);
    auto* right = static_cast<float*>(b->data);
    for (int i = 0; i < m; ++i) {
        for (int j = 0; j < k; ++j) row[j] = ((i*37+j*17)%113-56)/150.f;
        ggml_quantize_chunk(type, row.data(), left+i*a->nb[1], 0, 1, k, weights.data());
    }
    check(!mprotect(raw, bytes, PROT_READ), "protect");
    unsigned before = products();
    nagi_wifi_map(a, raw, bytes);
    nagi_wifi_trim(a, raw, 4096); // partially unmapped tensors must stay local
    auto traits = ggml_get_type_traits_cpu(type);
    std::vector<unsigned char> packed(ggml_row_size(traits->vec_dot_type, k));
    for (int pass = 0; pass < 4; ++pass) {
        if (pass == 1) {
            nagi_wifi_unmap(a);
            nagi_wifi_map(a, raw, bytes);
        }
        if (pass == 3 && disconnect) check(nagiWifiControl("stop") == "off", "stop");
        for (int j = 0; j < n*k; ++j) right[j] = ((pass*31+j*13)%103-51)/100.f;
        check(ggml_graph_compute_with_ctx(ctx.get(), graph, 3) == GGML_STATUS_SUCCESS, "graph");
        if (pass != 3 || !disconnect) {
            const unsigned expected = before+pass*(large ? 2 : 1);
            const auto actual = products();
            if (actual != expected)
                fprintf(stderr, "%s %dx%dx%d pass %d: expected %u, got %u, assigned %d MiB\n",
                        ggml_type_name(type), k, m, n, pass, expected, actual, nagi_wifi_mib());
            check(actual == expected, "dispatch count");
            check(nagi_wifi_mib() == (pass ? int((bytes+1048575)/1048576) : 0), "resident size");
        } else if (backup) {
            check(nagi_wifi_mib() == int((bytes+1048575)/1048576), "reassigned to second helper");
        } else check(!nagi_wifi_mib(), "lost peer capacity");
        auto out = static_cast<float*>(c->data);
        for (int j = 0; j < n; ++j) {
            ggml_get_type_traits_cpu(traits->vec_dot_type)->from_float(right+j*k, packed.data(), k);
            for (int i = 0; i < m; ++i) {
                float expected = NAN;
                traits->vec_dot(k, &expected, 0, left+i*a->nb[1], 0, packed.data(), 0, 1);
                check(std::abs(expected-out[j*m+i]) < 1e-3f, "matrix result");
            }
        }
    }
    nagi_wifi_unmap(a);
    check(!nagi_wifi_mib(), "unload releases the cache");
    munmap(raw, bytes);
}

static void capacity(const std::string& code) {
    auto peer = wifi::connectPeer(code);
    // A valid 68 MiB weight exceeds this helper's 64 MiB budget.
    std::array<uint32_t, 6> request{0, GGML_TYPE_F32, 1024, 17408, 1, 1};
    uint8_t status = 0xff;
    peer->write(request.data(), sizeof(request));
    peer->read(&status, 1);
    check(status == 0, "oversized weight should stay local");
    request = {0, GGML_TYPE_F32, 32, 1, 1, 1};
    peer->write(request.data(), sizeof(request));
    peer->read(&status, 1);
    check(status == 1, "capacity rejection should keep the connection usable");
    float row[32], result = 0;
    std::fill_n(row, 32, 1.f);
    peer->write(row, sizeof(row));
    peer->write(row, sizeof(row));
    peer->read(&result, sizeof(result));
    check(result == 32, "smaller weight after rejection");
}

static void mappingLifecycle() {
    constexpr size_t k = 1024, m = 256, bytes = k*m*sizeof(float);
    auto* raw = static_cast<float*>(mmap(nullptr, 3*bytes, PROT_READ | PROT_WRITE,
                                        MAP_SHARED | MAP_ANONYMOUS, -1, 0));
    check(raw != MAP_FAILED, "fragment map");
    for (int i = 0; i < 3; ++i) std::fill_n(raw+i*k*m, k*m, float(i+1));
    check(!mprotect(raw, 3*bytes, PROT_READ), "fragment protect");
    std::unique_ptr<ggml_context, decltype(&ggml_free)> ctx(
        ggml_init({3*bytes, nullptr, false}), ggml_free);
    auto* a = ggml_new_tensor_2d(ctx.get(), GGML_TYPE_F32, k, m);
    auto* b = ggml_new_tensor_2d(ctx.get(), GGML_TYPE_F32, k, 1);
    std::fill_n(static_cast<float*>(b->data), k, 1.f);
    auto* c = ggml_mul_mat(ctx.get(), a, b);
    auto* graph = ggml_new_graph_custom(ctx.get(), 32, false);
    ggml_build_forward_expand(graph, c);
    unsigned count = products();
    auto run = [&](int index, int used, bool remote) {
        a->data = raw+index*k*m;
        check(ggml_graph_compute_with_ctx(ctx.get(), graph, 2) == GGML_STATUS_SUCCESS, "fragment graph");
        check(*static_cast<float*>(c->data) == (index+1)*k, "fragment result");
        if (remote) ++count;
        check(nagi_wifi_mib() == used && products(used) == count, "fragment dispatch");
    };
    nagi_wifi_map(a, raw, 3*bytes);
    nagi_wifi_trim(a, raw+k*m, bytes);
    run(0, 1, true);
    run(1, 1, false);
    run(2, 2, true);
    nagi_wifi_map(b, raw+k*m, bytes);
    run(1, 3, true);
    nagi_wifi_unmap(a);
    run(1, 1, true);
    nagi_wifi_map(a, raw, bytes);
    run(0, 2, true);
    nagi_wifi_unmap(b);
    run(0, 1, true);
    nagi_wifi_unmap(a);
    check(!nagi_wifi_mib(), "fragment cache teardown");
    munmap(raw, 3*bytes);
}

int main(int argc, char** argv) {
    if (argc == 2 && std::string(argv[1]) == "--helper") {
        std::string line;
        while (std::getline(std::cin, line)) std::cout << nagiWifiControl(line) << std::endl;
        return 0;
    }
    ggml_cpu_init();
    check(nagiWifiControl("start 127.0.0.1 0") == "error", "invalid budget");
    auto status = nagiWifiControl("start 127.0.0.1 64");
    auto code = status.substr(0, status.find(' '));
    check(code.size() == 42, "start");
    auto bad = code;
    bad.back() = bad.back() == '0' ? '1' : '0';
    check(nagiWifiControl("add "+bad) == "error", "bad key");
    check(nagiWifiControl("config").empty(), "invalid peer persisted");
    check(nagiWifiControl("add "+code) == "127.0.0.1", "valid key");
    check(nagiWifiControl("clear extra") == "error", "reject trailing arguments");
    capacity(code);
    setenv("NAGI_WIFI", nagiWifiControl("config").c_str(), 1);
    check(nagiWifiControl("clear").empty(), "clear");
    mappingLifecycle();
    for (auto t : {GGML_TYPE_F32, GGML_TYPE_F16, GGML_TYPE_BF16, GGML_TYPE_Q4_0, GGML_TYPE_Q4_1,
                   GGML_TYPE_Q5_0, GGML_TYPE_Q5_1, GGML_TYPE_Q2_K, GGML_TYPE_Q3_K, GGML_TYPE_Q4_K,
                   GGML_TYPE_Q5_K, GGML_TYPE_Q6_K})
        product(t, false);
    product(GGML_TYPE_F32, false, true);
    product(GGML_TYPE_Q8_0, true);
    if (const char* second = getenv("NAGI_TEST_SECOND")) {
        status = nagiWifiControl("start 127.0.0.1 64");
        code = status.substr(0, status.find(' '));
        check(nagiWifiControl("add "+code) == "127.0.0.1", "first helper");
        check(nagiWifiControl(std::string("add ")+second) == "127.0.0.1 127.0.0.2", "second helper");
        setenv("NAGI_WIFI", nagiWifiControl("config").c_str(), 1);
        product(GGML_TYPE_Q4_K, true, false, true);
    }
    puts("Wi-Fi authentication, capacity, dispatch, cache and failover OK");
}
