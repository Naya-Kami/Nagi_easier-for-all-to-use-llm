#pragma once

#include "network.h"
#include "../performance.h"
#include <algorithm>
#include <cctype>
#include <charconv>
#include <chrono>
#include <cstdint>
#include <cstdio>
#include <cstring>
#include <mutex>
#include <string>
#include <string_view>
#include <vector>
#ifdef _WIN32
#include <windows.h>
#else
#include <fcntl.h>
#include <poll.h>
#endif
#ifdef __APPLE__
#include <sys/sysctl.h>
#endif

namespace wifi {

inline void appendUnicodeEscape(std::string& out, uint16_t cp) {
    constexpr auto hex = "0123456789abcdef";
    out += "\\u";
    out += hex[(cp >> 12) & 0xf];
    out += hex[(cp >> 8) & 0xf];
    out += hex[(cp >> 4) & 0xf];
    out += hex[cp & 0xf];
}

// Always produces pure 7-bit ASCII JSON string contents (without outer quotes)
// so JNI NewStringUTF and Rust line framing are safe across all platforms.
inline std::string jsonEscape(std::string_view s, size_t maxBytes = 120) {
    std::string out;
    out.reserve(std::min(s.size(), maxBytes));
    size_t i = 0;
    while (i < s.size() && out.size() < maxBytes) {
        const uint8_t b = uint8_t(s[i]);
        if (b < 0x20 || b == 0x7f) {
            ++i;
            continue;
        }
        if (b == '"' || b == '\\') {
            if (out.size() + 2 > maxBytes) break;
            out += '\\';
            out += char(b);
            ++i;
        } else if (b < 0x80) {
            out += char(b);
            ++i;
        } else if ((b & 0xe0) == 0xc0 && i + 1 < s.size() && (uint8_t(s[i + 1]) & 0xc0) == 0x80) {
            const uint32_t cp = ((uint32_t(b) & 0x1f) << 6) | (uint32_t(s[i + 1]) & 0x3f);
            if (cp >= 0x80) {
                if (out.size() + 6 > maxBytes) break;
                appendUnicodeEscape(out, uint16_t(cp));
            }
            i += 2;
        } else if ((b & 0xf0) == 0xe0 && i + 2 < s.size() &&
                   (uint8_t(s[i + 1]) & 0xc0) == 0x80 && (uint8_t(s[i + 2]) & 0xc0) == 0x80) {
            const uint32_t cp = ((uint32_t(b) & 0x0f) << 12) |
                                ((uint32_t(s[i + 1]) & 0x3f) << 6) |
                                (uint32_t(s[i + 2]) & 0x3f);
            if (cp >= 0x800 && !(cp >= 0xd800 && cp <= 0xdfff)) {
                if (out.size() + 6 > maxBytes) break;
                appendUnicodeEscape(out, uint16_t(cp));
            }
            i += 3;
        } else if ((b & 0xf8) == 0xf0 && i + 3 < s.size() &&
                   (uint8_t(s[i + 1]) & 0xc0) == 0x80 &&
                   (uint8_t(s[i + 2]) & 0xc0) == 0x80 &&
                   (uint8_t(s[i + 3]) & 0xc0) == 0x80) {
            // Skip supplementary codepoints (emoji etc.) for clean JNI Modified UTF-8 safety.
            i += 4;
        } else {
            ++i;
        }
    }
    return out;
}

inline void appendUtf8(std::string& out, uint32_t cp) {
    if (cp < 0x20 || cp == 0x7f || (cp >= 0xd800 && cp <= 0xdfff)) return;
    if (cp < 0x80) {
        out += char(cp);
    } else if (cp < 0x800) {
        out += char(0xc0 | (cp >> 6));
        out += char(0x80 | (cp & 0x3f));
    } else if (cp < 0x10000) {
        out += char(0xe0 | (cp >> 12));
        out += char(0x80 | ((cp >> 6) & 0x3f));
        out += char(0x80 | (cp & 0x3f));
    }
}

inline size_t findJsonValue(std::string_view json, const char* key) {
    const size_t keyLen = std::strlen(key);
    size_t i = 0;
    while (i < json.size() && std::isspace(static_cast<unsigned char>(json[i]))) ++i;
    if (i >= json.size() || json[i] != '{') return json.npos;
    ++i;
    int depth = 0;
    while (i < json.size()) {
        while (i < json.size() && (std::isspace(static_cast<unsigned char>(json[i])) || json[i] == ',')) ++i;
        if (i >= json.size() || json[i] == '}') return json.npos;
        if (json[i] != '"') return json.npos;
        ++i;
        std::string cur;
        while (i < json.size() && json[i] != '"') {
            if (json[i] == '\\' && i + 1 < json.size()) {
                ++i;
                cur += json[i++];
            } else {
                cur += json[i++];
            }
        }
        if (i >= json.size()) return json.npos;
        ++i;
        while (i < json.size() && std::isspace(static_cast<unsigned char>(json[i]))) ++i;
        if (i >= json.size() || json[i] != ':') return json.npos;
        ++i;
        while (i < json.size() && std::isspace(static_cast<unsigned char>(json[i]))) ++i;
        if (depth == 0 && cur.size() == keyLen && cur == key) return i;
        // Skip value
        if (i >= json.size()) return json.npos;
        if (json[i] == '"') {
            ++i;
            while (i < json.size() && json[i] != '"') {
                if (json[i] == '\\' && i + 1 < json.size()) i += 2;
                else ++i;
            }
            if (i < json.size()) ++i;
        } else if (json[i] == '{' || json[i] == '[') {
            int sub = 1;
            ++i;
            while (i < json.size() && sub > 0) {
                if (json[i] == '"') {
                    ++i;
                    while (i < json.size() && json[i] != '"') {
                        if (json[i] == '\\' && i + 1 < json.size()) i += 2;
                        else ++i;
                    }
                    if (i < json.size()) ++i;
                    continue;
                }
                if (json[i] == '{' || json[i] == '[') ++sub;
                else if (json[i] == '}' || json[i] == ']') --sub;
                ++i;
            }
        } else {
            while (i < json.size() && json[i] != ',' && json[i] != '}') ++i;
        }
    }
    return json.npos;
}

inline std::string jsonString(std::string_view json, const char* key, size_t maxBytes = 120) {
    size_t i = findJsonValue(json, key);
    if (i == json.npos || i >= json.size() || json[i] != '"') return {};
    ++i;
    std::string out;
    auto hexVal = [](char c) -> int {
        if (c >= '0' && c <= '9') return c - '0';
        if (c >= 'a' && c <= 'f') return 10 + c - 'a';
        if (c >= 'A' && c <= 'F') return 10 + c - 'A';
        return -1;
    };
    while (i < json.size() && json[i] != '"' && out.size() < maxBytes) {
        if (json[i] == '\\' && i + 1 < json.size()) {
            const char esc = json[i + 1];
            if (esc == '"' || esc == '\\' || esc == '/') {
                out += esc;
                i += 2;
            } else if (esc == 'u' && i + 5 < json.size()) {
                int a = hexVal(json[i + 2]), b = hexVal(json[i + 3]),
                    c = hexVal(json[i + 4]), d = hexVal(json[i + 5]);
                if (a >= 0 && b >= 0 && c >= 0 && d >= 0) {
                    const uint32_t cp = uint32_t((a << 12) | (b << 8) | (c << 4) | d);
                    const size_t need = cp < 0x80 ? 1 : (cp < 0x800 ? 2 : 3);
                    if (out.size() + need > maxBytes) break;
                    appendUtf8(out, cp);
                }
                i += 6;
            } else {
                i += 2;
            }
        } else {
            const uint8_t b = uint8_t(json[i]);
            if (b < 0x80) {
                if (b >= 0x20 && b != 0x7f) out += char(b);
                ++i;
            } else {
                size_t seq = (b & 0xe0u) == 0xc0u ? 2
                           : (b & 0xf0u) == 0xe0u ? 3
                           : (b & 0xf8u) == 0xf0u ? 4 : 1;
                if (seq == 1 || i + seq > json.size()) {
                    ++i;
                    continue;
                }
                bool valid = true;
                for (size_t k = 1; k < seq; ++k) {
                    if ((uint8_t(json[i + k]) & 0xc0u) != 0x80u) {
                        valid = false;
                        break;
                    }
                }
                if (!valid) {
                    ++i;
                    continue;
                }
                if (out.size() + seq > maxBytes) break;
                out.append(json.data() + i, seq);
                i += seq;
            }
        }
    }
    return out;
}

inline uint32_t jsonU32(std::string_view json, const char* key, uint32_t fallback = 0) {
    size_t i = findJsonValue(json, key);
    if (i == json.npos || i >= json.size()) return fallback;
    size_t end = i;
    while (end < json.size() && json[end] >= '0' && json[end] <= '9') ++end;
    if (end == i) return fallback;
    uint64_t val = 0;
    const auto p = std::from_chars(json.data() + i, json.data() + end, val);
    if (p.ec != std::errc{} || p.ptr != json.data() + end) return fallback;
    return uint32_t(std::min<uint64_t>(val, UINT32_MAX));
}

inline const char* defaultOsName() {
#if defined(__ANDROID__)
    return "Android";
#elif defined(_WIN32)
    return "Windows";
#elif defined(__APPLE__)
    return "macOS";
#else
    return "Linux";
#endif
}

inline uint32_t totalRamMiB() {
#ifdef _WIN32
    MEMORYSTATUSEX st{};
    st.dwLength = sizeof(st);
    if (GlobalMemoryStatusEx(&st))
        return uint32_t(std::min<unsigned long long>(st.ullTotalPhys >> 20, UINT32_MAX));
    return 0;
#elif defined(__APPLE__)
    uint64_t bytes = 0;
    size_t sz = sizeof(bytes);
    if (sysctlbyname("hw.memsize", &bytes, &sz, nullptr, 0) == 0)
        return uint32_t(std::min<uint64_t>(bytes >> 20, UINT32_MAX));
    return 0;
#else
    const auto mem = nagiReadFileSmall("/proc/meminfo");
    if (const auto mib = nagiParseProcKiB(mem, "MemTotal:"))
        return uint32_t(std::min<uint64_t>(*mib, UINT32_MAX));
    return 0;
#endif
}

struct DeviceProfile {
    std::string role;
    std::string name;
    std::string os;
    std::string cpu;
    std::string gpu;
    uint32_t ramTotal = 0;
    uint32_t ramAvail = 0;
    uint32_t threads = 0;
    std::string compute;
    uint32_t limit = 0;

