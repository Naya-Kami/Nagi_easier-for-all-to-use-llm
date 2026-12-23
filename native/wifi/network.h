#pragma once

#include <algorithm>
#include <array>
#include <cerrno>
#include <cstdint>
#include <cstring>
#include <cwchar>
#include <memory>
#include <stdexcept>
#include <string>
#include <vector>
#ifdef _WIN32
#ifndef NOMINMAX
#define NOMINMAX
#endif
#include <winsock2.h>
#include <ws2tcpip.h>
#include <iphlpapi.h>
#else
#include <arpa/inet.h>
#include <ifaddrs.h>
#include <net/if.h>
#include <sys/socket.h>
#include <unistd.h>
#endif

namespace wifi {
constexpr int port = 45762;
constexpr int discoveryPort = 45763;
#ifdef _WIN32
using Socket = SOCKET;
constexpr Socket invalid = INVALID_SOCKET;
inline void closeSocket(Socket fd) { closesocket(fd); }
#else
using Socket = int;
constexpr Socket invalid = -1;
inline void closeSocket(Socket fd) { close(fd); }
#endif

struct WifiError : std::runtime_error {
    std::string code;
    explicit WifiError(std::string c) : std::runtime_error(c), code(std::move(c)) {}
};

inline void requireCode(bool ok, const char* code) {
    if (!ok) throw WifiError(code);
}

inline void require(bool ok) {
    if (!ok) throw WifiError("error");
}

inline void initSockets() {
#ifdef _WIN32
    static const bool ready = [] { WSADATA data; return WSAStartup(MAKEWORD(2,2), &data) == 0; }();
    require(ready);
#endif
}

inline bool lanAddress(in_addr ip) {
    const auto n = ntohl(ip.s_addr);
    return n >> 24 == 10 || n >> 20 == 0xac1 || n >> 16 == 0xc0a8;
}

// 100.64.0.0/10 is also used by ISPs. These are address filters, never
// evidence of tailnet membership. Require an active tunnel and its route.
inline bool tailAddress(in_addr ip) {
    const auto n = ntohl(ip.s_addr);
    return (n & 0xffc00000u) == 0x64400000u && n != 0x64646464u; // exclude Quad100
}
inline bool tailAddress(const in6_addr& ip) {
    constexpr uint8_t prefix[] = {0xfd, 0x7a, 0x11, 0x5c, 0xa1, 0xe0};
    if (std::memcmp(ip.s6_addr, prefix, sizeof(prefix))) return false;
    // Exclude the network address and Tailscale's DNS service.
    for (size_t i = 6; i < 15; ++i) if (ip.s6_addr[i]) return true;
    return ip.s6_addr[15] != 0 && ip.s6_addr[15] != 0x53;
}

struct Endpoint {
    sockaddr_storage storage{};
    bool tail = false;
    unsigned interfaceIndex = 0; // From the OS only. Never part of a connection code.

    int family() const { return storage.ss_family; }
    const sockaddr* addr() const { return reinterpret_cast<const sockaddr*>(&storage); }
    sockaddr* addr() { return reinterpret_cast<sockaddr*>(&storage); }
    socklen_t size() const { return family() == AF_INET ? sizeof(sockaddr_in) : sizeof(sockaddr_in6); }
    const in_addr& ipv4() const { return reinterpret_cast<const sockaddr_in*>(addr())->sin_addr; }
    const in6_addr& ipv6() const { return reinterpret_cast<const sockaddr_in6*>(addr())->sin6_addr; }

    void setPort(uint16_t value) {
        if (family() == AF_INET) reinterpret_cast<sockaddr_in*>(addr())->sin_port = htons(value);
        else reinterpret_cast<sockaddr_in6*>(addr())->sin6_port = htons(value);
    }
    bool sameIP(const Endpoint& other) const {
        if (family() != other.family()) return false;
        if (family() == AF_INET) return ipv4().s_addr == other.ipv4().s_addr;
        return family() == AF_INET6 && !std::memcmp(&ipv6(), &other.ipv6(), sizeof(in6_addr));
    }
    bool allowed() const {
#ifdef NAGI_WIFI_TEST
        if (tail || family() != AF_INET) return false;
        const auto n = ntohl(ipv4().s_addr);
        return n == 0x7f000001 || n == 0x7f000002;
#else
        if (family() == AF_INET) return tail ? tailAddress(ipv4()) : lanAddress(ipv4());
        return tail && family() == AF_INET6 && tailAddress(ipv6());
#endif
    }
    std::string ip() const {
        char text[INET6_ADDRSTRLEN]{};
        const void* src = family() == AF_INET ? static_cast<const void*>(&ipv4()) : &ipv6();
        require(inet_ntop(family(), src, text, sizeof(text)) != nullptr);
        return text;
    }
    std::string label() const { return (tail ? "ts:" : "") + ip(); }

