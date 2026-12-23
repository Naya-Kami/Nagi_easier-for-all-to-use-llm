#include "channel.h"
#include "control.h"
#include "dispatch.h"
#include "device.h"
#include <ggml-cpu.h>
#include <bitset>
#include <charconv>
#include <map>
#include <mutex>
#include <optional>
#include <sstream>
#include <tuple>

namespace wifi {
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

static uint64_t weightBytes(const Request& r, bool whole = false) {
    const uint64_t k = r[2], m = r[3], n = r[4];
    if (r[0] >= maxSlots || !supported(r[1]) || k < 32 || k > 65536 || k % 32 ||
        !m || m > 262144 || !n || n > 4096 || k*n > maxValues || m*n > maxValues ||
        k*m*n > (1ULL << 31)) return 0;
    const auto type = ggml_type(r[1]);
    if (k % ggml_blck_size(type)) return 0;
    uint64_t bytes = m * ggml_row_size(type, k);
    return bytes <= (whole ? maxWeight*(maxPeers+1) : maxWeight) ? bytes : 0;
}

// One connection caches only the row ranges assigned to this device.
struct Matrix {
    Request shape;
    Part part;
    std::vector<uint8_t> weights;
    bool locked = false;
    explicit Matrix(Request r) : shape(r), part{ggml_type(r[1]), r[2], r[3], {}} {}

    bool allocate(Device& device, const Capacity& room) {
        if (weightBytes(shape) > room.bytes()) return false;
        device.prepare(part, shape[4], room);
        if (part.cpuBytes() > room.ram || part.bytes() > room.budget) return false;
        if (!part.cpuBytes()) return true;
        weights.resize(part.cpuBytes());
#ifdef _WIN32
        locked = VirtualLock(weights.data(), weights.size()) != 0;
#else
        locked = mlock(weights.data(), weights.size()) == 0;
#endif
        return true;
    }
    ~Matrix() {
        if (!locked) return;
#ifdef _WIN32
        VirtualUnlock(weights.data(), weights.size());
#else
        munlock(weights.data(), weights.size());
#endif
    }
    void receive(Channel& c) {
        c.read(weights.data(), weights.size());
        if (!part.gpu) return;
        const size_t bytes = size_t(weightBytes(shape))-weights.size();
        // Match the authenticated record boundaries while staging at most 1 MiB.
        std::vector<uint8_t> stage(std::min<size_t>(nagiMiB, bytes));
        for (size_t pos = 0; pos < bytes; pos += stage.size()) {
            const size_t count = std::min(stage.size(), bytes-pos);
            c.read(stage.data(), count);
            part.gpu->write(stage.data(), pos, count);
        }
    }
};

struct Server {
    std::atomic<bool> stop{false};
    std::atomic<uint32_t> used{0}, products{0}, gpuUsed{0}, gpuProducts{0}, threads{0};
    const Endpoint host;
    const std::optional<Endpoint> only;
    const bool allowGpu;
    std::mutex peerMutex;
    std::string connectedIP;
    Key key;
    const uint32_t limit;
    Stream listener;
    std::thread thread;

    Server(const Endpoint& bindTo, uint32_t mib, bool accelerate, const std::optional<Endpoint>& allowed)
        : host(assignedAddress(bindTo)), only(allowed), allowGpu(accelerate), limit(mib),
          listener(socket(host.family(), SOCK_STREAM, 0)) {
        require(limit >= 32 && limit <= 8192);
        if (only) require(only->tail == host.tail && only->family() == host.family());
        int one = 1;
#ifdef _WIN32
        require(setsockopt(listener.fd, SOL_SOCKET, SO_EXCLUSIVEADDRUSE,
                           reinterpret_cast<const char*>(&one), sizeof(one)) == 0);
#else
        setsockopt(listener.fd, SOL_SOCKET, SO_REUSEADDR, &one, sizeof(one));
#endif
        if (host.family() == AF_INET6)
            require(setsockopt(listener.fd, IPPROTO_IPV6, IPV6_V6ONLY,
                               reinterpret_cast<const char*>(&one), sizeof(one)) == 0);
        pinTunnel(listener.fd, host);
        require(bind(listener.fd, host.addr(), host.size()) == 0);
        require(listen(listener.fd, 2) == 0);
        randomBytes(key.bytes.data(), key.bytes.size());
        thread = std::thread([this] { run(); });
    }
    std::string code() const {
        auto result = host.label() + "/";
        result.reserve(result.size() + 2*key.bytes.size());
        for (auto b : key.bytes) {
            constexpr auto hex = "0123456789abcdef";
            result += hex[b >> 4];
            result += hex[b & 15];
        }
        return result;
    }
    ~Server() {
        stop = true;
        if (thread.joinable()) thread.join();
    }

