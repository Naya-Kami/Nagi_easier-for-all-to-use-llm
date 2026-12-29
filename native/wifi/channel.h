#pragma once

#include "monocypher.h"
#include "network.h"
#include "protocol.h"
#include <algorithm>
#include <array>
#include <atomic>
#include <cerrno>
#include <chrono>
#include <cstdint>
#include <cstdio>
#include <cstring>
#include <memory>
#include <stdexcept>
#include <string>
#include <string_view>
#include <utility>
#include <vector>
#ifdef _WIN32
#include <bcrypt.h>
#else
#include <fcntl.h>
#include <netinet/tcp.h>
#include <poll.h>
#include <sys/mman.h>
#endif

namespace wifi {
using namespace std::chrono;
using Clock = steady_clock;

struct SessionKey {
    std::array<uint8_t, 32> bytes{};
    ~SessionKey() { crypto_wipe(bytes.data(), bytes.size()); }
};

struct PinCode {
    std::array<char, 6> digits{};
    ~PinCode() { crypto_wipe(digits.data(), digits.size()); }
    std::string str() const { return {digits.data(), digits.size()}; }
};

constexpr size_t chunk = 65536;

inline void randomBytes(uint8_t* data, size_t size) {
#ifdef _WIN32
    require(BCryptGenRandom(nullptr, data, ULONG(size), BCRYPT_USE_SYSTEM_PREFERRED_RNG) == 0);
#else
    FILE* f = fopen("/dev/urandom", "rb");
    require(f != nullptr);
    auto n = fread(data, 1, size, f);
    fclose(f);
    require(n == size);
#endif
}

inline void generatePin(PinCode& pin) {
    // Rejection sampling avoids modulo bias across the 10 decimal digits.
    size_t pos = 0;
    uint8_t buf[32]{};
    struct Wipe {
        uint8_t* p;
        size_t n;
        ~Wipe() { crypto_wipe(p, n); }
    } wipe{buf, sizeof(buf)};
    while (pos < pin.digits.size()) {
        randomBytes(buf, sizeof(buf));
        for (uint8_t b : buf) {
            if (b < 250) {
                pin.digits[pos++] = char('0' + (b % 10));
                if (pos == pin.digits.size()) break;
            }
        }
    }
}

inline bool parsePin(std::string_view text, PinCode& out) {
    if (text.size() != out.digits.size()) return false;
    for (size_t i = 0; i < out.digits.size(); ++i) {
        if (text[i] < '0' || text[i] > '9') return false;
        out.digits[i] = text[i];
    }
    return true;
}

inline std::string toHex(const uint8_t* data, size_t size) {
    constexpr auto hex = "0123456789abcdef";
    std::string out;
    out.reserve(size * 2);
    for (size_t i = 0; i < size; ++i) {
        out += hex[data[i] >> 4];
        out += hex[data[i] & 15];
    }
    return out;
}

inline bool parseHex(std::string_view text, uint8_t* out, size_t size) {
    if (text.size() != size * 2) return false;
    auto digit = [](char c) -> int {
        if (c >= '0' && c <= '9') return c - '0';
        if (c >= 'a' && c <= 'f') return 10 + c - 'a';
        return -1;
    };
    for (size_t i = 0; i < size; ++i) {
        const int hi = digit(text[2 * i]);
        const int lo = digit(text[2 * i + 1]);
        if (hi < 0 || lo < 0) return false;
        out[i] = uint8_t((hi << 4) | lo);
    }
    return true;
}

struct Stream {
    Socket fd;
    const std::atomic<bool>* stop;
    Endpoint remote;
    unsigned sourceIndex = 0;
    Clock::time_point nextRouteCheck{};
    explicit Stream(Socket s, const std::atomic<bool>* cancel = nullptr) : fd(s), stop(cancel) {
        require(fd != invalid);
#ifdef _WIN32
        u_long one = 1;
        bool ok = ioctlsocket(fd, FIONBIO, &one) == 0;
#else
        bool ok = fcntl(fd, F_SETFL, O_NONBLOCK) == 0;
#ifdef __APPLE__
        int enable = 1;
        ok = ok && setsockopt(fd, SOL_SOCKET, SO_NOSIGPIPE, &enable, sizeof(enable)) == 0;
#endif
#endif
        if (!ok) { closeSocket(fd); require(false); }
        int flag = 1;
        setsockopt(fd, IPPROTO_TCP, TCP_NODELAY, reinterpret_cast<char*>(&flag), sizeof(flag));
    }
    Stream(const Stream&) = delete;
    Stream(Stream&& other) noexcept : fd(std::exchange(other.fd, invalid)), stop(other.stop),
                                    remote(other.remote), sourceIndex(other.sourceIndex),
                                    nextRouteCheck(other.nextRouteCheck) {}
    void close() { if (fd != invalid) closeSocket(std::exchange(fd, invalid)); }
    ~Stream() { close(); }

