#pragma once

#include "monocypher.h"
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
#include <utility>
#include <vector>
#ifdef _WIN32
#ifndef NOMINMAX
#define NOMINMAX
#endif
#include <winsock2.h>
#include <ws2tcpip.h>
#include <iphlpapi.h>
#include <bcrypt.h>
#else
#include <arpa/inet.h>
#include <fcntl.h>
#include <ifaddrs.h>
#include <netinet/tcp.h>
#include <poll.h>
#include <unistd.h>
#include <sys/mman.h>
#endif

namespace wifi {
using namespace std::chrono;
using Clock = steady_clock;
using Key = std::array<uint8_t, 16>;
constexpr int port = 45762;
constexpr size_t chunk = 65536;

#ifdef _WIN32
using Socket = SOCKET;
constexpr Socket invalid = INVALID_SOCKET;
inline void closeSocket(Socket fd) { closesocket(fd); }
#else
using Socket = int;
constexpr Socket invalid = -1;
inline void closeSocket(Socket fd) { close(fd); }
#endif

inline void require(bool ok) {
    if (!ok) throw std::runtime_error("Wi-Fi unavailable");
}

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

inline bool local(in_addr ip) {
    const auto n = ntohl(ip.s_addr);
#ifdef NAGI_WIFI_TEST
    return n == 0x7f000001 || n == 0x7f000002;
#else
    return n >> 24 == 10 || n >> 20 == 0xac1 || n >> 16 == 0xc0a8;
#endif
}

inline sockaddr_in address(const std::string& ip) {
    sockaddr_in a{};
    a.sin_family = AF_INET;
    a.sin_port = htons(port);
    require(inet_pton(AF_INET, ip.c_str(), &a.sin_addr) == 1 && local(a.sin_addr));
    return a;
}

inline void initSockets() {
#ifdef _WIN32
    static const bool ready = [] { WSADATA data; return WSAStartup(MAKEWORD(2,2), &data) == 0; }();
    require(ready);
#endif
}

inline std::vector<std::string> interfaces() {
    initSockets();
    std::vector<std::string> ips;
    auto add = [&](sockaddr* addr) {
        if (!addr || addr->sa_family != AF_INET) return;
        auto ip = reinterpret_cast<sockaddr_in*>(addr)->sin_addr;
        char buf[INET_ADDRSTRLEN];
        if (local(ip) && inet_ntop(AF_INET, &ip, buf, sizeof(buf))) ips.emplace_back(buf);
    };
#ifdef _WIN32
    ULONG size = 0;
    GetAdaptersAddresses(AF_INET, 0, nullptr, nullptr, &size);
    std::vector<uint8_t> bytes(size);
    auto list = reinterpret_cast<IP_ADAPTER_ADDRESSES*>(bytes.data());
    require(GetAdaptersAddresses(AF_INET, 0, nullptr, list, &size) == NO_ERROR);
    for (auto i = list; i; i = i->Next)
        if (i->OperStatus == IfOperStatusUp)
            for (auto a = i->FirstUnicastAddress; a; a = a->Next) add(a->Address.lpSockaddr);
#else
    ifaddrs* list = nullptr;
    require(getifaddrs(&list) == 0);
    std::unique_ptr<ifaddrs, decltype(&freeifaddrs)> guard(list, freeifaddrs);
    for (auto i = list; i; i = i->ifa_next) add(i->ifa_addr);
#endif
    return ips;
}

struct Stream {
    Socket fd;
    const std::atomic<bool>* stop;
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
    Stream(Stream&& other) noexcept : fd(std::exchange(other.fd, invalid)), stop(other.stop) {}
    ~Stream() { if (fd != invalid) closeSocket(fd); }