    void serve(Channel& c) {
        c.handshake(key, true);
        {
            std::lock_guard<std::mutex> lock(peerMutex);
            connectedIP = c.remote.ip();
        }
        std::unique_ptr<Device> device;
        std::map<uint32_t, std::unique_ptr<Matrix>> cache;
        const uint64_t budget = limit*nagiMiB;
        uint64_t total = 0;
        auto updateUsage = [&] {
            used = uint32_t((total+nagiMiB-1)/nagiMiB);
            gpuUsed = uint32_t((device->gpu.reserved+nagiMiB-1)/nagiMiB);
        };
        while (!stop) {
            Request r;
            c.read(r.data(), sizeof(r), 120);
            // Pairing only proves knowledge of the key. Don't launch CPU
            // threads or open a GPU until an inference client requests work.
            if (!device) {
                ggml_cpu_init();
                device = std::make_unique<Device>(allowGpu ? "auto" : "cpu", false, nagiThreads());
                threads = device->cpu.threads;
            }
            if (r == probe || r == refresh) {
                device->refresh(true);
                const auto report = device->report(budget-total);
                c.write(&report, sizeof(report));
                if (r == probe) {
                    std::vector<uint8_t> echo(chunk);
                    for (size_t size : {size_t(1), chunk}) {
                        c.read(echo.data(), size);
                        c.write(echo.data(), size);
                    }
                }
                continue;
            }
            require(r[5] != 0);
            if (r == releaseSlot(r[1], r[5])) {
                auto it = cache.find(r[1]);
                require(it != cache.end() && it->second->shape[5] == r[5]);
                total -= it->second->part.bytes();
                cache.erase(it);
                updateUsage();
                continue;
            }
            if (r == releaseMapping(r[5])) {
                for (auto it = cache.begin(); it != cache.end();) {
                    if (it->second->shape[5] == r[5]) {
                        total -= it->second->part.bytes();
                        it = cache.erase(it);
                    } else ++it;
                }
                updateUsage();
                continue;
            }
            require(weightBytes(r) > 0);
            auto it = cache.find(r[0]);
            if (it == cache.end()) {
                const auto room = device->capacity(budget-total, true);
                Offer offer{};
                try {
                    auto matrix = std::make_unique<Matrix>(r);
                    if (matrix->allocate(*device, room)) {
                        it = cache.emplace(r[0], std::move(matrix)).first;
                        offer = {1, it->second->part.cpuRows()};
                    }
                } catch (const std::bad_alloc&) {
                    // Preserve other slots when a new allocation is declined.
                    offer = {};
                }
                c.write(offer.data(), sizeof(offer));
                if (!offer[0]) continue;
                it->second->receive(c);
                total += it->second->part.bytes();
                const auto hostBytes = device->gpu.integrated() ? it->second->part.bytes()
                                                                 : it->second->part.cpuBytes();
                device->ram -= std::min<uint64_t>(device->ram, hostBytes);
                updateUsage();
            } else {
                require(std::equal(r.begin(), r.begin()+4, it->second->shape.begin()) &&
                        r[5] == it->second->shape[5]);
            }
            auto& matrix = *it->second;
            std::vector<float> x(size_t(r[2])*r[4]), reply(headerFloats+size_t(r[3])*r[4]);
            c.read(x.data(), x.size()*sizeof(float));
            for (float v : x) require(v >= -1e20f && v <= 1e20f);
            const auto start = Clock::now();
            const bool ok = device->multiply(matrix.part, matrix.weights.data(), x.data(),
                                             reply.data()+headerFloats, r[3], r[4], &stop);
            const auto elapsed = micros(start);
            if (ok) {
                ++products;
                if (matrix.part.gpu) ++gpuProducts;
            } else {
                require(!stop && matrix.part.gpu && !device->gpuRate);
                total -= matrix.part.bytes();
                cache.erase(it);
                updateUsage();
                device->refresh(true);
            }
            const auto report = device->report(budget-total, elapsed, !ok);
            std::memcpy(reply.data(), &report, sizeof(report));
            c.write(reply.data(), reply.size()*sizeof(float));
            if (device->low) return;
        }
    }

