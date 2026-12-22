#include "channel.h"
#include "control.h"
#include "dispatch.h"
#include "../performance.h"
#include <ggml-cpu.h>
#include <bitset>
#include <map>
#include <mutex>
#include <sstream>
#include <tuple>

namespace wifi {
// The supported ABIs all use little-endian IEEE floats and GGUF block layouts.
// No graph, pointers, offsets, filenames or executable operations cross the LAN.
// slot, type, inner width, output width, columns, mapping number
using Request = std::array<uint32_t, 6>;
constexpr uint32_t maxSlots = 8192;
constexpr uint32_t maxPeers = 4;
static Request releaseMapping(uint32_t id) { return {maxSlots, 0, 0, 0, 0, id}; }
constexpr uint64_t maxWeight = 128 * nagiMiB;
constexpr uint64_t maxValues = 2 * 1024 * 1024;

static bool supported(uint32_t type) {
    switch (type) {
        case GGML_TYPE_F32: case GGML_TYPE_F16: case GGML_TYPE_BF16:
        case GGML_TYPE_Q4_0: case GGML_TYPE_Q4_1: case GGML_TYPE_Q5_0:
        case GGML_TYPE_Q5_1: case GGML_TYPE_Q8_0: case GGML_TYPE_Q2_K:
        case GGML_TYPE_Q3_K: case GGML_TYPE_Q4_K: case GGML_TYPE_Q5_K:
        case GGML_TYPE_Q6_K: return true;
        default: return false;
    }
}

static uint64_t weightBytes(const Request& r) {
    const uint64_t k = r[2], m = r[3], n = r[4];
    if (r[0] >= maxSlots || !supported(r[1]) || k < 32 || k > 65536 || k % 32 ||
        !m || m > 262144 || !n || n > 4096 || k*n > maxValues || m*n > maxValues ||
        k*m*n > (1ULL << 31)) return 0;
    const auto type = ggml_type(r[1]);
    if (k % ggml_blck_size(type)) return 0;
    uint64_t bytes = m * ggml_row_size(type, k);
    return bytes <= maxWeight ? bytes : 0;
}

// Use the helper CPU's ggml kernels directly. Only one activation row needs
// conversion scratch at a time. No model installation on the helper.
struct Matrix {
    Request shape;
    std::vector<uint8_t> weights;
    bool locked = false;
    Matrix(Request r, size_t bytes) : shape(r), weights(bytes) {
#ifdef _WIN32
        locked = VirtualLock(weights.data(), bytes) != 0;
#else
        locked = mlock(weights.data(), bytes) == 0;
#endif
    }
    ~Matrix() {
        if (!locked) return;
#ifdef _WIN32
        VirtualUnlock(weights.data(), weights.size());
#else
        munlock(weights.data(), weights.size());
#endif
    }
    void multiply(Channel& c, uint32_t n, std::atomic<uint32_t>& products) const {
        auto type = ggml_type(shape[1]);
        const auto* trait = ggml_get_type_traits_cpu(type);
        auto convert = ggml_get_type_traits_cpu(trait->vec_dot_type)->from_float;
        require(trait->vec_dot && convert);
        size_t k = shape[2], m = shape[3];
        std::vector<float> x(k*n), y(m*n);
        std::vector<uint8_t> row(ggml_row_size(trait->vec_dot_type, k));
        c.read(x.data(), x.size()*sizeof(float));
        // Keep non-finite/extreme activations away from integer quantizers.
        for (float v : x) require(v >= -1e20f && v <= 1e20f);
        for (size_t col = 0; col < n; ++col) {
            require(!c.stop->load());
            convert(x.data()+col*k, row.data(), k);
            const auto stride = weights.size()/m;
            for (size_t j = 0; j < m; ++j)
                trait->vec_dot(int(k), &y[col*m+j], 0, weights.data()+j*stride, 0, row.data(), 0, 1);
        }
        ++products;
        c.write(y.data(), y.size()*sizeof(float));
    }
};

struct Server {
    std::atomic<bool> stop{false}, connected{false};
    std::atomic<uint32_t> used{0}, products{0};
    std::string code;
    Key key;
    uint32_t limit;
    Stream listener;
    std::thread thread;

    Server(const std::string& host, uint32_t mib)
        : limit(mib), listener(socket(AF_INET, SOCK_STREAM, 0)) {
        require(limit >= 32 && limit <= 8192);
        auto addr = address(host);
#ifndef _WIN32
        int one = 1;
        setsockopt(listener.fd, SOL_SOCKET, SO_REUSEADDR, &one, sizeof(one));
#endif
        require(bind(listener.fd, reinterpret_cast<sockaddr*>(&addr), sizeof(addr)) == 0);
        require(listen(listener.fd, 2) == 0);
        randomBytes(key.data(), key.size());
        code = host + "/";
        for (auto b : key) {
            constexpr auto hex = "0123456789abcdef";
            code += hex[b >> 4];
            code += hex[b & 15];
        }
        thread = std::thread([this] { run(); });
    }
    ~Server() {
        stop = true;
        if (thread.joinable()) thread.join();
        crypto_wipe(key.data(), key.size());
    }

