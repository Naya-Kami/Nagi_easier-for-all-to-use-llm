// Synthetic ggml graphs over an isolated loopback listener. Build wifi.cpp
// with NAGI_WIFI_TEST, which accepts loopback only and no LAN connections.
#include "wifi/control.h"
#include "wifi/dispatch.h"
#include "wifi/channel.h"
#include "wifi/info.h"
#include "wifi/protocol.h"
#include <ggml-cpu.h>
#include <chrono>
#include <cmath>
#include <cstdio>
#include <cstdlib>
#include <iostream>
#include <memory>
#include <numeric>
#include <sstream>
#include <thread>
#include <vector>
#include <sys/mman.h>

static void check(bool ok, const char* message) {
    if (!ok) {
        fprintf(stderr, "FAIL: %s\n", message);
        exit(1);
    }
}

static bool isPureAscii(const std::string& s) {
    for (unsigned char c : s) if (c >= 0x80) return false;
    return true;
}

static bool isSixDigitCode(const std::string& code, const std::string& host) {
    if (code.size() != host.size() + 7) return false;
    if (code.compare(0, host.size(), host) != 0 || code[host.size()] != '/') return false;
    for (size_t i = host.size() + 1; i < code.size(); ++i)
        if (code[i] < '0' || code[i] > '9') return false;
    return true;
}

static unsigned products(int expectedMiB = -1) {
    const std::string st = nagiWifiControl("status");
    check(isPureAscii(st), "status must be pure ASCII");
    if (st == "off") return 0;
    check(wifi::jsonU32(st, "active") == 0 ? st.find("\"active\":true") != std::string::npos : true, "active status");
    const unsigned limit = wifi::jsonU32(st, "limit");
    const unsigned used = wifi::jsonU32(st, "used");
    const unsigned count = wifi::jsonU32(st, "products");
    check(limit >= 32 && used <= limit && st.find('/') == std::string::npos, "public status");
    if (expectedMiB >= 0) check(used == unsigned(expectedMiB), "helper cache usage");
    return count;
}

static void planning() {
    using namespace wifi;
    check(batchValues(0) >= 262144 && batchValues(0) < batchValues(64ull << 20) &&
          batchValues(64ull << 20) < batchValues(512ull << 20), "temporary memory pressure");
    constexpr size_t stride = 4096;
    constexpr uint32_t m = 4099;
    std::array<Candidate, maxPeers+1> nodes{};
    nodes[0].capacity = {maxWeight, 0, maxWeight, 1000, 0};
    auto plan = [&] {
        auto rows = divide(1024, m, 32, stride, nodes);
        check(rows[0] >= 16 && std::accumulate(rows.begin(), rows.end(), 0u) == m, "complete split");
        for (unsigned i = 1; i <= maxPeers; ++i)
            check(rows[i]%16 == 0 && rows[i]*stride <= nodes[i].capacity.bytes(), "peer bound");
        return rows;
    };
    check(plan()[0] == m, "no capacity stays local");
    nodes[1] = nodes[2] = {nodes[0].capacity, {100, 10}};
    nodes[1].capacity.cpu *= 4;
    auto rows = plan();
    check(rows[1] > rows[2] && rows[2], "faster CPU receives more work");
    const auto fast = rows;
    nodes[1] = nodes[2];
    nodes[1].link = {0.2, 5000};
    rows = plan();
    check(rows[1] < rows[2] && rows[1], "slow link reduces share");
    check(rows[1]*stride <= 400000 && nodes[1].link.columns(1024, 1024) < nodes[2].link.columns(1024, 1024),
          "bounded upload and smaller transfers on slow links");
    check(changes(fast, rows, m) && !(changes(fast, rows, m) & changes(rows, fast, m)),
          "opposite movements do not confirm each other");
    auto noise = rows;
    noise[0] -= 16;
    noise[1] += 16;
    check(!changes(rows, noise, m), "minor variations retain weights");
    nodes[1] = nodes[2];
    nodes[1].capacity.ram = 32*stride;
    nodes[2].capacity.budget = 15*stride;
    rows = plan();
    check(rows[1] <= 32 && rows[1] && !rows[2], "live RAM and sharing limit");
    nodes[1] = nodes[2] = {nodes[0].capacity, {100, 10}};
    nodes[1].capacity.gpu = 3000;
    nodes[1].capacity.vram = maxWeight;
    rows = plan();
    check(rows[1] > rows[2], "GPU increases capacity");
    auto& c = nodes[1].capacity;
    check(gpuRows(c, 1024, stride) == 768, "CPU and GPU overlap");
    const auto unconstrained = effectiveRate(c, 1024, stride);
    c.vram = stride*64;
    check(gpuRows(c, 1024, stride) == 64, "VRAM cap");
    check(effectiveRate(c, 1024, stride) < unconstrained, "GPU rate reflects usable VRAM");
    c.ram = 0;
    check(gpuRows(c, 64, stride) == 64, "dedicated GPU without CPU weight storage");
    c.vram = 0;
    check(!gpuRows(c, 1024, stride), "CPU only");

    Capacity fastHost{maxWeight, 0, maxWeight, 50000, 0};
    check(fasterLocalOnly(2560, 2560, 1, stride, fastHost, 3500.), "tiny n=1 matrix avoids high Wi-Fi RTT");
    check(!fasterLocalOnly(2560, 2560, 1, stride, fastHost, 180.), "low-latency loopback still dispatches");
    check(!fasterLocalOnly(2560, 151936, 1, stride, {maxWeight, 0, maxWeight, 8000, 0}, 9000.),
          "large n=1 vocabulary head still dispatches to faster helper");
    check(!fasterLocalOnly(2560, 2560, 64, stride, fastHost, 3500.), "prefill and diffusion batches dispatch");
    // Cached remote GPU slice must keep its GPU throughput even after remaining free VRAM hits zero.
    const double remoteGpuUs = 200. + splitComputeUs(2560, 256, 3840, 1, 2000., 200000.);
    const double localCpuUs = splitComputeUs(2560, 4096, 0, 1, 8000., 0.);
    check(!fasterLocalOnlyTime(1, localCpuUs, remoteGpuUs), "cached remote GPU slice beats slower local CPU");
    // Local suffix-only GPU must not assume remote rows run on the local GPU.
    const double localPartialUs = splitComputeUs(2560, 3072, 1024, 1, 4000., 200000.);
    check(!fasterLocalOnlyTime(1, localPartialUs, 1500.), "partial local GPU suffix still dispatches when CPU prefix dominates");
}