    void checkRoute() {
        if (!remote.tail || Clock::now() < nextRouteCheck) return;
        const auto source = tailSource(remote);
        requireCode(localAddress(fd).sameIP(source) && (!sourceIndex || sourceIndex == source.interfaceIndex), "route");
        nextRouteCheck = Clock::now()+seconds(1);
    }

    static bool retryable() {
#ifdef _WIN32
        int error = WSAGetLastError();
        return error == WSAEINTR || error == WSAEWOULDBLOCK;
#else
        return errno == EINTR || errno == EAGAIN || errno == EWOULDBLOCK;
#endif
    }

    static void throwDialError(int err) {
#ifdef _WIN32
        if (err == WSAECONNREFUSED) throw WifiError("refused");
        if (err == WSAETIMEDOUT || err == WSAENETUNREACH || err == WSAEHOSTUNREACH) throw WifiError("timeout");
#else
        if (err == ECONNREFUSED) throw WifiError("refused");
        if (err == ETIMEDOUT || err == ENETUNREACH || err == EHOSTUNREACH) throw WifiError("timeout");
#endif
        throw WifiError("error");
    }

    bool ready(bool write, int ms) const {
#ifdef _WIN32
        WSAPOLLFD p = {fd, short(write ? POLLWRNORM : POLLRDNORM), 0};
        int n = WSAPoll(&p, 1, ms);
#else
        pollfd p = {fd, short(write ? POLLOUT : POLLIN), 0};
        int n = poll(&p, 1, ms);
#endif
        if (n < 0 && retryable()) return false;
        require(n >= 0);
        return n > 0;
    }

    void dial(const Endpoint& target) {
        require(!stop || !stop->load());
        remote = target;
        if (remote.tail) {
            const auto source = tailSource(remote);
            sourceIndex = source.interfaceIndex;
            pinTunnel(fd, source);
            requireCode(bind(fd, source.addr(), source.size()) == 0, "route");
        }
        if (connect(fd, target.addr(), target.size()) != 0) {
#ifdef _WIN32
            const int err = WSAGetLastError();
            if (err != WSAEWOULDBLOCK) throwDialError(err);
#else
            const int err = errno;
            if (err != EINPROGRESS) throwDialError(err);
#endif
            // Let a user disconnect even while a tunnel is unreachable.
            const auto deadline = Clock::now() + milliseconds(remote.tail ? 5000 : 1500);
            for (;;) {
                require(!stop || !stop->load());
                auto left = duration_cast<milliseconds>(deadline - Clock::now()).count();
                requireCode(left > 0, "timeout");
                if (ready(true, std::min(100, int(left)))) break;
            }
            int soErr = 0;
            socklen_t len = sizeof(soErr);
            require(getsockopt(fd, SOL_SOCKET, SO_ERROR, reinterpret_cast<char*>(&soErr), &len) == 0);
            if (soErr != 0) throwDialError(soErr);
        }
        checkRoute();
    }

    void transfer(bool write, uint8_t* p, size_t size, Clock::time_point end) {
        while (size) {
            require((!stop || !stop->load()) && Clock::now() < end);
            checkRoute();
            int flags = 0;
#ifdef MSG_NOSIGNAL
            flags = MSG_NOSIGNAL;
#endif
            auto data = reinterpret_cast<char*>(p);
            const int step = int(std::min<size_t>(size, 1u << 30));
            int n = write ? send(fd, data, step, flags) : recv(fd, data, step, 0);
            if (n < 0 && retryable()) {
                require((!stop || !stop->load()) && Clock::now() < end);
                ready(write, 100);
                continue;
            }
            require(n > 0);
            p += n;
            size -= n;
        }
    }
};

// Both nonces are fresh. Independent send/receive keys and ordered AEAD
// records bind direction, contents and position to this one connection.
struct Channel : Stream {
    crypto_aead_ctx tx{}, rx{};
    std::array<uint8_t, chunk + 16 + 80> packet;
    explicit Channel(Stream&& stream) : Stream(std::move(stream)) {}
    ~Channel() { crypto_wipe(&tx, sizeof(tx)); crypto_wipe(&rx, sizeof(rx)); }

