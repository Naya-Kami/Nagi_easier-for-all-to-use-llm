#include "channel.h"
#include "control.h"
#include "dispatch.h"
#include "device.h"
#include "info.h"
#include <ggml-cpu.h>
#include <bitset>
#include <charconv>
#include <condition_variable>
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
        case GGML_TYPE_Q6_K: case GGML_TYPE_IQ2_XXS: case GGML_TYPE_IQ2_XS:
        case GGML_TYPE_IQ3_XXS: case GGML_TYPE_IQ1_S: case GGML_TYPE_IQ4_NL:
        case GGML_TYPE_IQ3_S: case GGML_TYPE_IQ2_S: case GGML_TYPE_IQ4_XS:
        case GGML_TYPE_IQ1_M: case GGML_TYPE_TQ1_0: case GGML_TYPE_TQ2_0:
        case GGML_TYPE_MXFP4: return true;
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
    std::atomic<bool> stop{false}, computing{false};
    std::atomic<uint32_t> used{0}, products{0}, gpuUsed{0}, gpuProducts{0}, threads{0};
    const Endpoint host;
    const std::optional<Endpoint> only;
    const bool allowGpu;
    const uint32_t limit;

    std::mutex stateMutex;
    PinCode pin;
    unsigned failedPinAttempts = 0;
    Clock::time_point pinCooldownUntil{};
    bool pinRotated = false;
    SessionKey sessionKey;
    bool hasSessionKey = false;
    Clock::time_point sessionExpiresAt{};
    uint64_t controlEpoch = 0;
    bool hostConnected = false;
    std::string connectedIP;
    DeviceProfile hostProfile;

    std::mutex controlJoinMutex;
    std::shared_ptr<std::atomic<bool>> controlFlag;
    std::thread controlThread;

    std::mutex computeJoinMutex;
    std::shared_ptr<std::atomic<bool>> computeFlag;
    std::thread computeThread;

    struct HandshakeSlot {
        std::thread thread;
        std::atomic<bool> done{false};
    };
    static constexpr size_t maxHandshakes = 4;
    std::mutex handshakeMutex;
    std::vector<std::unique_ptr<HandshakeSlot>> handshakes;

    Stream listener;
    std::thread acceptThread;
    std::thread discoveryThread;

    Server(const Endpoint& bindTo, uint32_t mib, bool accelerate, const std::optional<Endpoint>& allowed)
        : host(assignedAddress(bindTo)), only(allowed), allowGpu(accelerate), limit(mib),
          listener(socket(host.family(), SOCK_STREAM, 0)) {
        require(limit >= 32 && limit <= 16384);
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
        require(listen(listener.fd, 4) == 0);
        generatePin(pin);
        acceptThread = std::thread([this] { run(); });
        if (!host.tail && host.family() == AF_INET) {
            discoveryThread = std::thread([this] { runDiscovery(); });
        }
    }

    ~Server() {
        stop = true;
        if (acceptThread.joinable()) acceptThread.join();
        if (discoveryThread.joinable()) discoveryThread.join();
        {
            std::vector<std::unique_ptr<HandshakeSlot>> pending;
            {
                std::lock_guard<std::mutex> hlock(handshakeMutex);
                pending = std::move(handshakes);
            }
            for (auto& slot : pending) {
                if (slot && slot->thread.joinable()) slot->thread.join();
            }
        }
        stopControlThread();
        stopComputeThread();
        std::lock_guard<std::mutex> lock(stateMutex);
        crypto_wipe(pin.digits.data(), pin.digits.size());
        crypto_wipe(sessionKey.bytes.data(), sessionKey.bytes.size());
        hasSessionKey = false;
        sessionExpiresAt = {};
    }

    void expireSessionIfNeededLocked() {
        if (hasSessionKey && !hostConnected && sessionExpiresAt != Clock::time_point{} &&
            Clock::now() >= sessionExpiresAt) {
            crypto_wipe(sessionKey.bytes.data(), sessionKey.bytes.size());
            hasSessionKey = false;
            sessionExpiresAt = {};
        }
    }

    void reapHandshakes() {
        std::vector<std::unique_ptr<HandshakeSlot>> finished;
        {
            std::lock_guard<std::mutex> hlock(handshakeMutex);
            for (auto it = handshakes.begin(); it != handshakes.end();) {
                if ((*it)->done.load()) {
                    finished.push_back(std::move(*it));
                    it = handshakes.erase(it);
                } else {
                    ++it;
                }
            }
        }
        for (auto& slot : finished) {
            if (slot->thread.joinable()) slot->thread.join();
        }
    }

    void stopControlThread() {
        std::lock_guard<std::mutex> j(controlJoinMutex);
        if (controlFlag) controlFlag->store(true);
        if (controlThread.joinable()) controlThread.join();
        controlFlag.reset();
    }

    void stopComputeThread() {
        std::lock_guard<std::mutex> j(computeJoinMutex);
        if (computeFlag) computeFlag->store(true);
        if (computeThread.joinable()) computeThread.join();
        computeFlag.reset();
    }

    void launchControl(std::unique_ptr<Channel> c, uint64_t myEpoch) {
        std::lock_guard<std::mutex> j(controlJoinMutex);
        if (controlFlag) controlFlag->store(true);
        if (controlThread.joinable()) controlThread.join();
        if (stop) return;
        auto flag = std::make_shared<std::atomic<bool>>(false);
        controlFlag = flag;
        c->stop = flag.get();
        controlThread = std::thread([this, c = std::move(c), flag, myEpoch]() mutable {
            serveControl(*c, myEpoch);
        });
    }

    void launchCompute(std::unique_ptr<Channel> c) {
        std::lock_guard<std::mutex> j(computeJoinMutex);
        if (computeFlag) computeFlag->store(true);
        if (computeThread.joinable()) computeThread.join();
        if (stop) return;
        auto flag = std::make_shared<std::atomic<bool>>(false);
        computeFlag = flag;
        c->stop = flag.get();
        computeThread = std::thread([this, c = std::move(c), flag]() mutable {
            serveCompute(*c, *flag);
        });
    }

    std::string code() {
        std::lock_guard<std::mutex> lock(stateMutex);
        return host.label() + "/" + pin.str();
    }

    std::string regenPin() {
        std::lock_guard<std::mutex> lock(stateMutex);
        generatePin(pin);
        failedPinAttempts = 0;
        pinCooldownUntil = {};
        pinRotated = false;
        return host.label() + "/" + pin.str();
    }

    void kick() {
        {
            std::lock_guard<std::mutex> lock(stateMutex);
            crypto_wipe(sessionKey.bytes.data(), sessionKey.bytes.size());
            hasSessionKey = false;
            sessionExpiresAt = {};
            hostConnected = false;
            connectedIP.clear();
            hostProfile = {};
            ++controlEpoch;
        }
        stopControlThread();
        stopComputeThread();
    }

    std::string statusJson() {
        bool conn = false, rot = false;
        std::string ip;
        DeviceProfile peer;
        {
            std::lock_guard<std::mutex> lock(stateMutex);
            expireSessionIfNeededLocked();
            conn = hostConnected;
            rot = pinRotated;
            ip = connectedIP;
            peer = hostProfile;
        }
        std::string out = "{\"active\":true";
        out += ",\"host\":\"" + jsonEscape(host.label(), 64) + "\"";
        out += ",\"limit\":" + std::to_string(limit);
        out += ",\"used\":" + std::to_string(used.load());
        out += ",\"products\":" + std::to_string(products.load());
        out += ",\"gpuUsed\":" + std::to_string(gpuUsed.load());
        out += ",\"gpuProducts\":" + std::to_string(gpuProducts.load());
        out += ",\"threads\":" + std::to_string(threads.load());
        out += std::string(",\"compute\":\"") + (allowGpu ? "auto" : "cpu") + "\"";
        out += ",\"allowed\":\"" + jsonEscape(only ? only->ip() : "", 64) + "\"";
        out += std::string(",\"pinRotated\":") + (rot ? "true" : "false");
        out += std::string(",\"connected\":") + (conn ? "true" : "false");
        out += std::string(",\"computing\":") + (computing.load() ? "true" : "false");
        out += ",\"peerIp\":\"" + jsonEscape(ip, 64) + "\"";
        out += ",\"peer\":" + (conn ? peer.toJson() : "null");
        out += "}";
        return out;
    }

    void abortComputeFromControl() {
        std::lock_guard<std::mutex> j(computeJoinMutex);
        if (computeFlag) computeFlag->store(true);
    }

    void serveControl(Channel& c, uint64_t myEpoch) {
        try {
            uint8_t tag = 0;
            std::string payload;
            while (!stop && (!c.stop || !c.stop->load())) {
                c.readFrame(tag, payload, 15);
                if (tag == framePing) {
                    const uint32_t hostAvail = jsonU32(payload, "ramAvail");
                    {
                        std::lock_guard<std::mutex> lock(stateMutex);
                        if (controlEpoch == myEpoch && hostAvail > 0)
                            hostProfile.ramAvail = hostAvail;
                    }
                    const auto liveAvail = uint32_t(std::min<uint64_t>(nagiLiveAvailableMiB().value_or(0), UINT32_MAX));
                    std::string pong = "{";
                    pong += "\"ramAvail\":" + std::to_string(liveAvail);
                    pong += ",\"used\":" + std::to_string(used.load());
                    pong += ",\"limit\":" + std::to_string(limit);
                    pong += ",\"gpuUsed\":" + std::to_string(gpuUsed.load());
                    pong += ",\"products\":" + std::to_string(products.load());
                    pong += ",\"gpuProducts\":" + std::to_string(gpuProducts.load());
                    pong += ",\"threads\":" + std::to_string(threads.load());
                    pong += std::string(",\"computing\":") + (computing.load() ? "1" : "0");
                    pong += std::string(",\"compute\":\"") + (allowGpu ? "auto" : "cpu") + "\"";
                    pong += "}";
                    c.writeFrame(framePong, pong);
                } else if (tag == frameBye) {
                    bool mine = false;
                    {
                        std::lock_guard<std::mutex> lock(stateMutex);
                        if (controlEpoch == myEpoch) {
                            crypto_wipe(sessionKey.bytes.data(), sessionKey.bytes.size());
                            hasSessionKey = false;
                            sessionExpiresAt = {};
                            hostConnected = false;
                            connectedIP.clear();
                            hostProfile = {};
                            mine = true;
                        }
                    }
                    if (mine) abortComputeFromControl();
                    break;
                }
            }
        } catch (...) {
            // Connection dropped, cancelled, or timed out.
        }
        bool mine = false;
        {
            std::lock_guard<std::mutex> lock(stateMutex);
            if (controlEpoch == myEpoch) {
                hostConnected = false;
                connectedIP.clear();
                hostProfile = {};
                // Keep sessionKey alive briefly for automatic PeerSession reconnect,
                // then wipe it once the grace window elapses.
                if (hasSessionKey) sessionExpiresAt = Clock::now() + seconds(60);
                mine = true;
            }
        }
        // Release compute RAM/VRAM/mlock promptly instead of waiting up to 120s.
        if (mine) abortComputeFromControl();
    }

    void serveCompute(Channel& c, const std::atomic<bool>& flag) {
        struct Guard {
            Server& s;
            explicit Guard(Server& server) : s(server) { s.computing = true; }
            ~Guard() {
                s.computing = false;
                s.used = 0;
                s.gpuUsed = 0;
            }
        } guard(*this);
        try {
            std::unique_ptr<Device> device;
            std::map<uint32_t, std::unique_ptr<Matrix>> cache;
            const uint64_t budget = limit*nagiMiB;
            uint64_t total = 0;
            auto updateUsage = [&] {
                used = uint32_t((total+nagiMiB-1)/nagiMiB);
                gpuUsed = uint32_t((device->gpu.reserved+nagiMiB-1)/nagiMiB);
            };
            while (!stop && !flag.load()) {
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
                                                 reply.data()+headerFloats, r[3], r[4], &flag);
                const auto elapsed = micros(start);
                if (ok) {
                    ++products;
                    if (matrix.part.gpu) ++gpuProducts;
                } else {
                    require(!stop && !flag.load() && matrix.part.gpu && !device->gpuRate);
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
        } catch (...) {
            // Invalid authentication, cancellation, OOM and disconnects
            // release the entire per-connection cache cleanly.
        }
    }

    void runDiscovery() {
        Socket fd = socket(AF_INET, SOCK_DGRAM, 0);
        if (fd == invalid) return;
        struct Guard { Socket fd; ~Guard() { closeSocket(fd); } } guard{fd};
        int one = 1;
        setsockopt(fd, SOL_SOCKET, SO_REUSEADDR, reinterpret_cast<const char*>(&one), sizeof(one));
        setNonBlockingUdp(fd);
        sockaddr_in bindAddr{};
        bindAddr.sin_family = AF_INET;
        bindAddr.sin_port = htons(discoveryPort);
#ifdef NAGI_WIFI_TEST
        bindAddr.sin_addr = host.ipv4();
#else
        bindAddr.sin_addr.s_addr = htonl(INADDR_ANY);
#endif
        if (bind(fd, reinterpret_cast<const sockaddr*>(&bindAddr), sizeof(bindAddr)) != 0) return;

        char buf[128];
        while (!stop) {
#ifdef _WIN32
            WSAPOLLFD pfd = {fd, POLLRDNORM, 0};
            int ready = WSAPoll(&pfd, 1, 200);
#else
            pollfd pfd = {fd, POLLIN, 0};
            int ready = poll(&pfd, 1, 200);
#endif
            if (ready <= 0) continue;
            sockaddr_storage from{};
            socklen_t fromLen = sizeof(from);
            int n = recvfrom(fd, buf, sizeof(buf), 0, reinterpret_cast<sockaddr*>(&from), &fromLen);
            if (n != 12 || from.ss_family != AF_INET) continue;
            if (std::memcmp(buf, "NAGI_DISC_Q4", 12) != 0) continue;
            Endpoint sender;
            std::memcpy(sender.addr(), &from, sizeof(sockaddr_in));
            sender.setPort(port);
            if (!sender.allowed()) continue;
            if (only && !only->sameIP(sender)) continue;
            const auto prof = currentProfile("provider", allowGpu ? "auto" : "cpu", limit);
            std::string reply = "NAGI_DISC_A4{\"name\":\"" + jsonEscape(prof.name, 96) +
                                "\",\"os\":\"" + jsonEscape(prof.os, 48) + "\"}";
            sendto(fd, reply.data(), int(reply.size()), 0, reinterpret_cast<const sockaddr*>(&from), fromLen);
        }
    }

    void handleIncoming(std::unique_ptr<Channel> c, Endpoint peer) {
        try {
            uint8_t mode = 0;
            c->transfer(false, &mode, 1, Clock::now() + seconds(2));

            if (mode == modePairControl) {
                PinCode pinCopy;
                {
                    std::lock_guard<std::mutex> lock(stateMutex);
                    if (Clock::now() < pinCooldownUntil) return;
                    pinCopy = pin;
                }
                try {
                    c->handshakePin(pinCopy, true);
                } catch (const WifiError& e) {
                    if (e.code != "version" && e.code != "route" && e.code != "pre_pin_net") {
                        std::lock_guard<std::mutex> lock(stateMutex);
                        ++failedPinAttempts;
                        pinCooldownUntil = Clock::now() + milliseconds(500 * failedPinAttempts);
                        if (failedPinAttempts >= 5) {
                            generatePin(pin);
                            pinRotated = true;
                            failedPinAttempts = 0;
                        }
                    }
                    return;
                }
                SessionKey fresh;
                randomBytes(fresh.bytes.data(), fresh.bytes.size());
                c->write(fresh.bytes.data(), fresh.bytes.size());

                uint8_t tag = 0;
                std::string payload;
                c->readFrame(tag, payload, 5);
                if (tag != frameInfo) return;
                DeviceProfile hostProf = DeviceProfile::fromJson(payload);
                const auto myProf = currentProfile("provider", allowGpu ? "auto" : "cpu", limit);
                c->writeFrame(frameInfo, myProf.toJson());

                stopControlThread();
                stopComputeThread();
                uint64_t myEpoch = 0;
                {
                    std::lock_guard<std::mutex> lock(stateMutex);
                    if (stop) return;
                    sessionKey = fresh;
                    hasSessionKey = true;
                    sessionExpiresAt = {};
                    myEpoch = ++controlEpoch;
                    hostConnected = true;
                    connectedIP = peer.ip();
                    hostProfile = std::move(hostProf);
                    failedPinAttempts = 0;
                    pinCooldownUntil = {};
                    pinRotated = false;
                }
                launchControl(std::move(c), myEpoch);
            } else if (mode == modeControlReconnect) {
                SessionKey keyCopy;
                {
                    std::lock_guard<std::mutex> lock(stateMutex);
                    expireSessionIfNeededLocked();
                    if (!hasSessionKey) return;
                    keyCopy = sessionKey;
                }
                c->handshakeSession(keyCopy, true);
                uint8_t tag = 0;
                std::string payload;
                c->readFrame(tag, payload, 5);
                if (tag != frameInfo) return;
                DeviceProfile hostProf = DeviceProfile::fromJson(payload);
                const auto myProf = currentProfile("provider", allowGpu ? "auto" : "cpu", limit);
                c->writeFrame(frameInfo, myProf.toJson());

                stopControlThread();
                uint64_t myEpoch = 0;
                {
                    std::lock_guard<std::mutex> lock(stateMutex);
                    expireSessionIfNeededLocked();
                    if (stop || !hasSessionKey) return;
                    if (crypto_verify32(sessionKey.bytes.data(), keyCopy.bytes.data()) != 0) return;
                    sessionExpiresAt = {};
                    myEpoch = ++controlEpoch;
                    hostConnected = true;
                    connectedIP = peer.ip();
                    hostProfile = std::move(hostProf);
                }
                launchControl(std::move(c), myEpoch);
            } else if (mode == modeCompute) {
                SessionKey keyCopy;
                {
                    std::lock_guard<std::mutex> lock(stateMutex);
                    expireSessionIfNeededLocked();
                    if (!hasSessionKey) return;
                    keyCopy = sessionKey;
                }
                c->handshakeSession(keyCopy, true);
                {
                    std::lock_guard<std::mutex> lock(stateMutex);
                    expireSessionIfNeededLocked();
                    if (stop || !hasSessionKey) return;
                    if (crypto_verify32(sessionKey.bytes.data(), keyCopy.bytes.data()) != 0) return;
                }
                launchCompute(std::move(c));
            }
        } catch (...) {
            // Reject invalid or dropped incoming connections.
        }
    }

    void run() {
        auto nextCheck = Clock::now()+seconds(1);
        while (!stop) {
            reapHandshakes();
            if (Clock::now() >= nextCheck) {
                {
                    std::lock_guard<std::mutex> lock(stateMutex);
                    expireSessionIfNeededLocked();
                }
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
                if (peer.family() != host.family() || !peer.allowed() || (only && !only->sameIP(peer)))
                    continue;
                incoming.remote = peer;
                incoming.sourceIndex = host.interfaceIndex;
                incoming.checkRoute();
                auto c = std::make_unique<Channel>(std::move(incoming));
                reapHandshakes();
                std::lock_guard<std::mutex> hlock(handshakeMutex);
                if (stop || handshakes.size() >= maxHandshakes) continue;
                auto slot = std::make_unique<HandshakeSlot>();
                auto* rawSlot = slot.get();
                slot->thread = std::thread([this, c = std::move(c), peer, rawSlot]() mutable {
                    handleIncoming(std::move(c), peer);
                    rawSlot->done.store(true);
                });
                handshakes.push_back(std::move(slot));
            } catch (...) {
                // Reject invalid or dropped incoming connections and keep listening.
            }
        }
        listener.close();
    }
};