    // The explicit prefix is part of a Tailscale connection code. Bare
    // numeric addresses always follow the original private IPv4 LAN policy.
    static Endpoint parse(const std::string& label) {
        initSockets();
        Endpoint e;
        e.tail = label.compare(0, 3, "ts:") == 0;
        const auto ip = label.substr(e.tail ? 3 : 0);
        require(!ip.empty() && ip.size() < INET6_ADDRSTRLEN &&
                ip.find_first_not_of("0123456789abcdefABCDEF:.") == std::string::npos);
        if (ip.find(':') != std::string::npos) {
            auto* v6 = reinterpret_cast<sockaddr_in6*>(e.addr());
            v6->sin6_family = AF_INET6;
            require(e.tail && inet_pton(AF_INET6, ip.c_str(), &v6->sin6_addr) == 1);
        } else {
            auto* v4 = reinterpret_cast<sockaddr_in*>(e.addr());
            v4->sin_family = AF_INET;
            require(inet_pton(AF_INET, ip.c_str(), &v4->sin_addr) == 1);
        }
#ifdef __APPLE__
        e.addr()->sa_len = e.size();
#endif
        require(e.allowed());
        e.setPort(port);
        return e;
    }
};

struct Adapter {
    std::string name;
    bool named = false, tunnel = false;
    std::vector<Endpoint> addresses;

    void add(const sockaddr* sa, unsigned index = 0) {
        if (!sa || (sa->sa_family != AF_INET && sa->sa_family != AF_INET6)) return;
        Endpoint e;
        std::memcpy(e.addr(), sa, sa->sa_family == AF_INET ? sizeof(sockaddr_in) : sizeof(sockaddr_in6));
        e.setPort(port);
        e.tail = e.family() == AF_INET6 || tailAddress(e.ipv4());
        e.interfaceIndex = index;
        if (e.allowed()) addresses.push_back(e);
    }