    void exchangeVersion(bool server) {
        const uint32_t v = protocolVersion;
        const uint8_t out[4] = {
            uint8_t(v & 0xffu),
            uint8_t((v >> 8) & 0xffu),
            uint8_t((v >> 16) & 0xffu),
            uint8_t((v >> 24) & 0xffu),
        };
        uint8_t in[4]{};
        auto decode = [&]() -> uint32_t {
            return uint32_t(in[0])
                | (uint32_t(in[1]) << 8)
                | (uint32_t(in[2]) << 16)
                | (uint32_t(in[3]) << 24);
        };
        if (server) {
            read(in, 4, 3);
            requireCode(v == decode(), "version");
            write(out, 4);
        } else {
            write(out, 4);
            read(in, 4, 3);
            requireCode(v == decode(), "version");
        }
    }

    void handshakeSession(const SessionKey& key, bool server) {
        uint8_t hello[48]{};
        const auto end = Clock::now() + seconds(3);
        randomBytes(hello + (server ? 24 : 0), 24);
        transfer(!server, hello, 24, end);
        transfer(server, hello + 24, 24, end);
        uint8_t keys[64]{};
        crypto_blake2b_keyed(keys, sizeof(keys), key.bytes.data(), key.bytes.size(), hello, sizeof(hello));
        crypto_aead_init_x(&tx, keys + (server ? 32 : 0), hello);
        crypto_aead_init_x(&rx, keys + (server ? 0 : 32), hello);
        crypto_wipe(keys, sizeof(keys));
        exchangeVersion(server);
    }