    void run() {
        auto nextCheck = Clock::now()+seconds(1);
        while (!stop) {
            if (Clock::now() >= nextCheck) {
                try { if (!assigned(host)) stop = true; }
                catch (...) { stop = true; }
                if (stop) break;
                nextCheck = Clock::now()+seconds(1);
            }
            try {
                if (!listener.ready(false, 100)) continue;
                Endpoint peer;
                peer.tail = host.tail;
                socklen_t len = sizeof(peer.storage);
                auto fd = accept(listener.fd, peer.addr(), &len);
                if (fd == invalid) continue;
                Stream incoming(fd, &stop);
                if (peer.family() == host.family() && peer.allowed() && (!only || only->sameIP(peer))) {
                    incoming.remote = peer;
                    incoming.sourceIndex = host.interfaceIndex;
                    incoming.checkRoute();
                    auto c = std::make_unique<Channel>(std::move(incoming));
                    serve(*c);
                }
            } catch (...) {
                // Invalid authentication, cancellation, OOM and disconnects
                // release the entire per-connection cache before accepting again.
            }
            used = 0;
            gpuUsed = 0;
            std::lock_guard<std::mutex> lock(peerMutex);
            connectedIP.clear();
        }
        listener.close();
    }
};

// Each slice owns a disjoint output interval in every column. Slot numbers
// are local to one peer and never contain addresses or file offsets.
struct Slice {
    uint32_t first = 0, rows = 0, peer = maxPeers, slot = maxSlots;
    uint32_t cpuRows = 0;
    bool done = false;
};
struct Operation {
    Request request;
    size_t stride;
    const uint8_t* weights;
    const float* x;
    float* y;
    uint64_t values;
    uint32_t pitch() const { return request[3]; }
    const uint8_t* at(uint32_t row) const { return weights+row*stride; }
};

// Discard only complete pages in the original read-only file mapping. They
// can be faulted back if a transfer fails at any later point.
static void discard(const uint8_t* data, size_t bytes) {
    auto ptr = reinterpret_cast<uintptr_t>(data);
#ifdef _WIN32
    SYSTEM_INFO info;
    GetSystemInfo(&info);
    const auto page = uintptr_t(info.dwPageSize);
#else
    const auto size = sysconf(_SC_PAGESIZE);
    if (size <= 0) return;
    const auto page = uintptr_t(size);
#endif
    const auto skip = (page-ptr%page)%page;
    if (bytes <= skip) return;
    bytes = (bytes-skip)/page*page;
    if (!bytes) return;
#ifdef _WIN32
    VirtualUnlock(const_cast<uint8_t*>(data+skip), bytes);
#else
    madvise(const_cast<uint8_t*>(data+skip), bytes, MADV_DONTNEED);
#endif
}

struct Peer {
    Lane lane;
    std::unique_ptr<Channel> channel;
    std::bitset<maxSlots> slots{};
    uint64_t assigned = 0;
    uint64_t rejectedSize = maxWeight+1;
    Candidate node;
    Clock::time_point nextRefresh{};