    bool tailscale() const {
        // Android and macOS normally expose a generic tunN / utunN. Require
        // the Tailscale IPv6 prefix on that same tunnel before offering its
        // CGNAT address. Never advertise the carrier's 100.x interface.
        return named || (tunnel && std::any_of(addresses.begin(), addresses.end(), [](const Endpoint& e) {
            return e.family() == AF_INET6 && tailAddress(e.ipv6());
        }));
    }
};

inline std::vector<Endpoint> availableEndpoints(const std::vector<Adapter>& adapters) {
    std::vector<Endpoint> result;
    for (const auto& adapter : adapters) {
        const bool tail = adapter.tailscale();
        for (auto e : adapter.addresses) {
            if (tail != e.tail) continue;
            if (tail) {
                // A carrier and a VPN can assign exactly the same IPv4 address.
                // A source-IP check cannot distinguish them. Exclude both.
                if (std::any_of(adapters.begin(), adapters.end(), [&](const Adapter& other) {
                    return &other != &adapter && std::any_of(other.addresses.begin(), other.addresses.end(),
                        [&](const Endpoint& candidate) { return candidate.sameIP(e); });
                })) continue;
#ifndef _WIN32
                if (!adapter.name.empty()) e.interfaceIndex = if_nametoindex(adapter.name.c_str());
#endif
            }
            result.push_back(e);
        }
    }
    // Prefer IPv4 when the overlay supports both families.
    std::stable_partition(result.begin(), result.end(), [](const Endpoint& e) { return e.family() == AF_INET; });
    return result;
}

inline std::vector<Endpoint> interfaces() {
    initSockets();
#ifdef NAGI_WIFI_TEST
    return {Endpoint::parse("127.0.0.1"), Endpoint::parse("127.0.0.2")};
#else
    std::vector<Adapter> adapters;
#ifdef _WIN32
    ULONG size = 16384;
    std::vector<uint8_t> bytes;
    IP_ADAPTER_ADDRESSES* list = nullptr;
    ULONG status = ERROR_BUFFER_OVERFLOW;
    for (unsigned i = 0; i < 3 && status == ERROR_BUFFER_OVERFLOW; ++i) {
        bytes.resize(size);
        list = reinterpret_cast<IP_ADAPTER_ADDRESSES*>(bytes.data());
        status = GetAdaptersAddresses(AF_UNSPEC, GAA_FLAG_SKIP_ANYCAST | GAA_FLAG_SKIP_MULTICAST |
                                     GAA_FLAG_SKIP_DNS_SERVER, nullptr, list, &size);
    }
    if (status == ERROR_NO_DATA) return {};
    require(status == NO_ERROR);
    for (auto* i = list; i; i = i->Next) {
        if (i->OperStatus != IfOperStatusUp) continue;
        auto named = [](const wchar_t* s) { return s && _wcsnicmp(s, L"Tailscale", 9) == 0; };
        adapters.emplace_back();
        auto& adapter = adapters.back();
        adapter.named = named(i->FriendlyName) || named(i->Description);
        adapter.tunnel = i->IfType == IF_TYPE_TUNNEL;
        for (auto* a = i->FirstUnicastAddress; a; a = a->Next) {
            auto* sa = a->Address.lpSockaddr;
            if (sa) adapter.add(sa, sa->sa_family == AF_INET ? i->IfIndex : i->Ipv6IfIndex);
        }
    }
#else
    ifaddrs* list = nullptr;
    require(getifaddrs(&list) == 0);
    std::unique_ptr<ifaddrs, decltype(&freeifaddrs)> guard(list, freeifaddrs);
    for (auto* i = list; i; i = i->ifa_next) {
        if (!i->ifa_name || (i->ifa_flags & IFF_LOOPBACK)) continue;
        // Some Android releases return the address but omit the link flags
        // for ordinary apps. Binding and route validation are still mandatory.
        if (i->ifa_flags && !(i->ifa_flags & IFF_UP)) continue;
        auto it = std::find_if(adapters.begin(), adapters.end(),
                               [&](const Adapter& a) { return a.name == i->ifa_name; });
        if (it == adapters.end()) {
            adapters.emplace_back();
            it = adapters.end()-1;
            it->name = i->ifa_name;
            it->named = it->name.compare(0, 9, "tailscale") == 0;
            it->tunnel = (i->ifa_flags & IFF_POINTOPOINT) ||
                         it->name.compare(0, 3, "tun") == 0 || it->name.compare(0, 4, "utun") == 0;
        }
        it->add(i->ifa_addr);
    }
#endif
    return availableEndpoints(adapters);
#endif
}

inline bool assigned(const Endpoint& host, Endpoint* match = nullptr) {
    for (const auto& local : interfaces()) {
        if (!host.sameIP(local) || host.tail != local.tail ||
            (host.interfaceIndex && local.interfaceIndex != host.interfaceIndex)) continue;
        if (match) *match = local;
        return true;
    }
    return false;
}

inline Endpoint assignedAddress(const Endpoint& host) {
    Endpoint result;
    require(assigned(host, &result));
    return result;
}

// Reinforce the exact local address bind on systems which support pinning a
// socket to a device. Android uses the OS VPN policy for the app's UID.
inline void pinTunnel(Socket fd, const Endpoint& local) {
    if (!local.tail) return;
#if defined(__linux__) && !defined(__ANDROID__) && defined(SO_BINDTODEVICE)
    char name[IF_NAMESIZE]{};
    require(local.interfaceIndex && if_indextoname(local.interfaceIndex, name));
    // Linux before 5.7 requires CAP_NET_RAW for this option. Never request
    // privileges. The socket must still pass both address and route checks.
    if (setsockopt(fd, SOL_SOCKET, SO_BINDTODEVICE, name, sizeof(name)) != 0)
        require(errno == EPERM || errno == EACCES);
#elif defined(__APPLE__) && defined(IP_BOUND_IF) && defined(IPV6_BOUND_IF)
    const bool v4 = local.family() == AF_INET;
    require(local.interfaceIndex &&
            setsockopt(fd, v4 ? IPPROTO_IP : IPPROTO_IPV6, v4 ? IP_BOUND_IF : IPV6_BOUND_IF,
                       &local.interfaceIndex, sizeof(local.interfaceIndex)) == 0);
#else
    (void)fd;
#endif
}

inline Endpoint localAddress(Socket fd) {
    Endpoint e;
    socklen_t len = sizeof(e.storage);
    require(getsockname(fd, e.addr(), &len) == 0);
    return e;
}

inline std::vector<Endpoint> lanBroadcasts() {
    initSockets();
    std::vector<Endpoint> out;
    auto pushUnique = [&](const Endpoint& e) {
        if (std::none_of(out.begin(), out.end(), [&](const Endpoint& existing) { return existing.sameIP(e); }))
            out.push_back(e);
    };
#ifdef NAGI_WIFI_TEST
    for (auto ip : {"127.0.0.1", "127.0.0.2"}) {
        Endpoint e = Endpoint::parse(ip);
        e.setPort(discoveryPort);
        pushUnique(e);
    }
#else
    auto makeV4 = [](uint32_t hostOrderIp) {
        Endpoint e;
        auto* v4 = reinterpret_cast<sockaddr_in*>(e.addr());
        v4->sin_family = AF_INET;
        v4->sin_addr.s_addr = htonl(hostOrderIp);
#ifdef __APPLE__
        e.addr()->sa_len = e.size();
#endif
        e.setPort(discoveryPort);
        return e;
    };
    pushUnique(makeV4(0xffffffffu));
#ifdef _WIN32
    ULONG size = 16384;
    std::vector<uint8_t> bytes;
    IP_ADAPTER_ADDRESSES* list = nullptr;
    ULONG status = ERROR_BUFFER_OVERFLOW;
    for (unsigned i = 0; i < 3 && status == ERROR_BUFFER_OVERFLOW; ++i) {
        bytes.resize(size);
        list = reinterpret_cast<IP_ADAPTER_ADDRESSES*>(bytes.data());
        status = GetAdaptersAddresses(AF_INET, GAA_FLAG_SKIP_ANYCAST | GAA_FLAG_SKIP_MULTICAST |
                                     GAA_FLAG_SKIP_DNS_SERVER, nullptr, list, &size);
    }
    if (status == NO_ERROR) {
        for (auto* i = list; i; i = i->Next) {
            if (i->OperStatus != IfOperStatusUp || i->IfType == IF_TYPE_TUNNEL ||
                i->IfType == IF_TYPE_SOFTWARE_LOOPBACK) continue;
            for (auto* a = i->FirstUnicastAddress; a; a = a->Next) {
                auto* sa = a->Address.lpSockaddr;
                if (!sa || sa->sa_family != AF_INET) continue;
                auto* v4 = reinterpret_cast<sockaddr_in*>(sa);
                if (!lanAddress(v4->sin_addr)) continue;
                if (a->OnLinkPrefixLength >= 1 && a->OnLinkPrefixLength <= 30) {
                    const uint32_t mask = 0xffffffffu << (32 - a->OnLinkPrefixLength);
                    const uint32_t bcast = (ntohl(v4->sin_addr.s_addr) & mask) | (~mask);
                    pushUnique(makeV4(bcast));
                }
            }
        }
    }
#else
    ifaddrs* list = nullptr;
    if (getifaddrs(&list) == 0) {
        std::unique_ptr<ifaddrs, decltype(&freeifaddrs)> guard(list, freeifaddrs);
        for (auto* i = list; i; i = i->ifa_next) {
            if (!i->ifa_name || (i->ifa_flags & IFF_LOOPBACK) || !(i->ifa_flags & IFF_BROADCAST)) continue;
            if (i->ifa_flags && !(i->ifa_flags & IFF_UP)) continue;
            if (!i->ifa_addr || i->ifa_addr->sa_family != AF_INET ||
                !i->ifa_broadaddr || i->ifa_broadaddr->sa_family != AF_INET) continue;
            auto* v4 = reinterpret_cast<sockaddr_in*>(i->ifa_addr);
            if (!lanAddress(v4->sin_addr)) continue;
            auto* b = reinterpret_cast<sockaddr_in*>(i->ifa_broadaddr);
            pushUnique(makeV4(ntohl(b->sin_addr.s_addr)));
        }
    }
#endif
#endif
    return out;
}

// A UDP connect chooses a route locally without sending a datagram. The TCP
// socket is then bound to that exact source address before authentication.
inline Endpoint tailSource(const Endpoint& remote) {
    requireCode(remote.tail && remote.allowed(), "route");
    const auto fd = socket(remote.family(), SOCK_DGRAM, 0);
    requireCode(fd != invalid, "route");
    struct Guard { Socket fd; ~Guard() { closeSocket(fd); } } guard{fd};
    requireCode(connect(fd, remote.addr(), remote.size()) == 0, "route");
    auto route = localAddress(fd);
    route.tail = true;
    requireCode(route.allowed() && !route.sameIP(remote), "route");
#ifdef _WIN32
    DWORD index = 0;
    auto destination = remote;
    requireCode(GetBestInterfaceEx(destination.addr(), &index) == NO_ERROR && index != 0, "route");
    route.interfaceIndex = index;
#endif
    Endpoint source;
    requireCode(assigned(route, &source), "route");
    source.setPort(0);
    return source;
}
} // namespace wifi