    // Elligator2-X25519 EKE2: masks ephemeral Curve25519 representatives with
    // a key derived from the 6-digit PIN so passive observers cannot mount an
    // offline dictionary attack against the short PIN.
    void handshakePin(const PinCode& pin, bool server) {
        static constexpr uint8_t domain[16] = {
            'n','a','g','i','-','w','i','f','i','-','e','k','e','-','v','4'
        };
        struct Secrets {
            uint8_t kPin[32]{};
            uint8_t seed[32]{};
            uint8_t sk[32]{};
            uint8_t hiddenMine[32]{};
            uint8_t hiddenPeer[32]{};
            uint8_t pkPeer[32]{};
            uint8_t mask[32]{};
            uint8_t maskIn[25]{};
            uint8_t shared[32]{};
            uint8_t transcript[16 + 24 + 32 + 24 + 32]{};
            uint8_t th[32]{};
            uint8_t tagIn[33]{};
            uint8_t expectedMacS[32]{};
            uint8_t expectedMacC[32]{};
            uint8_t aeadKeys[64]{};
            ~Secrets() {
                crypto_wipe(kPin, sizeof(kPin));
                crypto_wipe(seed, sizeof(seed));
                crypto_wipe(sk, sizeof(sk));
                crypto_wipe(hiddenMine, sizeof(hiddenMine));
                crypto_wipe(hiddenPeer, sizeof(hiddenPeer));
                crypto_wipe(pkPeer, sizeof(pkPeer));
                crypto_wipe(mask, sizeof(mask));
                crypto_wipe(maskIn, sizeof(maskIn));
                crypto_wipe(shared, sizeof(shared));
                crypto_wipe(transcript, sizeof(transcript));
                crypto_wipe(th, sizeof(th));
                crypto_wipe(tagIn, sizeof(tagIn));
                crypto_wipe(expectedMacS, sizeof(expectedMacS));
                crypto_wipe(expectedMacC, sizeof(expectedMacC));
                crypto_wipe(aeadKeys, sizeof(aeadKeys));
            }
        } s;

        crypto_blake2b_keyed(s.kPin, sizeof(s.kPin), domain, sizeof(domain),
                             reinterpret_cast<const uint8_t*>(pin.digits.data()), pin.digits.size());
        auto makeMask = [&](const uint8_t nonce[24], char dir) {
            std::memcpy(s.maskIn, nonce, 24);
            s.maskIn[24] = uint8_t(dir);
            crypto_blake2b_keyed(s.mask, sizeof(s.mask), s.kPin, sizeof(s.kPin), s.maskIn, sizeof(s.maskIn));
        };

        uint8_t msgC[56]{};
        uint8_t msgS[88]{};
        uint8_t macC[32]{};
        const auto end = Clock::now() + seconds(5);

        randomBytes(s.seed, sizeof(s.seed));
        crypto_elligator_key_pair(s.hiddenMine, s.sk, s.seed);

        if (!server) {
            randomBytes(msgC, 24);
            makeMask(msgC, 'C');
            for (size_t i = 0; i < 32; ++i) msgC[24 + i] = s.hiddenMine[i] ^ s.mask[i];
            transfer(true, msgC, sizeof(msgC), end);
            transfer(false, msgS, sizeof(msgS), end);
            makeMask(msgS, 'S');
            for (size_t i = 0; i < 32; ++i) s.hiddenPeer[i] = msgS[24 + i] ^ s.mask[i];
        } else {
            try {
                transfer(false, msgC, sizeof(msgC), end);
            } catch (const WifiError&) {
                throw WifiError("pre_pin_net");
            }
            makeMask(msgC, 'C');
            for (size_t i = 0; i < 32; ++i) s.hiddenPeer[i] = msgC[24 + i] ^ s.mask[i];
            randomBytes(msgS, 24);
            makeMask(msgS, 'S');
            for (size_t i = 0; i < 32; ++i) msgS[24 + i] = s.hiddenMine[i] ^ s.mask[i];
        }

        crypto_elligator_map(s.pkPeer, s.hiddenPeer);
        crypto_x25519(s.shared, s.sk, s.pkPeer);
        static const uint8_t zero32[32]{};
        requireCode(crypto_verify32(s.shared, zero32) != 0, "pin");

        size_t off = 0;
        std::memcpy(s.transcript + off, domain, sizeof(domain)); off += sizeof(domain);
        std::memcpy(s.transcript + off, msgC, 56); off += 56;
        std::memcpy(s.transcript + off, msgS, 56); off += 56;
        crypto_blake2b(s.th, sizeof(s.th), s.transcript, off);

        std::memcpy(s.tagIn, s.th, 32);
        s.tagIn[32] = 'S';
        crypto_blake2b_keyed(s.expectedMacS, 32, s.shared, 32, s.tagIn, 33);
        s.tagIn[32] = 'C';
        crypto_blake2b_keyed(s.expectedMacC, 32, s.shared, 32, s.tagIn, 33);
        s.tagIn[32] = 'K';
        crypto_blake2b_keyed(s.aeadKeys, 64, s.shared, 32, s.tagIn, 33);

        if (server) {
            std::memcpy(msgS + 56, s.expectedMacS, 32);
            transfer(true, msgS, sizeof(msgS), end);
            transfer(false, macC, sizeof(macC), end);
            requireCode(crypto_verify32(macC, s.expectedMacC) == 0, "pin");
        } else {
            requireCode(crypto_verify32(msgS + 56, s.expectedMacS) == 0, "pin");
            transfer(true, s.expectedMacC, 32, end);
        }

        crypto_aead_init_x(&tx, s.aeadKeys + (server ? 32 : 0), s.th);
        crypto_aead_init_x(&rx, s.aeadKeys + (server ? 0 : 32), s.th);
        exchangeVersion(server);
    }

    void write(const void* data, size_t size) {
        auto p = static_cast<const uint8_t*>(data);
        auto end = Clock::now() + seconds(12);
        // Allow slow Wi-Fi, but don't extend a transfer indefinitely for
        // a peer that only accepts one record just before each timeout.
        const auto deadline = end + seconds(size >> 20);
        while (size) {
            auto n = std::min(size, chunk);
            crypto_aead_write(&tx, packet.data()+16, packet.data(), nullptr, 0, p, n);
            transfer(true, packet.data(), n+16, end);
            p += n;
            size -= n;
            end = std::min(deadline, Clock::now() + seconds(12));
        }
    }