// Each slice owns a disjoint output interval in every column. Slot numbers
// are local to one peer and never contain addresses or file offsets.
struct Slice {
    uint32_t first = 0, rows = 0, peer = maxPeers, slot = maxSlots;
    uint32_t cpuRows = 0;
    bool done = false, discarded = false;
};
struct Operation {
    Request request;
    size_t stride;
    const uint8_t* weights;
    const float* x;
    float* y;
    uint64_t values;
    bool lowRam = false;
    bool fileBacked = false;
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
    std::string code;
    std::unique_ptr<Channel> channel;
    std::bitset<maxSlots> slots{};
    uint64_t assigned = 0;
    uint64_t rejectedSize = maxWeight+1;
    Candidate node;
    Clock::time_point nextRefresh{};

    ~Peer() {
        crypto_wipe(code.data(), code.size());
    }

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
        assigned -= std::min<uint64_t>(assigned, uint64_t(slice.rows)*stride);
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
            const size_t sent = sizeof(float)*k*r[4];
            const size_t received = sizeof(Report)+sizeof(float)*rows*r[4];
            if (first) {
                c.write(r.data(), sizeof(r));
                Offer offer;
                c.read(offer.data(), sizeof(offer), 15);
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
                c.write(op.x+col*k, sent);
            } else {
                c.writePair(r.data(), sizeof(r), op.x+col*k, sent);
            }
            c.read(reply.data(), received, 30);
            Report report;
            std::memcpy(&report, reply.data(), sizeof(report));
            node.capacity = capacityFrom(report);
            if (report.retryCpu) {
                require(report.retryCpu == 1 && !report.gpuRate && slice.cpuRows < rows);
                if (!upload) {
                    slots.reset(slice.slot);
                    assigned -= std::min<uint64_t>(assigned, uint64_t(bytes));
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
            if (op.lowRam && op.fileBacked) {
                discard(op.at(slice.first), bytes);
                slice.discarded = true;
            }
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
    std::string activeComputeMode;
    std::string activePeers;
    std::map<Identity, Plan> placed;
    std::array<std::unique_ptr<Peer>, maxPeers> peers;
    unsigned peerCount = 0;
    Clock::time_point nextMove{};
    Clock::time_point nextReconnect{};

    ~Client() {
        crypto_wipe(activePeers.data(), activePeers.size());
    }

    void resetPeers() {
        placed.clear();
        for (auto& peer : peers) peer.reset();
        peerCount = 0;
        nextMove = {};
        nextReconnect = {};
        crypto_wipe(activePeers.data(), activePeers.size());
        activePeers.clear();
    }

    void ensureConnected(unsigned threads) {
        const char* mode = nagiComputeMode();
        if (!device || activeComputeMode != mode) {
            placed.clear();
            activeComputeMode = mode;
            device = std::make_unique<Device>(mode, true, threads);
        }
        const std::string& wanted = nagiWifiPeers();
        if (activePeers != wanted) {
            resetPeers();
            activePeers = wanted;
            struct Connect {
                Peer* peer = nullptr;
                bool operator()() {
                    try {
                        peer->channel = connectSession(peer->code, modeCompute);
                        peer->query(true);
                        return true;
                    } catch (...) { peer->channel.reset(); return false; }
                }
            };
            std::array<Connect, maxPeers> jobs;
            std::array<Lane::Ticket, maxPeers> pending;
            std::string_view codes(activePeers);
            for (unsigned i = 0; i < maxPeers && !codes.empty(); ++i) {
                const auto end = codes.find(' ');
                peers[i] = std::make_unique<Peer>();
                peers[i]->code = std::string(codes.substr(0, end));
                codes.remove_prefix(end == codes.npos ? codes.size() : end+1);
                jobs[i].peer = peers[i].get();
                peers[i]->lane.submit(pending[i], jobs[i]);
                peerCount = i+1;
            }
            // Start the cooldown after the slowest dial finishes. Otherwise
            // a timeout longer than the interval blocks the very next matrix.
            for (auto& ticket : pending) ticket.wait();
            nextReconnect = Clock::now() + seconds(3);
            return;
        }
        if (Clock::now() < nextReconnect) return;
        bool anyDropped = false;
        for (unsigned i = 0; i < peerCount; ++i)
            if (peers[i] && !peers[i]->channel) anyDropped = true;
        if (!anyDropped) return;
        struct Reconnect {
            Peer* peer = nullptr;
            bool operator()() {
                try {
                    auto ch = connectSession(peer->code, modeCompute);
                    peer->slots.reset();
                    peer->assigned = 0;
                    peer->channel = std::move(ch);
                    peer->query(true);
                    return true;
                } catch (...) { peer->channel.reset(); return false; }
            }
        };
        std::array<Reconnect, maxPeers> jobs;
        std::array<Lane::Ticket, maxPeers> pending;
        std::array<bool, maxPeers> tried{};
        for (unsigned i = 0; i < peerCount; ++i) {
            if (!peers[i] || peers[i]->channel) continue;
            tried[i] = true;
            jobs[i].peer = peers[i].get();
            peers[i]->lane.submit(pending[i], jobs[i]);
        }
        for (unsigned i = 0; i < peerCount; ++i) {
            if (!tried[i]) continue;
            pending[i].wait();
            for (auto& kv : placed)
                for (auto& s : kv.second.slices)
                    if (s.peer == i && s.slot != maxSlots) s.slot = maxSlots;
        }
        nextReconnect = Clock::now() + seconds(3);
    }

    void release(uint32_t id) {
        std::array<bool, maxPeers> notify{};
        auto it = placed.lower_bound(Identity{id, 0, 0, 0, 0});
        while (it != placed.end() && std::get<0>(it->first) == id) {
            const auto& plan = it->second;
            for (const auto& s : plan.slices) {
                if (s.slot == maxSlots || s.peer >= peerCount || !peers[s.peer]) continue;
                auto& peer = *peers[s.peer];
                peer.slots.reset(s.slot);
                peer.assigned -= std::min<uint64_t>(peer.assigned, uint64_t(s.rows)*plan.stride);
                notify[s.peer] = true;
            }
            it = placed.erase(it);
        }
        const auto request = releaseMapping(id);
        for (unsigned i = 0; i < peerCount; ++i) {
            if (!peers[i]) continue;
            auto& peer = *peers[i];
            if (!notify[i] || !peer.channel) continue;
            try {
                peer.channel->write(request.data(), sizeof(request));
                peer.nextRefresh = {};
            } catch (...) {
                peer.channel.reset();
                nextReconnect = Clock::now() + seconds(3);
            }
        }
        if (mappings.empty()) nextMove = {};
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
        device->prepare(plan.local, r[4], cached ? device->capacity(16384*nagiMiB, true) : nodes[0].capacity);
        if (plan.local.gpu) {
            const auto gpuStart = first+plan.local.cpuRows();
            const auto size = (op.pitch()-gpuStart)*op.stride;
            try {
                plan.local.gpu->write(op.at(gpuStart), 0, size);
                if (op.fileBacked) discard(op.at(gpuStart), size);
            } catch (...) { plan.local.gpu.reset(); }
        }
    }

    bool execute(const Operation& op, Plan& plan) {
        const auto n = op.request[4];
        if (plan.count && !op.lowRam && n <= 8) {
            bool allCachedAndResident = true;
            double worstRemoteUs = 0;
            for (unsigned j = 0; j < plan.count; ++j) {
                const auto& s = plan.slices[j];
                if (s.slot == maxSlots || s.discarded || s.peer >= peerCount ||
                    !peers[s.peer] || !peers[s.peer]->channel) {
                    allCachedAndResident = false;
                    break;
                }
                const auto& node = peers[s.peer]->node;
                if (node.link.bandwidth <= 0 || node.capacity.rate() <= 0) {
                    allCachedAndResident = false;
                    break;
                }
                const uint32_t remoteGpuRows = s.rows > s.cpuRows ? s.rows - s.cpuRows : 0;
                const double remoteComputeUs = splitComputeUs(
                    op.request[2], s.cpuRows, remoteGpuRows, n, node.capacity.cpu, node.capacity.gpu);
                const double remoteUs = node.link.latency +
                    4. * n * (op.request[2] + s.rows) / node.link.bandwidth +
                    remoteComputeUs;
                worstRemoteUs = std::max(worstRemoteUs, remoteUs);
            }
            if (allCachedAndResident) {
                const auto localCap = device->capacity();
                const uint32_t localGpuRows = plan.local.gpu ? uint32_t(plan.local.gpu->tensor->ne[1]) : 0;
                const uint32_t localCpuRows = op.pitch() > localGpuRows ? op.pitch() - localGpuRows : 0;
                const double localUs = splitComputeUs(
                    op.request[2], localCpuRows, localGpuRows, n, localCap.cpu, localCap.gpu);
                if (fasterLocalOnlyTime(n, localUs, worstRemoteUs)) {
                    Part fullLocal{plan.local.type, plan.local.k, op.pitch(), std::move(plan.local.gpu)};
                    const bool localOk = device->multiply(fullLocal, op.weights, op.x, op.y, op.pitch(), n);
                    plan.local.gpu = std::move(fullLocal.gpu);
                    return localOk;
                }
            }
        }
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
        bool ok = device->multiply(plan.local, op.at(first), op.x, op.y+first, op.pitch(), n);
        for (auto& ticket : pending) ok &= ticket.wait();
        if (!ok) return false;
        auto scheduleReconnect = [&] {
            const auto now = Clock::now();
            if (now >= nextReconnect) nextReconnect = now + seconds(3);
        };
        for (unsigned j = 0; j < plan.count; ++j) {
            auto& s = plan.slices[j];
            if (s.done) continue;
            // Recompute only an incomplete interval, including any columns
            // received before failure. Successes in other intervals stay valid.
            const auto lost = s.peer;
            if (lost < peerCount && peers[lost] && !peers[lost]->channel) scheduleReconnect();
            if (s.slot != maxSlots) peers[lost]->forget(s, op.stride, op.request[5]);
            s.slot = maxSlots;
            s.peer = maxPeers;
            for (unsigned i = 0; i < peerCount; ++i) {
                if (i == lost || !peers[i]) continue;
                const bool hadChannel = peers[i]->channel != nullptr;
                if (peers[i]->compute(op, s)) {
                    s.peer = i;
                    break;
                }
                if (hadChannel && !peers[i]->channel) scheduleReconnect();
            }
            if (s.peer == maxPeers &&
                !device->cpu.multiply(plan.local.type, plan.local.k, s.rows, n, op.at(s.first),
                                      op.x, op.y+s.first, op.pitch())) return false;
        }
        return true;
    }

    struct MappedWeight {
        uint32_t id;
        uintptr_t ptr;
        bool fileBacked;
    };

    // Identify an immutable mmap-backed weight matrix, including a one-step
    // type cast (ggml_cast, e.g. FP8 -> BF16 in stable-diffusion.cpp) from an
    // immutable mapped weight of the same 2D shape. Keying placement by the
    // source mapping keeps cache slots stable across reused compute buffers,
    // while fileBacked stays false for cast buffers so discard() never zeroes
    // anonymous compute memory.
    std::optional<MappedWeight> mappedWeight(const ggml_tensor* a) const {
        auto lookup = [&](const ggml_tensor* t, size_t size, bool fileBacked) -> std::optional<MappedWeight> {
            const auto ptr = reinterpret_cast<uintptr_t>(t->data);
            auto it = mappings.upper_bound(ptr);
            if (it == mappings.begin()) return std::nullopt;
            --it;
            if (ptr >= it->second.end || size > it->second.end - ptr) return std::nullopt;
            return MappedWeight{it->second.id, ptr, fileBacked};
        };
        if (auto found = lookup(a, ggml_nbytes(a), true)) return found;
        if (a->op == GGML_OP_CPY && a->src[0] && a->src[1] == a && !a->src[2] && !a->src[3]) {
            const auto* src = a->src[0];
            if (ggml_is_matrix(src) && ggml_is_contiguous(src) &&
                src->ne[0] == a->ne[0] && src->ne[1] == a->ne[1]) {
                return lookup(src, ggml_nbytes(src), false);
            }
        }
        return std::nullopt;
    }

    bool compute(ggml_tensor* dst, unsigned threads) {
        auto a = dst->src[0], b = dst->src[1];
        // The wire operation is a plain product. Preserve explicit precision
        // requirements and either operand's scale in the original engine.
        // Contiguous 3D/4D activations against a 2D weight matrix (such as CFG
        // and multi-batch diffusion steps) are identical in memory to a 2D
        // matrix of width ne[1] * ne[2] * ne[3].
        if (dst->src[2] || dst->src[3] || ggml_prec_get_acc(dst) != GGML_PREC_UNDEFINED ||
            ggml_prec_get_src(dst, 1) != GGML_PREC_UNDEFINED ||
            dst->type != GGML_TYPE_F32 || b->type != GGML_TYPE_F32 ||
            !ggml_is_matrix(a) ||
            !ggml_is_contiguous(a) || !ggml_is_contiguous(b) || !ggml_is_contiguous(dst) ||
            b->ne[1] < 1 || b->ne[2] < 1 || b->ne[3] < 1 ||
            a->ne[0] != b->ne[0] || a->ne[1] != dst->ne[0] ||
            b->ne[1] != dst->ne[1] || b->ne[2] != dst->ne[2] || b->ne[3] != dst->ne[3] ||
            a->ne[0] > 65536 || a->ne[1] > 262144) return false;
        if (uint64_t(b->ne[1]) > 131072 / uint64_t(b->ne[2]) ||
            uint64_t(b->ne[1]) * uint64_t(b->ne[2]) > 131072 / uint64_t(b->ne[3])) return false;
        const uint32_t cols = uint32_t(uint64_t(b->ne[1]) * uint64_t(b->ne[2]) * uint64_t(b->ne[3]));
        if (cols < 1 || cols > 131072) return false;
        Request r{0, uint32_t(a->type), uint32_t(a->ne[0]), uint32_t(a->ne[1]), 1, 0};
        const auto bytes = weightBytes(r, true);
        if (bytes < 256ull*1024 || bytes != ggml_nbytes(a) ||
            uint64_t(std::max(r[2], r[3]))*cols > SIZE_MAX/sizeof(float)) return false;
        std::lock_guard<std::mutex> lock(mutex);
        const auto mapped = mappedWeight(a);
        if (!mapped) return false;
        r[4] = cols;
        r[5] = mapped->id;
        ensureConnected(threads);
        device->refresh();

        const bool lowRam = device->low || device->ram < (1024ull << 20);
        Operation op{r, ggml_row_size(a->type, r[2]), static_cast<const uint8_t*>(a->data),
                     static_cast<const float*>(b->data), static_cast<float*>(dst->data),
                     batchValues(device->ram), lowRam, mapped->fileBacked};
        Identity id{mapped->id, mapped->ptr, r[1], r[2], r[3]};
        auto found = placed.find(id);
        if (found == placed.end()) {
            Plan plan;
            distribute(op, plan, false);
            if (!plan.count && !plan.local.gpu) return false;
            found = placed.emplace(id, std::move(plan)).first;
        } else distribute(op, found->second, true);
        if (!found->second.local.gpu && (!found->second.count || std::none_of(peers.begin(), peers.end(),
            [](const auto& peer) { return peer && peer->channel; }))) return false;
        return execute(op, found->second);
    }
};

static Client& client() {
    static Client instance;
    return instance;
}
} // namespace wifi

extern "C" bool nagi_wifi_enabled() {
    return nagiDistributed();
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
    const auto end = start + size;
    try {
        auto& c = wifi::client();
        std::lock_guard<std::mutex> lock(c.mutex);
        std::vector<uint32_t> released;
        auto mark = [&](uint32_t id) {
            if (id && std::find(released.begin(), released.end(), id) == released.end())
                released.push_back(id);
        };
        auto it = c.mappings.upper_bound(start);
        if (it != c.mappings.begin()) --it;
        while (it != c.mappings.end() && it->first < end) {
            auto range = it->second;
            if (range.end <= start) {
                ++it;
                continue;
            }
            mark(range.id);
            if (it->first < start) {
                it->second.end = start;
                ++it;
            } else {
                it = c.mappings.erase(it);
            }
            if (range.end > end) {
                try { c.mappings.emplace(end, range); } catch (...) {}
                break;
            }
        }
        for (const auto id : released) c.release(id);
        if (c.serial != UINT32_MAX) {
            const uint32_t nextId = c.serial + 1;
            if (c.mappings.emplace(start, wifi::Mapping{owner, end, nextId}).second) {
                c.serial = nextId;
            }
        }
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
    std::vector<uint32_t> released;
    auto mark = [&](uint32_t id) {
        if (id && std::find(released.begin(), released.end(), id) == released.end())
            released.push_back(id);
    };
    while (it != c.mappings.end() && it->first < last) {
        auto range = it->second;
        if (range.owner != owner || range.end <= first) {
            ++it;
            continue;
        }
        mark(range.id);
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
    for (uint32_t id : released) c.release(id);
}
extern "C" void nagi_wifi_unmap(const void* owner) {
    if (!nagi_wifi_enabled()) return;
    auto& c = wifi::client();
    std::lock_guard<std::mutex> lock(c.mutex);
    std::vector<uint32_t> released;
    for (auto it = c.mappings.begin(); it != c.mappings.end();) {
        if (it->second.owner == owner) {
            const uint32_t id = it->second.id;
            if (id && std::find(released.begin(), released.end(), id) == released.end())
                released.push_back(id);
            it = c.mappings.erase(it);
        } else ++it;
    }
    for (uint32_t id : released) c.release(id);
}
extern "C" bool nagi_wifi_compute(ggml_tensor* dst, unsigned threads) {
    try { return wifi::client().compute(dst, threads); }
    catch (...) { return false; }
}

namespace wifi {
struct PeerSession {
    const Endpoint endpoint;
    SessionKey key;
    std::atomic<bool> stopping{false};
    std::atomic<bool> sendBye{false};

    std::mutex mutex;
    std::string state = "connected";
    uint32_t rttMs = 0;
    bool computing = false;
    uint32_t used = 0, limit = 0, gpuUsed = 0, products = 0, gpuProducts = 0, threads = 0;
    std::string compute;
    DeviceProfile info;

    std::mutex waitMutex;
    std::condition_variable cv;
    std::thread thread;

    PeerSession(const Endpoint& ep, const SessionKey& k, DeviceProfile prof, std::unique_ptr<Channel> c)
        : endpoint(ep), info(std::move(prof)) {
        std::memcpy(key.bytes.data(), k.bytes.data(), k.bytes.size());
        limit = info.limit;
        compute = info.compute;
        threads = info.threads;
        if (c) {
            c->stop = &stopping;
            doPing(*c);
            thread = std::thread([this, c = std::move(c)]() mutable { run(std::move(c)); });
        }
    }

    ~PeerSession() {
        stop(false);
        crypto_wipe(key.bytes.data(), key.bytes.size());
    }

    void stop(bool graceful) {
        sendBye = graceful;
        {
            std::lock_guard<std::mutex> lock(waitMutex);
            stopping = true;
        }
        cv.notify_all();
        if (thread.joinable()) thread.join();
    }

    void doPing(Channel& c) {
        const auto liveAvail = uint32_t(std::min<uint64_t>(nagiLiveAvailableMiB().value_or(0), UINT32_MAX));
        const std::string pingPayload = "{\"ramAvail\":" + std::to_string(liveAvail) + "}";
        const auto start = Clock::now();
        c.writeFrame(framePing, pingPayload);
        uint8_t tag = 0;
        std::string pong;
        c.readFrame(tag, pong, 10);
        require(tag == framePong);
        const auto elapsedMs = uint32_t(std::max<int64_t>(0, duration_cast<milliseconds>(Clock::now() - start).count()));
        const uint32_t pAvail = jsonU32(pong, "ramAvail");
        const uint32_t pUsed = jsonU32(pong, "used");
        const uint32_t pLimit = jsonU32(pong, "limit");
        const uint32_t pGpuUsed = jsonU32(pong, "gpuUsed");
        const uint32_t pProducts = jsonU32(pong, "products");
        const uint32_t pGpuProducts = jsonU32(pong, "gpuProducts");
        const uint32_t pThreads = jsonU32(pong, "threads");
        const bool pComputing = jsonU32(pong, "computing") != 0;
        const std::string pCompute = jsonString(pong, "compute", 16);
        std::lock_guard<std::mutex> lock(mutex);
        rttMs = elapsedMs;
        if (pAvail > 0) info.ramAvail = pAvail;
        used = pUsed;
        if (pLimit > 0) {
            limit = pLimit;
            info.limit = pLimit;
        }
        gpuUsed = pGpuUsed;
        products = pProducts;
        gpuProducts = pGpuProducts;
        if (pThreads > 0) {
            threads = pThreads;
            info.threads = pThreads;
        }
        computing = pComputing;
        if (!pCompute.empty()) {
            compute = pCompute;
            info.compute = pCompute;
        }
        state = "connected";
    }

    void run(std::unique_ptr<Channel> c) {
        auto tryBye = [&] {
            if (!c || !sendBye.load()) return;
            try {
                c->stop = nullptr;
                if (c->ready(true, 50)) c->writeFrame(frameBye, "");
            } catch (...) {}
        };
        while (!stopping) {
            {
                std::unique_lock<std::mutex> lock(waitMutex);
                cv.wait_for(lock, seconds(2), [&] { return stopping.load(); });
            }
            if (stopping) {
                tryBye();
                return;
            }
            try {
                doPing(*c);
            } catch (...) {
                if (stopping) return;
                c.reset();
                {
                    std::lock_guard<std::mutex> lock(mutex);
                    state = "reconnecting";
                    computing = false;
                }
                unsigned failures = 0;
                unsigned handshakeRejects = 0;
                while (!stopping && !c) {
                    const int delayMs = failures == 0 ? 400
                                      : failures < 6  ? int(std::min(4000u, 600u * failures))
                                                      : 5000;
                    {
                        std::unique_lock<std::mutex> lock(waitMutex);
                        cv.wait_for(lock, milliseconds(delayMs), [&] { return stopping.load(); });
                    }
                    if (stopping) return;
                    try {
                        const std::string cfg = configString();
                        auto re = connectSession(cfg, modeControlReconnect, &stopping);
                        re->writeFrame(frameInfo, currentProfile("host", "host", 0).toJson());
                        uint8_t tag = 0;
                        std::string payload;
                        re->readFrame(tag, payload, 5);
                        require(tag == frameInfo);
                        DeviceProfile updated = DeviceProfile::fromJson(payload);
                        {
                            std::lock_guard<std::mutex> lock(mutex);
                            info = std::move(updated);
                            if (info.limit > 0) limit = info.limit;
                            if (!info.compute.empty()) compute = info.compute;
                            if (info.threads > 0) threads = info.threads;
                        }
                        doPing(*re);
                        c = std::move(re);
                    } catch (const WifiError& e) {
                        ++failures;
                        const bool networkDown = (e.code == "timeout" || e.code == "refused" || e.code == "route");
                        if (!networkDown) ++handshakeRejects;
                        else handshakeRejects = 0;
                        if (e.code == "auth" || e.code == "version" || handshakeRejects >= 2) {
                            std::lock_guard<std::mutex> lock(mutex);
                            state = "disconnected";
                            computing = false;
                            used = 0;
                            gpuUsed = 0;
                            return;
                        }
                        if (failures >= 6) {
                            std::lock_guard<std::mutex> lock(mutex);
                            state = "disconnected";
                            computing = false;
                            used = 0;
                            gpuUsed = 0;
                        }
                    } catch (...) {
                        ++failures;
                        if (failures >= 6) {
                            std::lock_guard<std::mutex> lock(mutex);
                            state = "disconnected";
                            computing = false;
                            used = 0;
                            gpuUsed = 0;
                        }
                    }
                }
            }
        }
        tryBye();
    }

    std::string configString() const {
        return endpoint.label() + "/" + toHex(key.bytes.data(), key.bytes.size());
    }

    bool activeForConfig() {
        std::lock_guard<std::mutex> lock(mutex);
        return state == "connected";
    }

    std::string toJson() {
        std::lock_guard<std::mutex> lock(mutex);
        std::string out = "{";
        out += "\"host\":\"" + jsonEscape(endpoint.label(), 64) + "\"";
        out += ",\"ip\":\"" + jsonEscape(endpoint.ip(), 64) + "\"";
        out += std::string(",\"tail\":") + (endpoint.tail ? "true" : "false");
        out += ",\"state\":\"" + jsonEscape(state, 24) + "\"";
        out += ",\"rttMs\":" + std::to_string(rttMs);
        out += std::string(",\"computing\":") + (computing ? "true" : "false");
        out += ",\"used\":" + std::to_string(used);
        out += ",\"limit\":" + std::to_string(limit);
        out += ",\"gpuUsed\":" + std::to_string(gpuUsed);
        out += ",\"products\":" + std::to_string(products);
        out += ",\"gpuProducts\":" + std::to_string(gpuProducts);
        out += ",\"threads\":" + std::to_string(threads);
        out += ",\"compute\":\"" + jsonEscape(compute, 16) + "\"";
        out += ",\"info\":" + info.toJson();
        out += "}";
        return out;
    }
};
} // namespace wifi

std::string nagiWifiControl(const std::string& command) {
    using namespace wifi;
    static std::mutex control;
    static std::shared_ptr<Server> server;
    static std::map<std::string, std::unique_ptr<PeerSession>> peers;
    auto peersJson = [&] {
        std::string out = "[";
        bool first = true;
        for (auto& kv : peers) {
            if (!first) out += ',';
            first = false;
            out += kv.second->toJson();
        }
        out += "]";
        return out;
    };
    try {
        if (command.find('\n') != std::string::npos || command.find('\r') != std::string::npos)
            return "error";
        if (command.compare(0, 8, "profile ") == 0) {
            require(command.size() <= 1024);
            setLocalProfile(std::string_view(command).substr(8));
            return "ok";
        }
        require(command.size() <= 128);
        std::istringstream in(command);
        std::string op, arg, extra;
        in >> op;
        if (op != "add" && op != "start" && op != "remove") require(!(in >> extra));
        if (op == "interfaces") {
            std::string result = "ips";
            for (const auto& ip : interfaces()) result += " " + ip.label();
            return result;
        }
        if (op == "discover") {
            return discoverLanProviders();
        }

        std::shared_ptr<Server> deadServer;
        std::unique_lock<std::mutex> lock(control);
        if (server && server->stop) {
            deadServer = std::move(server);
        }
        if (deadServer) {
            lock.unlock();
            deadServer.reset();
            lock.lock();
        }

        if (op == "add") {
            require((in >> arg) && !(in >> extra));
            const auto sep = arg.find('/');
            if (sep == std::string::npos || sep == 0) return "error:pin";
            const Endpoint ep = Endpoint::parse(arg.substr(0, sep));
            PinCode pin;
            if (!parsePin(std::string_view(arg).substr(sep + 1), pin)) return "error:pin";
            const std::string label = ep.label();
            if (peers.size() >= maxPeers && !peers.count(label)) return "error:limit";
            const std::string hostProfJson = currentProfile("host", "host", 0).toJson();
            lock.unlock();

            auto ch = connectWithPin(ep, pin);
            SessionKey sessionKey;
            ch->read(sessionKey.bytes.data(), sessionKey.bytes.size(), 5);
            ch->writeFrame(frameInfo, hostProfJson);
            uint8_t tag = 0;
            std::string payload;
            ch->readFrame(tag, payload, 5);
            require(tag == frameInfo);
            DeviceProfile prof = DeviceProfile::fromJson(payload);

            auto session = std::make_unique<PeerSession>(ep, sessionKey, std::move(prof), std::move(ch));

            std::unique_ptr<PeerSession> replaced;
            std::string out;
            lock.lock();
            auto it = peers.find(label);
            if (it != peers.end()) {
                replaced = std::move(it->second);
                it->second = std::move(session);
            } else if (peers.size() >= maxPeers) {
                lock.unlock();
                session->stop(false);
                return "error:limit";
            } else {
                peers.emplace(label, std::move(session));
            }
            out = peersJson();
            lock.unlock();
            if (replaced) replaced->stop(false);
            return out;
        }
        if (op == "remove") {
            require((in >> arg) && !(in >> extra));
            const std::string label = Endpoint::parse(arg).label();
            std::unique_ptr<PeerSession> removed;
            auto it = peers.find(label);
            if (it != peers.end()) {
                removed = std::move(it->second);
                peers.erase(it);
            }
            std::string out = peersJson();
            lock.unlock();
            if (removed) removed->stop(true);
            return out;
        }
        if (op == "clear") {
            auto old = std::move(peers);
            peers.clear();
            lock.unlock();
            for (auto& kv : old) kv.second->stop(true);
            return "[]";
        }
        if (op == "peers") {
            return peersJson();
        }
        if (op == "config") {
            std::string result;
            for (auto& kv : peers) {
                if (!kv.second->activeForConfig()) continue;
                if (!result.empty()) result += " ";
                result += kv.second->configString();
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
                    const bool hasTs = allowed.rfind("ts:", 0) == 0;
                    only = Endpoint::parse((host.tail && !hasTs ? "ts:" : "") + allowed);
                }
            }
            server = std::make_shared<Server>(host, limit, extra != "cpu", only);
            return server->statusJson();
        }
        if (op == "stop") {
            auto old = std::move(server);
            lock.unlock();
            old.reset();
            return "off";
        }
        if (op == "code") return server ? server->code() : "error";
        if (op == "regen") return server ? server->regenPin() : "error";
        if (op == "kick") {
            auto srv = server;
            if (!srv) return "error";
            lock.unlock();
            srv->kick();
            return srv->statusJson();
        }
        if (op == "status") return server ? server->statusJson() : "off";
        return "error";
    } catch (const WifiError& e) {
        return e.code == "error" ? "error" : "error:" + e.code;
    } catch (...) {
        return "error";
    }
}