    std::string toJson() const {
        std::string out = "{";
        out += "\"role\":\"" + jsonEscape(role, 24) + "\"";
        out += ",\"name\":\"" + jsonEscape(name, 128) + "\"";
        out += ",\"os\":\"" + jsonEscape(os, 64) + "\"";
        out += ",\"cpu\":\"" + jsonEscape(cpu, 192) + "\"";
        out += ",\"gpu\":\"" + jsonEscape(gpu, 192) + "\"";
        out += ",\"ramTotal\":" + std::to_string(ramTotal);
        out += ",\"ramAvail\":" + std::to_string(ramAvail);
        out += ",\"threads\":" + std::to_string(threads);
        out += ",\"compute\":\"" + jsonEscape(compute, 16) + "\"";
        out += ",\"limit\":" + std::to_string(limit);
        out += "}";
        return out;
    }

    static DeviceProfile fromJson(std::string_view json) {
        DeviceProfile p;
        p.role = jsonString(json, "role", 16);
        p.name = jsonString(json, "name", 96);
        p.os = jsonString(json, "os", 48);
        p.cpu = jsonString(json, "cpu", 128);
        p.gpu = jsonString(json, "gpu", 128);
        p.ramTotal = jsonU32(json, "ramTotal");
        p.ramAvail = jsonU32(json, "ramAvail");
        p.threads = jsonU32(json, "threads");
        p.compute = jsonString(json, "compute", 16);
        p.limit = jsonU32(json, "limit");
        return p;
    }
};

inline std::mutex& localProfileMutex() {
    static std::mutex m;
    return m;
}

inline DeviceProfile& storedLocalProfile() {
    static DeviceProfile p;
    return p;
}

inline void setLocalProfile(std::string_view json) {
    auto parsed = DeviceProfile::fromJson(json);
    std::lock_guard<std::mutex> lock(localProfileMutex());
    storedLocalProfile() = std::move(parsed);
}

inline DeviceProfile currentProfile(const char* role, const char* compute, uint32_t limit) {
    DeviceProfile p;
    {
        std::lock_guard<std::mutex> lock(localProfileMutex());
        p = storedLocalProfile();
    }
    p.role = role ? role : "";
    p.compute = compute ? compute : "";
    p.limit = limit;
    if (p.os.empty()) p.os = defaultOsName();
    if (p.name.empty()) p.name = p.os;
    if (!p.threads) p.threads = nagiThreads();
    if (!p.ramTotal) p.ramTotal = totalRamMiB();
    p.ramAvail = uint32_t(std::min<uint64_t>(nagiLiveAvailableMiB().value_or(0), UINT32_MAX));
    return p;
}

inline void setNonBlockingUdp(Socket fd) {
#ifdef _WIN32
    u_long one = 1;
    ioctlsocket(fd, FIONBIO, &one);
#else
    fcntl(fd, F_SETFL, O_NONBLOCK);
#endif
}

inline std::string discoverLanProviders() {
    initSockets();
    Socket fd = socket(AF_INET, SOCK_DGRAM, 0);
    if (fd == invalid) return "[]";
    struct Guard { Socket fd; ~Guard() { closeSocket(fd); } } guard{fd};
    int one = 1;
    setsockopt(fd, SOL_SOCKET, SO_BROADCAST, reinterpret_cast<const char*>(&one), sizeof(one));
    setNonBlockingUdp(fd);

    static constexpr char query[] = "NAGI_DISC_Q4";
    static constexpr size_t queryLen = 12;
    const auto targets = lanBroadcasts();
    for (const auto& t : targets) {
        sendto(fd, query, int(queryLen), 0, t.addr(), t.size());
    }

    struct Found {
        std::string ip;
        std::string name;
        std::string os;
    };
    std::vector<Found> results;
    const auto end = std::chrono::steady_clock::now() + std::chrono::milliseconds(350);
    char buf[1024];
    while (results.size() < 16) {
        const auto now = std::chrono::steady_clock::now();
        if (now >= end) break;
        const int ms = int(std::chrono::duration_cast<std::chrono::milliseconds>(end - now).count());
#ifdef _WIN32
        WSAPOLLFD pfd = {fd, POLLRDNORM, 0};
        int ready = WSAPoll(&pfd, 1, std::max(1, ms));
        if (ready <= 0) break;
#else
        pollfd pfd = {fd, POLLIN, 0};
        int ready = poll(&pfd, 1, std::max(1, ms));
        if (ready < 0 && errno == EINTR) continue;
        if (ready <= 0) break;
#endif
        sockaddr_storage from{};
        socklen_t fromLen = sizeof(from);
        int n = recvfrom(fd, buf, sizeof(buf) - 1, 0, reinterpret_cast<sockaddr*>(&from), &fromLen);
        if (n < 14 || from.ss_family != AF_INET) continue;
        buf[n] = '\0';
        std::string_view msg(buf, size_t(n));
        if (msg.compare(0, 12, "NAGI_DISC_A4") != 0) continue;
        Endpoint ep;
        std::memcpy(ep.addr(), &from, sizeof(sockaddr_in));
        ep.setPort(port);
        if (!ep.allowed()) continue;
#ifndef NAGI_WIFI_TEST
        if (assigned(ep)) continue;
#endif
        const std::string ip = ep.ip();
        if (std::any_of(results.begin(), results.end(), [&](const Found& f) { return f.ip == ip; }))
            continue;
        std::string_view payload = msg.substr(12);
        std::string name = jsonString(payload, "name", 96);
        std::string os = jsonString(payload, "os", 48);
        if (os.empty()) os = "Nagi";
        if (name.empty()) name = os;
        results.push_back({ip, std::move(name), std::move(os)});
    }

    std::string out = "[";
    for (size_t i = 0; i < results.size(); ++i) {
        if (i) out += ',';
        out += "{\"ip\":\"" + jsonEscape(results[i].ip, 45) +
               "\",\"name\":\"" + jsonEscape(results[i].name, 128) +
               "\",\"os\":\"" + jsonEscape(results[i].os, 64) + "\"}";
    }
    out += "]";
    return out;
}

} // namespace wifi