    void serve(Channel& c) {
        c.handshake(key, true);
        connected = true;
        ggml_cpu_init();
        std::map<uint32_t, std::unique_ptr<Matrix>> cache;
        uint64_t total = 0;
        auto nextCheck = Clock::now();
        while (!stop) {
            Request r;
            c.read(r.data(), sizeof(r), 120);
            require(r[5] != 0);
            if (r == releaseMapping(r[5])) {
                // A model stage ended. Keep the other mappings on this connection.
                for (auto it = cache.begin(); it != cache.end();) {
                    if (it->second->shape[5] == r[5]) {
                        total -= it->second->weights.size();
                        it = cache.erase(it);
                    } else ++it;
                }
                used = uint32_t((total+nagiMiB-1)/nagiMiB);
                continue;
            }
            auto bytes = weightBytes(r);
            require(bytes > 0);
            auto it = cache.find(r[0]);
            if (it == cache.end()) {
                const auto room = nagiLiveAvailableMiB();
                // Decline just this matrix. Leave room for IO and the UI.
                if (total + bytes <= limit*nagiMiB && (!room || *room >= 256 + (bytes+nagiMiB-1)/nagiMiB)) {
                    try {
                        it = cache.emplace(r[0], std::make_unique<Matrix>(r, size_t(bytes))).first;
                    } catch (const std::bad_alloc&) {
                        // The estimate may be stale or address space fragmented.
                    }
                }
                if (it == cache.end()) {
                    uint8_t declined = 0;
                    c.write(&declined, 1);
                    continue;
                }
                uint8_t upload = 1;
                c.write(&upload, 1);
                c.read(it->second->weights.data(), size_t(bytes));
                total += bytes;
                used = uint32_t((total+nagiMiB-1)/nagiMiB);
            } else {
                require(std::equal(r.begin(), r.begin()+4, it->second->shape.begin()) &&
                        r[5] == it->second->shape[5]);
            }
            it->second->multiply(c, r[4], products);
            if (Clock::now() >= nextCheck) {
                auto room = nagiLiveAvailableMiB();
                if (room && *room < 128) return;
                nextCheck = Clock::now() + seconds(1);
            }
        }
    }

    void run() {
        while (!stop) {
            try {
                if (!listener.ready(false, 100)) continue;
                sockaddr_in peer{};
                socklen_t len = sizeof(peer);
                auto fd = accept(listener.fd, reinterpret_cast<sockaddr*>(&peer), &len);
                if (fd == invalid) continue;
                Stream incoming(fd, &stop);
                if (local(peer.sin_addr)) {
                    auto c = std::make_unique<Channel>(std::move(incoming));
                    serve(*c);
                }
            } catch (...) {
                // Invalid authentication, cancellation, OOM and disconnects
                // release the entire per-connection cache before accepting again.
            }
            used = 0;
            connected = false;
        }
    }
};

struct Peer {
    std::unique_ptr<Channel> channel;
    std::bitset<maxSlots> slots{};
    uint64_t assigned = 0;
    uint64_t rejectedSize = maxWeight+1;

    bool product(Request r, ggml_tensor* dst, bool upload) {
        auto& c = *channel;
        // Large image graphs can contain thousands of columns. Stream
        // consecutive columns through the same slot with bounded scratch.
        const uint64_t k = r[2], m = r[3];
        const auto limit = std::min<uint64_t>({4096, maxValues/k, maxValues/m, (1ULL<<31)/(k*m)});
        const size_t cols = size_t(dst->ne[1]);
        auto x = static_cast<const float*>(dst->src[1]->data);
        auto y = static_cast<float*>(dst->data);
        for (size_t col = 0; col < cols; col += r[4]) {
            r[4] = uint32_t(std::min<uint64_t>(limit, cols-col));
            c.write(r.data(), sizeof(r));
            // A slot is immutable until its mapping is released.
            // Negotiate capacity once, saving a round trip on later tokens.
            if (!col && upload) {
                uint8_t status;
                c.read(&status, 1);
                if (!status) {
                    rejectedSize = std::min(rejectedSize, weightBytes(r));
                    return false;
                }
                require(status == 1);
                c.write(dst->src[0]->data, size_t(weightBytes(r)));
            }
            c.write(x+col*k, sizeof(float)*k*r[4]);
            // A failed read is safe: the local CPU kernel overwrites all of dst.
            c.read(y+col*m, sizeof(float)*m*r[4]);
            for (size_t i = col*m; i < (col+r[4])*m; ++i)
                require(y[i] >= -1e30f && y[i] <= 1e30f);
        }
        return true;
    }
};

struct Mapping { const void* owner; uintptr_t end; uint32_t id; };
struct Assignment { size_t peer; uint32_t slot; uint64_t bytes; };
using Identity = std::tuple<uint32_t, uintptr_t, uint32_t, uint32_t, uint32_t>;
struct Client {
    std::mutex mutex;
    std::map<uintptr_t, Mapping> mappings;
    uint32_t serial = 0;
    std::map<Identity, Assignment> placed;
    std::vector<Peer> peers;
    size_t next = 0;
    bool tried = false;
    void connectAll() {
        tried = true;
        std::istringstream codes(std::getenv("NAGI_WIFI"));
        std::string code;
        for (uint32_t i = 0; i < maxPeers && codes >> code; ++i) {
            try { peers.push_back({connectPeer(code)}); } catch (...) {}
        }
    }