    void query(bool initial) {
        auto& c = *channel;
        const auto& command = initial ? probe : refresh;
        c.write(command.data(), sizeof(command));
        Report report;
        c.read(&report, sizeof(report), initial ? 15 : 8);
        require(!report.retryCpu);
        node.capacity = capacityFrom(report);
        if (initial) {
            std::vector<uint8_t> echo(chunk);
            for (size_t size : {size_t(1), chunk}) {
                const auto start = Clock::now();
                c.write(echo.data(), size);
                c.read(echo.data(), size);
                if (size == 1) node.link.latency = micros(start);
                else node.link.measure(2*size, micros(start), 0, 1);
            }
        }
        nextRefresh = Clock::now()+seconds(5);
        rejectedSize = maxWeight+1;
    }
    Candidate candidate() {
        if (!channel || slots.all()) return {};
        // Revisit formerly full peers, even if they have no active slots.
        if (Clock::now() >= nextRefresh) {
            try { query(false); }
            catch (...) { channel.reset(); return {}; }
        }
        auto result = node;
        result.capacity.budget = std::min(result.capacity.budget, rejectedSize-1);
        return result;
    }

    void forget(const Slice& slice, size_t stride, uint32_t id) {
        slots.reset(slice.slot);
        assigned -= slice.rows*stride;
        if (!channel) return;
        try {
            const auto command = releaseSlot(slice.slot, id);
            channel->write(command.data(), sizeof(command));
            nextRefresh = {};
        } catch (...) { channel.reset(); }
    }

    enum class Result : uint8_t { complete, declined, retryCpu };

    Result product(const Operation& op, Slice& slice) {
        auto r = op.request;
        const auto k = r[2], cols = r[4];
        const auto rows = r[3] = slice.rows;
        const size_t bytes = rows*op.stride;
        const bool upload = slice.slot == maxSlots;
        if (upload) {
            if (bytes > candidate().uploadRoom()) return Result::declined;
            r[0] = 0;
            while (slots[r[0]]) ++r[0];
        } else r[0] = slice.slot;
        auto& c = *channel;
        const auto values = std::min(op.values, batchValues(node.capacity.ram));
        auto limit = std::min<uint64_t>({cols, node.link.columns(k, rows), values/k, values/op.pitch(),
                                         (1ull<<31)/(uint64_t(k)*rows)});
        require(limit && bytes && bytes <= maxWeight);
        std::vector<float> reply;
        for (;;) {
            try {
                reply.resize(headerFloats+rows*limit);
                break;
            } catch (const std::bad_alloc&) {
                if (limit == 1) return Result::declined;
                limit = (limit+1)/2;
            }
        }
        for (size_t col = 0; col < cols; col += r[4]) {
            r[4] = uint32_t(std::min<uint64_t>(limit, cols-col));
            const bool first = !col && upload;
            const auto start = Clock::now();
            c.write(r.data(), sizeof(r));
            if (first) {
                Offer offer;
                c.read(offer.data(), sizeof(offer));
                if (!offer[0]) {
                    rejectedSize = std::min<uint64_t>(rejectedSize, bytes);
                    return Result::declined;
                }
                require(offer[0] == 1 && offer[1] <= rows);
                slice.cpuRows = offer[1];
                const auto cpuBytes = offer[1]*op.stride;
                const auto* data = op.at(slice.first);
                c.write(data, cpuBytes);
                if (bytes > cpuBytes) c.write(data+cpuBytes, bytes-cpuBytes);
            }
            const size_t sent = sizeof(float)*k*r[4];
            const size_t received = sizeof(Report)+sizeof(float)*rows*r[4];
            c.write(op.x+col*k, sent);
            c.read(reply.data(), received);
            Report report;
            std::memcpy(&report, reply.data(), sizeof(report));
            node.capacity = capacityFrom(report);
            if (report.retryCpu) {
                require(report.retryCpu == 1 && !report.gpuRate && slice.cpuRows < rows);
                if (!upload) {
                    slots.reset(slice.slot);
                    assigned -= bytes;
                    slice.slot = maxSlots;
                }
                return Result::retryCpu;
            }
            node.link.measure(sent+received+(first ? bytes : 0), micros(start), report.elapsedUs, first ? 2 : 1);
            if (rejectedSize > maxWeight) nextRefresh = Clock::now()+seconds(5);
            auto* result = reply.data()+headerFloats;
            const size_t count = size_t(rows)*r[4];
            for (size_t i = 0; i < count; ++i)
                require(result[i] >= -1e30f && result[i] <= 1e30f);
            for (size_t j = 0; j < r[4]; ++j)
                std::copy_n(result+j*rows, rows, op.y+(col+j)*op.pitch()+slice.first);
        }
        if (upload) {
            slice.slot = r[0];
            slots.set(r[0]);
            assigned += bytes;
            discard(op.at(slice.first), bytes);
        }
        return Result::complete;
    }