static void batched3dProduct() {
    constexpr int k = 1024, m = 512, seq = 12, batch = 2;
    const auto type = GGML_TYPE_Q4_K;
    const auto bytes = ggml_row_size(type, k) * m;
    auto* raw = mmap(nullptr, bytes, PROT_READ | PROT_WRITE, MAP_SHARED | MAP_ANONYMOUS, -1, 0);
    check(raw != MAP_FAILED, "3d map");
    std::unique_ptr<ggml_context, decltype(&ggml_free)> ctx(
        ggml_init({8 * 1024 * 1024, nullptr, false}), ggml_free);
    auto* a = ggml_new_tensor_2d(ctx.get(), type, k, m);
    auto* b = ggml_new_tensor_3d(ctx.get(), GGML_TYPE_F32, k, seq, batch);
    a->data = raw;
    auto* c = ggml_mul_mat(ctx.get(), a, b);
    auto* graph = ggml_new_graph_custom(ctx.get(), 32, false);
    ggml_build_forward_expand(graph, c);
    std::vector<float> row(k), weights(k, 1.f);
    auto* left = static_cast<unsigned char*>(a->data);
    auto* right = static_cast<float*>(b->data);
    for (int i = 0; i < m; ++i) {
        for (int j = 0; j < k; ++j) row[j] = ((i * 29 + j * 19) % 97 - 48) / 140.f;
        ggml_quantize_chunk(type, row.data(), left + i * a->nb[1], 0, 1, k, weights.data());
    }
    for (int j = 0; j < k * seq * batch; ++j) right[j] = ((j * 11) % 89 - 44) / 100.f;
    check(!mprotect(raw, bytes, PROT_READ), "3d protect");
    const unsigned before = products();
    nagi_wifi_map(a, raw, bytes);
    check(ggml_graph_compute_with_ctx(ctx.get(), graph, 2) == GGML_STATUS_SUCCESS, "3d graph");
    check(products() == before + 1 && nagi_wifi_stats().remote_mib > 0, "3d CFG batched linear dispatched");
    auto traits = ggml_get_type_traits_cpu(type);
    std::vector<unsigned char> packed(ggml_row_size(traits->vec_dot_type, k));
    auto* out = static_cast<float*>(c->data);
    for (int col = 0; col < seq * batch; ++col) {
        ggml_get_type_traits_cpu(traits->vec_dot_type)->from_float(right + col * k, packed.data(), k);
        for (int i = 0; i < m; ++i) {
            float expected = NAN;
            traits->vec_dot(k, &expected, 0, left + i * a->nb[1], 0, packed.data(), 0, 1);
            check(std::abs(expected - out[col * m + i]) < 1e-3f, "3d matrix result");
        }
    }
    nagi_wifi_unmap(a);
    check(!nagi_wifi_stats().remote_mib, "3d unload releases cache");
    munmap(raw, bytes);
}