    void release(uint32_t id) {
        if (mappings.empty()) {
            peers.clear();
            placed.clear();
            tried = false;
            next = 0;
            return;
        }
        std::array<bool, maxPeers> notify{};
        auto it = placed.lower_bound(Identity{id, 0, 0, 0, 0});
        while (it != placed.end() && std::get<0>(it->first) == id) {
            const auto& a = it->second;
            auto& peer = peers[a.peer];
            peer.slots.reset(a.slot);
            peer.assigned -= a.bytes;
            notify[a.peer] = true;
            it = placed.erase(it);
        }
        const auto request = releaseMapping(id);
        for (size_t i = 0; i < peers.size(); ++i) {
            auto& peer = peers[i];
            if (!notify[i] || !peer.channel) continue;
            try {
                peer.channel->write(request.data(), sizeof(request));
                peer.rejectedSize = maxWeight+1;
            } catch (...) { peer.channel.reset(); }
        }
    }

    bool compute(ggml_tensor* dst) {
        auto a = dst->src[0], b = dst->src[1];
        if (dst->src[2] || dst->type != GGML_TYPE_F32 || b->type != GGML_TYPE_F32 ||
            !ggml_is_matrix(a) || !ggml_is_matrix(b) || !ggml_is_matrix(dst) ||
            !ggml_is_contiguous(a) || !ggml_is_contiguous(b) || !ggml_is_contiguous(dst) ||
            a->ne[0] != b->ne[0] || a->ne[1] != dst->ne[0] || b->ne[1] != dst->ne[1] ||
            a->ne[0] > 65536 || a->ne[1] > 262144 || b->ne[1] < 1 || b->ne[1] > 65536) return false;
        Request r{0, uint32_t(a->type), uint32_t(a->ne[0]), uint32_t(a->ne[1]), 1, 0};
        auto bytes = weightBytes(r);
        if (bytes < 256*1024 || bytes != ggml_nbytes(a)) return false;
        std::lock_guard<std::mutex> lock(mutex);
        auto ptr = reinterpret_cast<uintptr_t>(a->data);
        auto it = mappings.upper_bound(ptr);
        if (it == mappings.begin()) return false;
        --it;
        if (ptr >= it->second.end || bytes > it->second.end-ptr) return false;
        r[5] = it->second.id;
        if (!tried) connectAll();
        if (peers.empty()) return false;

        Identity id{it->second.id, ptr, r[1], r[2], r[3]};
        auto found = placed.find(id);
        if (found != placed.end()) {
            auto& peer = peers[found->second.peer];
            if (peer.channel) {
                r[0] = found->second.slot;
                try { return peer.product(r, dst, false); }
                catch (...) { peer.channel.reset(); }
            }
            // Re-send the complete matrix to a surviving peer. If none can
            // take it, ggml recomputes the entire output locally.
            placed.erase(found);
        }
        for (size_t i = 0; i < peers.size(); ++i) {
            size_t index = next++ % peers.size();
            auto& peer = peers[index];
            if (!peer.channel || peer.slots.all() || bytes >= peer.rejectedSize) continue;
            r[0] = 0;
            while (peer.slots[r[0]]) ++r[0];
            try {
                if (!peer.product(r, dst, true)) continue;
                placed.emplace(id, Assignment{index, r[0], bytes});
                peer.slots.set(r[0]);
                peer.assigned += bytes;
                // Only whole, read-only model pages can be discarded safely.
                // The original mapping remains usable for local fallback.
#ifdef _WIN32
                VirtualUnlock(a->data, SIZE_T(bytes));
#else
                long pageSize = sysconf(_SC_PAGESIZE);
                if (pageSize <= 0) return true;
                uintptr_t page = uintptr_t(pageSize);
                uintptr_t start = (ptr+page-1)/page*page;
                uintptr_t end = (ptr+bytes)/page*page;
                if (end > start) madvise(reinterpret_cast<void*>(start), end-start, MADV_DONTNEED);
#endif
                return true;
            } catch (...) { peer.channel.reset(); }
        }
        return false;
    }
};

static Client& client() {
    static Client instance;
    return instance;
}
} // namespace wifi