    bool compute(const Operation& op, Slice& slice) {
        if (!channel) return false;
        try {
            auto result = product(op, slice);
            if (result == Result::retryCpu) result = product(op, slice);
            return result == Result::complete;
        } catch (...) { channel.reset(); return false; }
    }
};

struct Mapping { const void* owner; uintptr_t end; uint32_t id; };
using Identity = std::tuple<uint32_t, uintptr_t, uint32_t, uint32_t, uint32_t>;
struct Plan {
    std::array<Slice, maxPeers> slices{};
    unsigned count = 0;
    size_t stride = 0;
    Part local{};
    unsigned uses = 0, pendingChanges = 0;
    Clock::time_point nextReview = Clock::now()+seconds(4);
};

struct Client {
    std::mutex mutex;
    std::map<uintptr_t, Mapping> mappings;
    uint32_t serial = 0;
    std::unique_ptr<Device> device;
    std::map<Identity, Plan> placed;
    std::array<std::unique_ptr<Peer>, maxPeers> peers;
    unsigned peerCount = 0;
    Clock::time_point nextMove{};

    void connectAll(unsigned threads) {
        struct Connect {
            Peer* peer = nullptr;
            std::string_view code;
            bool operator()() {
                try {
                    peer->channel = connectPeer(code);
                    peer->query(true);
                    return true;
                } catch (...) { peer->channel.reset(); return false; }
            }
        };
        std::array<Connect, maxPeers> jobs;
        std::array<Lane::Ticket, maxPeers> pending;
        // The immutable job configuration outlives all tickets. Avoid making
        // more in-memory copies of the session keys in worker threads.
        std::string_view codes(nagiWifiPeers());
        for (unsigned i = 0; i < maxPeers && !codes.empty(); ++i) {
            const auto end = codes.find(' ');
            jobs[i].code = codes.substr(0, end);
            codes.remove_prefix(end == codes.npos ? codes.size() : end+1);
            peers[i] = std::make_unique<Peer>();
            jobs[i].peer = peers[i].get();
            peers[i]->lane.submit(pending[i], jobs[i]);
            peerCount = i+1;
        }
        device = std::make_unique<Device>(nagiComputeMode(), true, threads);
    }

    void release(uint32_t id) {
        if (mappings.empty()) {
            placed.clear();
            for (auto& peer : peers) peer.reset();
            peerCount = 0;
            nextMove = {};
            device.reset();
            return;
        }
        std::array<bool, maxPeers> notify{};
        auto it = placed.lower_bound(Identity{id, 0, 0, 0, 0});
        while (it != placed.end() && std::get<0>(it->first) == id) {
            const auto& plan = it->second;
            for (const auto& s : plan.slices) {
                if (s.slot == maxSlots) continue;
                auto& peer = *peers[s.peer];
                peer.slots.reset(s.slot);
                peer.assigned -= s.rows*plan.stride;
                notify[s.peer] = true;
            }
            it = placed.erase(it);
        }
        const auto request = releaseMapping(id);
        for (unsigned i = 0; i < peerCount; ++i) {
            auto& peer = *peers[i];
            if (!notify[i] || !peer.channel) continue;
            try {
                peer.channel->write(request.data(), sizeof(request));
                peer.nextRefresh = {};
            } catch (...) { peer.channel.reset(); }
        }
    }