    // Coalesce a small header record and the first payload record into one TCP
    // segment while keeping identical AEAD record boundaries on the wire.
    void writePair(const void* head, size_t headSize, const void* body, size_t bodySize) {
        if (!bodySize || headSize > 64) {
            if (headSize) write(head, headSize);
            if (bodySize) write(body, bodySize);
            return;
        }
        const auto* h = static_cast<const uint8_t*>(head);
        const auto* b = static_cast<const uint8_t*>(body);
        const size_t n0 = std::min(bodySize, chunk);
        crypto_aead_write(&tx, packet.data()+16, packet.data(), nullptr, 0, h, headSize);
        uint8_t* second = packet.data() + headSize + 16;
        crypto_aead_write(&tx, second+16, second, nullptr, 0, b, n0);
        transfer(true, packet.data(), headSize + 16 + n0 + 16, Clock::now() + seconds(12));
        if (bodySize > n0) write(b + n0, bodySize - n0);
    }

    void read(void* data, size_t size, int timeout = 12) {
        auto p = static_cast<uint8_t*>(data);
        auto end = Clock::now() + seconds(timeout);
        const auto deadline = end + seconds(size >> 20);
        const int stepTimeout = std::max(8, timeout);
        while (size) {
            auto n = std::min(size, chunk);
            transfer(false, packet.data(), n+16, end);
            requireCode(crypto_aead_read(&rx, p, packet.data(), nullptr, 0, packet.data()+16, n) == 0, "auth");
            p += n;
            size -= n;
            end = std::min(deadline, Clock::now() + seconds(stepTimeout));
        }
    }

    void writeFrame(uint8_t tag, std::string_view payload) {
        require(payload.size() <= maxFrameBytes);
        uint32_t len = uint32_t(payload.size());
        uint8_t hdr[5] = {
            tag,
            uint8_t(len & 0xff),
            uint8_t((len >> 8) & 0xff),
            uint8_t((len >> 16) & 0xff),
            uint8_t((len >> 24) & 0xff)
        };
        if (!payload.empty()) writePair(hdr, sizeof(hdr), payload.data(), payload.size());
        else write(hdr, sizeof(hdr));
    }

    void readFrame(uint8_t& tag, std::string& payload, int timeout = 12) {
        uint8_t hdr[5]{};
        read(hdr, sizeof(hdr), timeout);
        tag = hdr[0];
        uint32_t len = uint32_t(hdr[1]) | (uint32_t(hdr[2]) << 8) |
                       (uint32_t(hdr[3]) << 16) | (uint32_t(hdr[4]) << 24);
        require(len <= maxFrameBytes);
        payload.resize(len);
        if (len > 0) read(payload.data(), len, timeout);
    }
};

inline std::unique_ptr<Channel> connectSession(std::string_view code, uint8_t mode,
                                               const std::atomic<bool>* cancel = nullptr) {
    initSockets();
    auto sep = code.find('/');
    require(sep <= 3+INET6_ADDRSTRLEN && code.size() == sep + 65);
    const auto addr = Endpoint::parse(std::string(code.substr(0, sep)));
#ifndef NAGI_WIFI_TEST
    requireCode(!assigned(addr), "self");
#endif
    SessionKey key;
    require(parseHex(code.substr(sep + 1), key.bytes.data(), key.bytes.size()));
    auto c = std::make_unique<Channel>(Stream(socket(addr.family(), SOCK_STREAM, 0), cancel));
    c->dial(addr);
    c->transfer(true, &mode, 1, Clock::now() + seconds(3));
    c->handshakeSession(key, false);
    return c;
}

inline std::unique_ptr<Channel> connectWithPin(const Endpoint& addr, const PinCode& pin) {
    initSockets();
    require(addr.allowed());
#ifndef NAGI_WIFI_TEST
    requireCode(!assigned(addr), "self");
#endif
    auto c = std::make_unique<Channel>(Stream(socket(addr.family(), SOCK_STREAM, 0)));
    c->dial(addr);
    uint8_t mode = modePairControl;
    c->transfer(true, &mode, 1, Clock::now() + seconds(3));
    c->handshakePin(pin, false);
    return c;
}
} // namespace wifi