extern "C" bool nagi_wifi_enabled() {
    static const bool enabled = [] { auto p = std::getenv("NAGI_WIFI"); return p && *p; }();
    return enabled;
}
extern "C" int nagi_wifi_mib() {
    if (!nagi_wifi_enabled()) return -1;
    auto& c = wifi::client();
    std::lock_guard<std::mutex> lock(c.mutex);
    uint64_t total = 0;
    for (const auto& peer : c.peers) if (peer.channel) total += peer.assigned;
    return int((total+nagiMiB-1)/nagiMiB);
}
extern "C" void nagi_wifi_map(const void* owner, void* ptr, size_t size) {
    const auto start = reinterpret_cast<uintptr_t>(ptr);
    if (!nagi_wifi_enabled() || !size || size > UINTPTR_MAX-start) return;
    try {
        auto& c = wifi::client();
        std::lock_guard<std::mutex> lock(c.mutex);
        if (c.serial != UINT32_MAX)
            c.mappings.emplace(start, wifi::Mapping{owner, start+size, ++c.serial});
    } catch (...) {}
}
// llama.cpp can unmap individual weights as well as prefixes and suffixes.
// Keep both live fragments eligible, excluding any new allocation in the gap.
extern "C" void nagi_wifi_trim(const void* owner, void* ptr, size_t size) {
    const auto first = reinterpret_cast<uintptr_t>(ptr);
    if (!nagi_wifi_enabled() || !size || size > UINTPTR_MAX-first) return;
    const auto last = first+size;
    auto& c = wifi::client();
    std::lock_guard<std::mutex> lock(c.mutex);
    auto it = c.mappings.upper_bound(first);
    if (it != c.mappings.begin()) --it;
    uint32_t id = 0;
    while (it != c.mappings.end() && it->first < last) {
        auto range = it->second;
        if (range.owner != owner || range.end <= first) {
            ++it;
            continue;
        }
        id = range.id;
        if (it->first < first) {
            it->second.end = first;
            ++it;
        } else it = c.mappings.erase(it);
        if (range.end > last) {
            // If tracking this fragment fails it will simply run locally.
            try { c.mappings.emplace(last, range); } catch (...) {}
            break;
        }
    }
    if (id) c.release(id);
}
extern "C" void nagi_wifi_unmap(const void* owner) {
    if (!nagi_wifi_enabled()) return;
    auto& c = wifi::client();
    std::lock_guard<std::mutex> lock(c.mutex);
    uint32_t id = 0;
    for (auto it = c.mappings.begin(); it != c.mappings.end();) {
        if (it->second.owner == owner) {
            id = it->second.id;
            it = c.mappings.erase(it);
        } else ++it;
    }
    if (id) c.release(id);
}
extern "C" bool nagi_wifi_compute(ggml_tensor* dst) {
    try { return wifi::client().compute(dst); }
    catch (...) { return false; }
}

std::string nagiWifiControl(const std::string& command) {
    using namespace wifi;
    static std::mutex control;
    static std::unique_ptr<Server> server;
    static std::map<std::string, std::string> peers;
    std::lock_guard<std::mutex> lock(control);
    try {
        std::istringstream in(command);
        std::string op, arg, extra;
        in >> op;
        if (op != "add" && op != "start") require(!(in >> extra));
        if (op == "interfaces") {
            std::string result = "ips";
            for (auto& ip : interfaces()) result += " " + ip;
            return result;
        }
        if (op == "add") {
            require((in >> arg) && !(in >> extra));
            auto ip = arg.substr(0, arg.find('/'));
            require(peers.size() < maxPeers || peers.count(ip));
#ifndef NAGI_WIFI_TEST
            for (auto& host : interfaces()) require(ip != host);
#endif
            connectPeer(arg);
            peers[ip] = arg;
        } else if (op == "clear") peers.clear();
        if (op == "peers" || op == "add" || op == "clear" || op == "config") {
            std::string result;
            for (auto& peer : peers) {
                if (!result.empty()) result += " ";
                result += op == "config" ? peer.second : peer.first;
            }
            return result;
        }
        if (op == "start") {
            uint32_t limit = 0;
            require((in >> arg >> limit) && !(in >> extra) && !server);
            initSockets();
            server = std::make_unique<Server>(arg, limit);
        } else if (op == "stop") server.reset();
        else if (op != "status") return "error";
        if (!server) return "off";
        return server->code + " " + std::to_string(server->limit) + " " +
            std::to_string(server->used.load()) + " " + std::to_string(server->products.load()) +
            (server->connected ? " 1" : " 0");
    } catch (...) { return "error"; }
}