    // New matrices use the latest samples. Reconsider cached ones only
    // occasionally. Estimates for an existing plan include its reusable bytes.
    void distribute(const Operation& op, Plan& plan, bool cached) {
        if (cached) {
            if (++plan.uses < 8 || Clock::now() < nextMove || Clock::now() < plan.nextReview) return;
            plan.uses = 0;
            plan.nextReview = Clock::now()+seconds(4);
        }
        const auto& r = op.request;
        std::array<Candidate, maxPeers+1> nodes{};
        nodes[0].capacity = device->capacity();
        for (unsigned i = 0; i < peerCount; ++i) nodes[i+1] = peers[i]->candidate();
        Division current{};
        if (cached) {
            current[0] = r[3];
            if (plan.local.gpu && nodes[0].capacity.gpu) {
                nodes[0].capacity.vram += plan.local.gpu->bytes;
                if (device->gpu.integrated()) nodes[0].capacity.budget += plan.local.gpu->bytes;
            }
            for (const auto& s : plan.slices) {
                if (s.slot == maxSlots || !peers[s.peer]->channel) continue;
                current[0] -= s.rows;
                current[s.peer+1] += s.rows;
                auto& node = nodes[s.peer+1];
                if (!node.link.bandwidth) node = peers[s.peer]->node; // all slots occupied
                node.capacity.budget += s.rows*op.stride;
                node.capacity.ram += s.cpuRows*op.stride;
                if (node.capacity.gpu) node.capacity.vram += (s.rows-s.cpuRows)*op.stride;
            }
        }
        auto rows = divide(r[2], r[3], r[4], op.stride, nodes);
        if (cached) {
            const auto movement = changes(current, rows, r[3]);
            const auto sustained = movement & plan.pendingChanges;
            plan.pendingChanges = movement;
            if (!sustained) return;
        }
        Plan next;
        next.stride = op.stride;
        uint32_t first = 0;
        double uploadUs = 0;
        for (unsigned i = 0; i < peerCount; ++i) {
            if (!rows[i+1]) continue;
            auto& slice = next.slices[next.count++];
            slice = {first, rows[i+1], i};
            for (auto& old : plan.slices) {
                if (old.peer == i && old.first == first && old.rows == slice.rows) {
                    slice = old;
                    old.slot = maxSlots;
                    break;
                }
            }
            if (slice.slot == maxSlots)
                uploadUs += slice.rows*op.stride/nodes[i+1].link.bandwidth;
            first += rows[i+1];
        }
        if (cached) {
            // Bound repeat uploads across the whole model, especially on
            // slower links. Leave unrelated matrices and unchanged slots alone.
            nextMove = Clock::now()+microseconds(int64_t(std::max(2e6, uploadUs*10)));
            for (const auto& old : plan.slices)
                if (old.slot != maxSlots) peers[old.peer]->forget(old, op.stride, r[5]);
        }
        next.local = {ggml_type(r[1]), r[2], rows[0], {}};
        if (plan.local.rows == rows[0]) next.local.gpu = std::move(plan.local.gpu);
        plan = std::move(next);
        if (plan.local.gpu) return;
        device->prepare(plan.local, r[4], cached ? device->capacity(8192*nagiMiB, true) : nodes[0].capacity);
        if (plan.local.gpu) {
            const auto gpuStart = first+plan.local.cpuRows();
            const auto size = (op.pitch()-gpuStart)*op.stride;
            try {
                plan.local.gpu->write(op.at(gpuStart), 0, size);
                discard(op.at(gpuStart), size);
            } catch (...) { plan.local.gpu.reset(); }
        }
    }