    static bool retryable() {
#ifdef _WIN32
        int error = WSAGetLastError();
        return error == WSAEINTR || error == WSAEWOULDBLOCK;
#else
        return errno == EINTR || errno == EAGAIN || errno == EWOULDBLOCK;
#endif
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

    void dial(sockaddr_in addr) {
        if (connect(fd, reinterpret_cast<sockaddr*>(&addr), sizeof(addr)) == 0) return;
        require(ready(true, 1500));
        int err = 0;
        socklen_t len = sizeof(err);
        require(getsockopt(fd, SOL_SOCKET, SO_ERROR, reinterpret_cast<char*>(&err), &len) == 0 && !err);
    }

    void transfer(bool write, uint8_t* p, size_t size, Clock::time_point end) {
        while (size) {
            require((!stop || !stop->load()) && Clock::now() < end);
            if (!ready(write, 100)) continue;
            int flags = 0;
#ifdef MSG_NOSIGNAL
            flags = MSG_NOSIGNAL;
#endif
            auto data = reinterpret_cast<char*>(p);
            int n = write ? send(fd, data, int(size), flags) : recv(fd, data, int(size), 0);
            if (n < 0 && retryable()) continue;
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
    std::array<uint8_t, chunk + 16> packet;
    explicit Channel(Stream&& stream) : Stream(std::move(stream)) {}
    ~Channel() { crypto_wipe(&tx, sizeof(tx)); crypto_wipe(&rx, sizeof(rx)); }
    void handshake(const Key& key, bool server) {
        uint8_t hello[48]{};
        const auto end = Clock::now() + seconds(3);
        randomBytes(hello + (server ? 24 : 0), 24);
        transfer(!server, hello, 24, end);
        transfer(server, hello + 24, 24, end);
        uint8_t keys[64];
        crypto_blake2b_keyed(keys, sizeof(keys), key.data(), key.size(), hello, sizeof(hello));
        crypto_aead_init_x(&tx, keys + (server ? 32 : 0), hello);
        crypto_aead_init_x(&rx, keys + (server ? 0 : 32), hello);
        crypto_wipe(keys, sizeof(keys));
        uint32_t version = 0x4e470002, reply = 0;
        if (server) {
            read(&reply, 4, 3);
            require(version == reply);
            write(&version, 4);
        } else {
            write(&version, 4);
            read(&reply, 4, 3);
            require(version == reply);
        }
    }
    void write(const void* data, size_t size) {
        auto p = static_cast<const uint8_t*>(data);
        auto end = Clock::now() + seconds(8);
        // Allow slow Wi-Fi, but don't extend a transfer indefinitely for
        // a peer that only accepts one record just before each timeout.
        const auto deadline = end + seconds(size >> 20);
        while (size) {
            auto n = std::min(size, chunk);
            crypto_aead_write(&tx, packet.data()+16, packet.data(), nullptr, 0, p, n);
            transfer(true, packet.data(), n+16, end);
            p += n;
            size -= n;
            end = std::min(deadline, Clock::now() + seconds(8));
        }
    }
    void read(void* data, size_t size, int timeout = 8) {
        auto p = static_cast<uint8_t*>(data);
        auto end = Clock::now() + seconds(timeout);
        const auto deadline = end + seconds(size >> 20);
        while (size) {
            auto n = std::min(size, chunk);
            transfer(false, packet.data(), n+16, end);
            require(crypto_aead_read(&rx, p, packet.data(), nullptr, 0, packet.data()+16, n) == 0);
            p += n;
            size -= n;
            end = std::min(deadline, Clock::now() + seconds(8));
        }
    }
};

inline std::unique_ptr<Channel> connectPeer(const std::string& code) {
    initSockets();
    auto sep = code.find('/');
    require(sep <= 15 && code.size() == sep + 33);
    auto addr = address(code.substr(0, sep));
    Key key;
    auto digit = [](char c) {
        if (c >= '0' && c <= '9') return c - '0';
        require(c >= 'a' && c <= 'f');
        return 10 + c - 'a';
    };
    for (size_t i = 0; i < key.size(); ++i)
        key[i] = uint8_t(16*digit(code[sep+1+2*i]) + digit(code[sep+2+2*i]));
    auto c = std::make_unique<Channel>(Stream(socket(AF_INET, SOCK_STREAM, 0)));
    c->dial(addr);
    c->handshake(key, false);
    return c;
}
} // namespace wifi