static void product(ggml_type type, bool disconnect, bool large = false, bool backup = false, bool tiny = false) {
    // Cached products with <= 8 columns may bypass a slow link. Keep the
    // dispatch/failover assertions independent of scheduling and measured RTT.
    const int k = large ? 32 : 1024, m = large ? 8192 : 1024, n = large ? 257 : tiny ? 3 : 9;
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
    unsigned before = products(), previous = before;
    nagi_wifi_map(a, raw, bytes);
    nagi_wifi_trim(a, raw, 4096); // partially unmapped tensors must stay local
    auto traits = ggml_get_type_traits_cpu(type);
    std::vector<unsigned char> packed(ggml_row_size(traits->vec_dot_type, k));
    for (int pass = 0; pass < 4; ++pass) {
        if (pass == 1) {
            nagi_wifi_unmap(a);
            nagi_wifi_map(a, raw, bytes);
            ggml_prec_set_acc(c, GGML_PREC_F32);
            check(!nagi_wifi_compute(c, 3), "explicit precision stays with the engine");
            ggml_prec_set_acc(c, GGML_PREC_UNDEFINED);
        }
        if (pass == 3 && disconnect) check(nagiWifiControl("stop") == "off", "stop");
        for (int j = 0; j < n*k; ++j) right[j] = ((pass*31+j*13)%103-51)/100.f;
        check(ggml_graph_compute_with_ctx(ctx.get(), graph, 3) == GGML_STATUS_SUCCESS, "graph");
        const auto stats = nagi_wifi_stats();
        const auto maxMiB = int((bytes+1048575)/1048576);
        check(!stats.gpu_mib && stats.remote_mib <= maxMiB, "distributed weight size");
        if (pass != 3 || !disconnect) {
            const unsigned expected = before+pass*(large ? 2 : 1);
            const auto actual = products();
            const bool valid = large ? actual >= expected && actual <= before+pass*n :
                               tiny && pass > 1 ? actual == previous || actual == previous+1 :
                               actual == expected;
            previous = actual;
            if (!valid)
                fprintf(stderr, "%s %dx%dx%d pass %d: expected %u, got %u, assigned %d MiB\n",
                        ggml_type_name(type), k, m, n, pass, expected, actual, stats.remote_mib);
            check(valid, "dispatch count");
            check(stats.peers == (pass ? (backup ? 2 : 1) : 0), "parallel participants");
            check((stats.remote_mib > 0) == (pass != 0), "resident size");
        } else if (backup) {
            check(stats.peers == 1 && stats.remote_mib > 0, "reassigned to second helper");
        } else check(!stats.peers && !stats.remote_mib, "lost peer capacity");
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
    check(!nagi_wifi_stats().remote_mib, "unload releases the cache");
    munmap(raw, bytes);
}

static void capacity(const std::string& sessionConfig) {
    auto peer = wifi::connectSession(sessionConfig, wifi::modeCompute);
    // A valid 68 MiB weight exceeds this helper's 64 MiB budget.
    wifi::Request request{0, GGML_TYPE_F32, 1024, 17408, 1, 1};
    wifi::Offer offer;
    peer->write(request.data(), sizeof(request));
    peer->read(offer.data(), sizeof(offer));
    check(offer[0] == 0, "oversized weight should stay local");
    request = {0, GGML_TYPE_F32, 32, 1, 1, 1};
    peer->write(request.data(), sizeof(request));
    peer->read(offer.data(), sizeof(offer));
    check(offer[0] == 1 && offer[1] == 1, "capacity rejection should keep the connection usable");
    float row[32];
    std::array<float, wifi::headerFloats+1> result;
    std::fill_n(row, 32, 1.f);
    peer->write(row, sizeof(row));
    peer->write(row, sizeof(row));
    peer->read(result.data(), sizeof(result));
    check(result.back() == 32, "smaller weight after rejection");
    // Retire only this assignment and reuse its slot for different weights.
    const auto release = wifi::releaseSlot(0, 1);
    peer->write(release.data(), sizeof(release));
    peer->write(request.data(), sizeof(request));
    peer->read(offer.data(), sizeof(offer));
    check(offer[0] == 1 && offer[1] == 1, "retired slot accepts fresh weights");
    std::fill_n(row, 32, 2.f);
    peer->write(row, sizeof(row));
    peer->write(row, sizeof(row));
    peer->read(result.data(), sizeof(result));
    check(result.back() == 128, "new result after reassignment");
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
    constexpr int columns = 9; // require dispatch even for cached fragments
    auto* b = ggml_new_tensor_2d(ctx.get(), GGML_TYPE_F32, k, columns);
    std::fill_n(static_cast<float*>(b->data), k*columns, 1.f);
    auto* c = ggml_mul_mat(ctx.get(), a, b);
    auto* graph = ggml_new_graph_custom(ctx.get(), 32, false);
    ggml_build_forward_expand(graph, c);
    unsigned count = products();
    auto run = [&](int index, int maxMiB, bool remote) {
        a->data = raw+index*k*m;
        check(ggml_graph_compute_with_ctx(ctx.get(), graph, 2) == GGML_STATUS_SUCCESS, "fragment graph");
        check(*static_cast<float*>(c->data) == (index+1)*k, "fragment result");
        if (remote) ++count;
        const auto stats = nagi_wifi_stats();
        check(stats.peers == 1 && stats.remote_mib > 0 && stats.remote_mib <= maxMiB &&
              products(stats.remote_mib) == count, "fragment dispatch");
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
    check(!nagi_wifi_stats().remote_mib, "fragment cache teardown");
    munmap(raw, 3*bytes);
}

static void castMappedProduct() {
    // Exercise the stable-diffusion.cpp FP8 path: immutable mmap weight cast
    // via ggml_cast(..., GGML_TYPE_BF16) before ggml_mul_mat.
    constexpr int k = 1024, m = 256, n = 9;
    const ggml_type srcType = ggml_get_type_traits(GGML_TYPE_F8_E4M3)->to_float
        ? GGML_TYPE_F8_E4M3 : GGML_TYPE_F16;
    const size_t srcBytes = size_t(m) * ggml_row_size(srcType, k);
    auto* raw = static_cast<uint8_t*>(mmap(nullptr, srcBytes, PROT_READ | PROT_WRITE,
                                           MAP_SHARED | MAP_ANONYMOUS, -1, 0));
    check(raw != MAP_FAILED, "cast map");
    std::vector<float> srcF32(size_t(k) * m);
    for (size_t i = 0; i < srcF32.size(); ++i) srcF32[i] = float((int(i % 7) - 3)) * 0.25f;
    ggml_get_type_traits_cpu(srcType)->from_float(srcF32.data(), raw, int(srcF32.size()));
    check(!mprotect(raw, srcBytes, PROT_READ), "cast protect");

    std::unique_ptr<ggml_context, decltype(&ggml_free)> weightCtx(
        ggml_init({ggml_tensor_overhead() * 4, nullptr, true}), ggml_free);
    std::unique_ptr<ggml_context, decltype(&ggml_free)> ctx(
        ggml_init({8 * 1024 * 1024, nullptr, false}), ggml_free);
    auto* orig = ggml_new_tensor_2d(weightCtx.get(), srcType, k, m);
    orig->data = raw;
    auto* b = ggml_new_tensor_2d(ctx.get(), GGML_TYPE_F32, k, n);
    auto* right = static_cast<float*>(b->data);
    for (int i = 0; i < k * n; ++i) right[i] = float((i % 5) - 2) * 0.5f;
    auto* castW = ggml_cast(ctx.get(), orig, GGML_TYPE_BF16);
    auto* c = ggml_mul_mat(ctx.get(), castW, b);
    auto* graph = ggml_new_graph_custom(ctx.get(), 32, false);
    ggml_build_forward_expand(graph, c);

    // Reference result computed from the exact cast BF16 values.
    std::vector<float> deq(size_t(k) * m);
    ggml_get_type_traits(srcType)->to_float(raw, deq.data(), int(deq.size()));

    nagi_wifi_map(orig, raw, srcBytes);
    const unsigned before = products();
    for (int pass = 1; pass <= 2; ++pass) {
        check(ggml_graph_compute_with_ctx(ctx.get(), graph, 2) == GGML_STATUS_SUCCESS, "cast graph");
        const auto stats = nagi_wifi_stats();
        check(stats.peers == 1 && stats.remote_mib > 0, "cast weight distributed");
        check(products(stats.remote_mib) == before + unsigned(pass), "cast dispatch count");
        auto* out = static_cast<float*>(c->data);
        for (int j = 0; j < n; ++j) {
            for (int i = 0; i < m; ++i) {
                float expected = 0.f;
                for (int t = 0; t < k; ++t) expected += deq[size_t(i) * k + t] * right[size_t(j) * k + t];
                check(std::abs(expected - out[j * m + i]) < 2e-1f, "cast matrix result");
            }
        }
        // Cast weights live in an anonymous compute buffer; discard() must never zero them.
        std::vector<float> castCheck(size_t(k) * m);
        ggml_get_type_traits(GGML_TYPE_BF16)->to_float(castW->data, castCheck.data(), int(castCheck.size()));
        for (size_t idx : {size_t(0), size_t(k) * (m / 2) + 1, size_t(k) * m - 1}) {
            check(std::abs(castCheck[idx] - deq[idx]) < 5e-2f, "cast buffer preserved after dispatch");
        }
    }
    nagi_wifi_unmap(orig);
    check(!nagi_wifi_stats().remote_mib, "cast cache teardown");
    munmap(raw, srcBytes);
}

static bool waitConnected(bool wantConnected) {
    const std::string needle = wantConnected ? "\"connected\":true" : "\"connected\":false";
    for (int i = 0; i < 30; ++i) {
        if (nagiWifiControl("status").find(needle) != std::string::npos) return true;
        std::this_thread::sleep_for(std::chrono::milliseconds(50));
    }
    return false;
}

static void reconnectUnderLoad(const char* secondCode) {
    auto status = nagiWifiControl("start 127.0.0.1 64 cpu");
    check(status.find("\"active\":true") != std::string::npos, "reconnect start first helper");
    const auto firstCode = nagiWifiControl("code");
    check(nagiWifiControl("add " + firstCode).find("\"127.0.0.1\"") != std::string::npos, "reconnect pair first");
    const auto both = nagiWifiControl(std::string("add ") + secondCode);
    check(both.find("\"127.0.0.1\"") != std::string::npos &&
          both.find("\"127.0.0.2\"") != std::string::npos, "reconnect pair second");
    const auto fullConfig = nagiWifiControl("config");
    const auto sep = fullConfig.find(' ');
    check(sep != std::string::npos, "reconnect two configs");
    const std::string firstConfig = fullConfig.substr(0, sep);
    check(firstConfig.rfind("127.0.0.1/", 0) == 0, "reconnect first session config");
    nagiWifiPeers() = fullConfig;

    // 224 MiB weight matrix with n=32: compute dominates loopback transfer so both
    // 64 MiB helpers receive >45 MiB each, making takeover by one helper impossible.
    constexpr int k = 1024, m = 57344, n = 32;
    const size_t bytes = size_t(k) * m * sizeof(float);
    auto* raw = static_cast<float*>(mmap(nullptr, bytes, PROT_READ | PROT_WRITE,
                                         MAP_SHARED | MAP_ANONYMOUS, -1, 0));
    check(raw != MAP_FAILED, "reconnect map");
    for (int i = 0; i < m; ++i) std::fill_n(raw + size_t(i) * k, k, float((i % 7) - 3) * 0.25f);
    check(!mprotect(raw, bytes, PROT_READ), "reconnect protect");

    std::unique_ptr<ggml_context, decltype(&ggml_free)> weightCtx(
        ggml_init({ggml_tensor_overhead() * 4, nullptr, true}), ggml_free);
    std::unique_ptr<ggml_context, decltype(&ggml_free)> ctx(
        ggml_init({16 * 1024 * 1024, nullptr, false}), ggml_free);
    auto* a = ggml_new_tensor_2d(weightCtx.get(), GGML_TYPE_F32, k, m);
    auto* b = ggml_new_tensor_2d(ctx.get(), GGML_TYPE_F32, k, n);
    a->data = raw;
    auto* c = ggml_mul_mat(ctx.get(), a, b);
    auto* graph = ggml_new_graph_custom(ctx.get(), 32, false);
    ggml_build_forward_expand(graph, c);
    auto* right = static_cast<float*>(b->data);
    std::fill_n(right, size_t(k) * n, 0.5f);

    nagi_wifi_map(a, raw, bytes);
    check(ggml_graph_compute_with_ctx(ctx.get(), graph, 2) == GGML_STATUS_SUCCESS, "reconnect initial graph");
    const auto initialStats = nagi_wifi_stats();
    check(initialStats.peers == 2 && initialStats.remote_mib > 64, "reconnect initial two peers >64 MiB");
    const unsigned beforeDrop = products();
    check(beforeDrop >= 1, "reconnect first helper computed");

    // Preempt the compute connection on 127.0.0.1 while keeping its session key
    // valid, simulating a transient network drop of the first helper.
    {
        auto disrupt = wifi::connectSession(firstConfig, wifi::modeCompute);
    }
    std::this_thread::sleep_for(std::chrono::milliseconds(100));

    // Trigger failover while 127.0.0.2 stays active and cannot take over the slice.
    check(ggml_graph_compute_with_ctx(ctx.get(), graph, 2) == GGML_STATUS_SUCCESS, "reconnect failover graph");
    const auto dropStats = nagi_wifi_stats();
    check(dropStats.peers == 1 && dropStats.remote_mib < initialStats.remote_mib,
          "reconnect dropped to one active peer with unabsorbed slice");
    const unsigned afterDrop = products();

    // Keep issuing matrix products much faster than the 3s cooldown.
    // Reconnection must still fire after 3s instead of being postponed forever.
    bool recovered = false;
    const auto deadline = std::chrono::steady_clock::now() + std::chrono::milliseconds(5500);
    while (std::chrono::steady_clock::now() < deadline) {
        std::this_thread::sleep_for(std::chrono::milliseconds(150));
        check(ggml_graph_compute_with_ctx(ctx.get(), graph, 2) == GGML_STATUS_SUCCESS, "reconnect loop graph");
        const auto* out = static_cast<const float*>(c->data);
        for (int row : {0, m / 2, m - 1}) {
            const float expected = float((row % 7) - 3) * 0.25f * 0.5f * k;
            check(std::abs(out[row] - expected) < 1e-2f, "reconnect result accuracy");
        }
        if (nagi_wifi_stats().peers == 2 && products() > afterDrop) {
            recovered = true;
            break;
        }
    }
    check(recovered, "dropped peer must reconnect under continuous load");
    nagi_wifi_unmap(a);
    munmap(raw, bytes);
    check(nagiWifiControl("clear") == "[]", "reconnect clear");
    check(nagiWifiControl("stop") == "off", "reconnect stop");
}

int main(int argc, char** argv) {
    if (argc == 2 && std::string(argv[1]) == "--helper") {
        std::string line;
        while (std::getline(std::cin, line)) std::cout << nagiWifiControl(line) << std::endl;
        nagiWifiControl("stop");
        nagiWifiControl("clear");
        return 0;
    }
    ggml_cpu_init();
    if (const char* second = getenv("NAGI_TEST_RECONNECT")) {
        reconnectUnderLoad(second);
        puts("Wi-Fi continuous-load reconnect OK");
        return 0;
    }
    check(!nagi_wifi_enabled(), "disabled before peers configured");
    planning();

    check(nagiWifiControl("code") == "error", "no code when stopped");
    check(nagiWifiControl("regen") == "error", "no regen when stopped");
    check(nagiWifiControl("kick") == "error", "no kick when stopped");
    check(nagiWifiControl("start 127.0.0.1 0") == "error", "invalid budget");
    check(nagiWifiControl("start 127.0.0.1 16385") == "error", "budget above 16 GiB rejected");
    check(nagiWifiControl("start 127.0.0.1 16384").find("\"limit\":16384") != std::string::npos, "16 GiB budget accepted");
    check(nagiWifiControl("stop") == "off", "stop 16 GiB helper");
    check(nagiWifiControl("start 127.0.0.1 64cpu") == "error", "malformed budget");
    check(nagiWifiControl("start 127.0.0.1 64 invalid") == "error", "invalid compute choice");
    check(nagiWifiControl("start ts:100.64.0.1 64 cpu") == "error", "loopback test isolation");
    check(nagiWifiControl("start 127.0.0.1 64 cpu 0.0.0.0") == "error", "wildcard source");
    check(nagiWifiControl("start 127.0.0.1 64 cpu 127.0.0.1 extra") == "error", "extra source");
    check(nagiWifiControl("clear extra") == "error", "reject trailing arguments");
    check(nagiWifiControl("code extra") == "error", "reject trailing code argument");

    check(nagiWifiControl("profile {\"name\":\"Test \\u7aef\\u672b\",\"os\":\"Linux\",\"cpu\":\"Test CPU\",\"gpu\":\"Test GPU\",\"ramTotal\":8192,\"threads\":8}") == "ok", "set profile");

    check(nagiWifiControl("start 127.0.0.1 64 cpu 127.0.0.2") != "error", "restricted helper");
    auto restrictedCode = nagiWifiControl("code");
    check(isSixDigitCode(restrictedCode, "127.0.0.1"), "restricted 6-digit PIN format");
    check(nagiWifiControl("add "+restrictedCode).rfind("error", 0) == 0, "wrong source with valid PIN");
    check(nagiWifiControl("stop") == "off" && nagiWifiControl("code") == "error", "stop revokes PIN");

    auto status = nagiWifiControl("start 127.0.0.1 64 cpu 127.0.0.1");
    check(isPureAscii(status), "status pure ASCII");
    check(status.find("\"active\":true") != std::string::npos &&
          status.find("\"compute\":\"cpu\"") != std::string::npos &&
          status.find("\"allowed\":\"127.0.0.1\"") != std::string::npos &&
          status.find("\"connected\":false") != std::string::npos &&
          status.find("\"pinRotated\":false") != std::string::npos,
          "initial JSON status");

    auto initialCode = nagiWifiControl("code");
    check(isSixDigitCode(initialCode, "127.0.0.1"), "6-digit PIN format");
    auto code = nagiWifiControl("regen");
    check(isSixDigitCode(code, "127.0.0.1"), "regen 6-digit PIN format");
    if (code == initialCode) code = nagiWifiControl("regen");
    check(code != initialCode, "regen changes PIN");

    check(nagiWifiControl("add 127.0.0.1/abc") == "error:pin", "malformed PIN");

    // 5 wrong PIN attempts trigger automatic PIN rotation with progressive cooldown.
    auto wrong = code;
    wrong.back() = wrong.back() == '0' ? '1' : '0';
    for (int attempt = 1; attempt <= 5; ++attempt) {
        const std::string res = nagiWifiControl("add " + wrong);
        check(res.rfind("error", 0) == 0, "wrong PIN rejected");
        if (attempt < 5) {
            std::this_thread::sleep_for(std::chrono::milliseconds(500 * attempt + 100));
        }
    }
    bool rotated = false;
    for (int i = 0; i < 20; ++i) {
        status = nagiWifiControl("status");
        if (status.find("\"pinRotated\":true") != std::string::npos) {
            rotated = true;
            break;
        }
        std::this_thread::sleep_for(std::chrono::milliseconds(50));
    }
    if (!rotated) fprintf(stderr, "status after 5 failures: %s\n", status.c_str());
    check(rotated, "5 failed attempts rotate PIN");
    auto rotatedCode = nagiWifiControl("code");
    check(isSixDigitCode(rotatedCode, "127.0.0.1") && rotatedCode != code, "rotated PIN differs");
    code = rotatedCode;
    check(nagiWifiControl("config").empty(), "invalid peer persisted");

    // LAN auto-discovery finds the loopback provider.
    auto found = nagiWifiControl("discover");
    check(isPureAscii(found), "discover pure ASCII");
    check(found.find("\"127.0.0.1\"") != std::string::npos &&
          found.find("Test \\u7aef\\u672b") != std::string::npos, "discover finds provider");

    // Verify the 2.5s cooldown after the 5th failure blocks immediate pairing,
    // then wait past cooldown expiry before pairing with the rotated PIN.
    check(nagiWifiControl("add " + code).rfind("error", 0) == 0, "cooldown rejects immediate retry");
    std::this_thread::sleep_for(std::chrono::milliseconds(2600));

    // Pairing establishes a persistent control channel and exchanges DeviceProfile both ways.
    auto peersJson = nagiWifiControl("add " + code);
    check(isPureAscii(peersJson), "peers JSON pure ASCII");
    const bool hostOk = peersJson.find("\"host\":\"127.0.0.1\"") != std::string::npos &&
                        peersJson.find("\"state\":\"connected\"") != std::string::npos &&
                        peersJson.find("\"cpu\":\"Test CPU\"") != std::string::npos &&
                        peersJson.find("\"gpu\":\"Test GPU\"") != std::string::npos &&
                        peersJson.find("\"ramTotal\":8192") != std::string::npos;
    if (!hostOk) fprintf(stderr, "peersJson: %s\n", peersJson.c_str());
    check(hostOk, "host sees provider profile and live connected state");

    status = nagiWifiControl("status");
    check(status.find("\"connected\":true") != std::string::npos &&
          status.find("\"peerIp\":\"127.0.0.1\"") != std::string::npos &&
          status.find("\"cpu\":\"Test CPU\"") != std::string::npos &&
          status.find("\"gpu\":\"Test GPU\"") != std::string::npos &&
          status.find("\"ramTotal\":8192") != std::string::npos &&
          status.find("\"pinRotated\":false") != std::string::npos,
          "provider sees host profile and live connected state");

    auto oldSession = nagiWifiControl("config");
    check(!oldSession.empty(), "config returns session key");
    std::atomic<bool> cancelled{true};
    bool stopped = false;
    try {
        wifi::connectSession(oldSession, wifi::modeCompute, &cancelled);
    } catch (...) {
        stopped = true;
    }
    check(stopped, "cancelled reconnect must not open a new compute session");
    capacity(oldSession);

    // Kick disconnects host and invalidates old session key.
    auto kicked = nagiWifiControl("kick");
    check(kicked.find("\"connected\":false") != std::string::npos &&
          kicked.find("\"peer\":null") != std::string::npos, "kick clears host");
    bool rejected = false;
    try {
        wifi::connectSession(oldSession, wifi::modeCompute);
    } catch (...) {
        rejected = true;
    }
    check(rejected, "kicked session key rejected");

    // Remove sends BYE and clears provider connected state promptly.
    check(nagiWifiControl("add " + code).find("\"state\":\"connected\"") != std::string::npos, "re-pair for remove");
    check(waitConnected(true), "provider connected before remove");
    check(nagiWifiControl("remove 127.0.0.1") == "[]", "remove returns empty list");
    check(waitConnected(false), "remove BYE clears provider");

    // Clear sends BYE and clears provider connected state promptly.
    check(nagiWifiControl("add " + code).find("\"state\":\"connected\"") != std::string::npos, "re-pair for clear");
    check(waitConnected(true), "provider connected before clear");
    check(nagiWifiControl("clear") == "[]", "clear returns empty list");
    check(waitConnected(false), "clear BYE clears provider");

    // Re-pair and keep persistent control channel alive for compute tests.
    check(nagiWifiControl("add " + code).find("\"state\":\"connected\"") != std::string::npos, "pair for compute");
    nagiWifiPeers() = nagiWifiControl("config");
    check(nagi_wifi_enabled(), "dynamically enabled once peers configured");
    mappingLifecycle();
    batched3dProduct();
    castMappedProduct();
    for (auto t : {GGML_TYPE_F32, GGML_TYPE_F16, GGML_TYPE_BF16, GGML_TYPE_Q4_0, GGML_TYPE_Q4_1,
                   GGML_TYPE_Q5_0, GGML_TYPE_Q5_1, GGML_TYPE_Q2_K, GGML_TYPE_Q3_K, GGML_TYPE_Q4_K,
                   GGML_TYPE_Q5_K, GGML_TYPE_Q6_K, GGML_TYPE_IQ4_NL, GGML_TYPE_IQ4_XS})
        product(t, false);
    product(GGML_TYPE_F16, false, false, false, true);
    product(GGML_TYPE_F32, false, true);
    product(GGML_TYPE_Q8_0, true);
    check(nagiWifiControl("clear") == "[]", "cleanup after disconnect test");

    if (const char* second = getenv("NAGI_TEST_SECOND")) {
        status = nagiWifiControl("start 127.0.0.1 64");
        check(status.find("\"compute\":\"auto\"") != std::string::npos &&
              status.find("\"allowed\":\"\"") != std::string::npos, "default settings");
        code = nagiWifiControl("code");
        check(nagiWifiControl("add "+code).find("\"127.0.0.1\"") != std::string::npos, "first helper");
        auto both = nagiWifiControl(std::string("add ")+second);
        check(both.find("\"127.0.0.1\"") != std::string::npos &&
              both.find("\"127.0.0.2\"") != std::string::npos, "second helper");
        nagiWifiPeers() = nagiWifiControl("config");
        product(GGML_TYPE_Q4_K, true, false, true);
        check(nagiWifiControl("clear") == "[]", "final clear");
    }
    puts("Wi-Fi authentication, capacity, dispatch, cache and failover OK");
}