    bool execute(const Operation& op, Plan& plan) {
        struct Job {
            unsigned index;
            Peer* peer;
            const Operation* op;
            Plan* plan;
            bool operator()() {
                for (auto& s : plan->slices)
                    if (s.peer == index) s.done = peer->compute(*op, s);
                return true;
            }
        };
        std::array<Job, maxPeers> jobs{};
        std::array<Lane::Ticket, maxPeers> pending;
        std::array<bool, maxPeers> active{};
        for (auto& s : plan.slices) {
            s.done = false;
            if (s.peer < maxPeers) active[s.peer] = true;
        }
        for (unsigned i = 0; i < peerCount; ++i) {
            if (!active[i]) continue;
            jobs[i] = {i, peers[i].get(), &op, &plan};
            peers[i]->lane.submit(pending[i], jobs[i]);
        }
        // Remote transfers, remote products, the local CPU team and the
        // local GPU all have independent work. Never return with writes in flight.
        const uint32_t first = op.pitch()-plan.local.rows;
        const auto n = op.request[4];
        bool ok = device->multiply(plan.local, op.at(first), op.x, op.y+first, op.pitch(), n);
        for (auto& ticket : pending) ok &= ticket.wait();
        if (!ok) return false;
        for (unsigned j = 0; j < plan.count; ++j) {
            auto& s = plan.slices[j];
            if (s.done) continue;
            // Recompute only an incomplete interval, including any columns
            // received before failure. Successes in other intervals stay valid.
            const auto lost = s.peer;
            if (s.slot != maxSlots) peers[lost]->forget(s, op.stride, op.request[5]);
            s.slot = maxSlots;
            s.peer = maxPeers;
            for (unsigned i = 0; i < peerCount; ++i) {
                if (i != lost && peers[i]->compute(op, s)) {
                    s.peer = i;
                    break;
                }
            }
            if (s.peer == maxPeers &&
                !device->cpu.multiply(plan.local.type, plan.local.k, s.rows, n, op.at(s.first),
                                      op.x, op.y+s.first, op.pitch())) return false;
        }
        return true;
    }

    bool compute(ggml_tensor* dst, unsigned threads) {
        auto a = dst->src[0], b = dst->src[1];
        // The wire operation is a plain product. Preserve explicit precision
        // requirements and either operand's scale in the original engine.
        if (dst->src[2] || dst->src[3] || ggml_prec_get_acc(dst) != GGML_PREC_UNDEFINED ||
            ggml_prec_get_src(dst, 1) != GGML_PREC_UNDEFINED ||
            dst->type != GGML_TYPE_F32 || b->type != GGML_TYPE_F32 ||
            !ggml_is_matrix(a) || !ggml_is_matrix(b) || !ggml_is_matrix(dst) ||
            !ggml_is_contiguous(a) || !ggml_is_contiguous(b) || !ggml_is_contiguous(dst) ||
            a->ne[0] != b->ne[0] || a->ne[1] != dst->ne[0] || b->ne[1] != dst->ne[1] ||
            a->ne[0] > 65536 || a->ne[1] > 262144 || b->ne[1] < 1 || b->ne[1] > 65536) return false;
        Request r{0, uint32_t(a->type), uint32_t(a->ne[0]), uint32_t(a->ne[1]), 1, 0};
        const auto bytes = weightBytes(r, true);
        if (bytes < 256ull*1024 || bytes != ggml_nbytes(a) ||
            uint64_t(std::max(r[2], r[3]))*b->ne[1] > SIZE_MAX/sizeof(float)) return false;
        std::lock_guard<std::mutex> lock(mutex);
        const auto ptr = reinterpret_cast<uintptr_t>(a->data);
        auto it = mappings.upper_bound(ptr);
        if (it == mappings.begin()) return false;
        --it;
        if (ptr >= it->second.end || bytes > it->second.end-ptr) return false;
        r[4] = uint32_t(b->ne[1]);
        r[5] = it->second.id;
        if (!device) connectAll(threads);
        device->refresh();

        Operation op{r, ggml_row_size(a->type, r[2]), static_cast<const uint8_t*>(a->data),
                     static_cast<const float*>(b->data), static_cast<float*>(dst->data), batchValues(device->ram)};
        Identity id{r[5], ptr, r[1], r[2], r[3]};
        auto found = placed.find(id);
        if (found == placed.end()) {
            Plan plan;
            distribute(op, plan, false);
            if (!plan.count && !plan.local.gpu) return false;
            found = placed.emplace(id, std::move(plan)).first;
        } else distribute(op, found->second, true);
        if (!found->second.local.gpu && std::none_of(peers.begin(), peers.end(),
            [](const auto& peer) { return peer && peer->channel; })) return false;
        return execute(op, found->second);
    }
};

static Client& client() {
    static Client instance;
    return instance;
}
} // namespace wifi

extern "C" bool nagi_wifi_enabled() {
    static const bool enabled = nagiDistributed();
    return enabled;
}
extern "C" NagiWifiStats nagi_wifi_stats() {
    if (!nagi_wifi_enabled()) return {-1, 0, 0};
    auto& c = wifi::client();
    std::lock_guard<std::mutex> lock(c.mutex);
    uint64_t total = 0;
    int active = 0;
    for (const auto& peer : c.peers) {
        if (!peer || !peer->channel || !peer->assigned) continue;
        total += peer->assigned;
        ++active;
    }
    const auto gpu = c.device ? c.device->gpu.reserved : 0;
    return {int((total+nagiMiB-1)/nagiMiB), active, int((gpu+nagiMiB-1)/nagiMiB)};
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
extern "C" bool nagi_wifi_compute(ggml_tensor* dst, unsigned threads) {
    try { return wifi::client().compute(dst, threads); }
    catch (...) { return false; }
}

std::string nagiWifiControl(const std::string& command) {
    using namespace wifi;
    static std::mutex control;
    static std::unique_ptr<Server> server;
    static std::map<std::string, std::string> peers;
    std::lock_guard<std::mutex> lock(control);
    try {
        if (server && server->stop) server.reset();
        require(command.size() <= 128);
        std::istringstream in(command);
        std::string op, arg, extra;
        in >> op;
        if (op != "add" && op != "start") require(!(in >> extra));
        if (op == "interfaces") {
            std::string result = "ips";
            for (const auto& ip : interfaces()) result += " " + ip.label();
            return result;
        }
        if (op == "add") {
            require((in >> arg) && !(in >> extra));
            auto ip = Endpoint::parse(arg.substr(0, arg.find('/'))).label();
            require(peers.size() < maxPeers || peers.count(ip));
            connectPeer(arg);
            auto& previous = peers[ip];
            crypto_wipe(previous.data(), previous.size());
            previous = std::move(arg);
        } else if (op == "clear") {
            for (auto& peer : peers) crypto_wipe(peer.second.data(), peer.second.size());
            peers.clear();
        }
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
            std::string mib;
            require((in >> arg >> mib) && !server);
            const auto parsed = std::from_chars(mib.data(), mib.data()+mib.size(), limit);
            require(parsed.ec == std::errc() && parsed.ptr == mib.data()+mib.size());
            const auto host = Endpoint::parse(arg);
            std::optional<Endpoint> only;
            if (in >> extra) {
                require(extra == "cpu" || extra == "auto");
                std::string allowed, rest;
                if (in >> allowed) {
                    require(!(in >> rest));
                    only = Endpoint::parse((host.tail ? "ts:" : "") + allowed);
                }
            }
            server = std::make_unique<Server>(host, limit, extra != "cpu", only);
        } else if (op == "stop") server.reset();
        else if (op == "code") return server ? server->code() : "error";
        else if (op != "status") return "error";
        if (!server) return "off";
        std::lock_guard<std::mutex> peerLock(server->peerMutex);
        const auto& peer = server->connectedIP;
        return server->host.label() + " " + std::to_string(server->limit) + " " +
            std::to_string(server->used.load()) + " " + std::to_string(server->products.load()) +
            (peer.empty() ? " 0 " : " 1 ") + std::to_string(server->threads.load()) + " " +
            std::to_string(server->gpuUsed.load()) + " " + std::to_string(server->gpuProducts.load()) +
            (server->allowGpu ? " auto " : " cpu ") + (server->only ? server->only->ip() : "-") +
            " " + (peer.empty() ? "-" : peer);
    } catch (...) { return "error"; }
}
