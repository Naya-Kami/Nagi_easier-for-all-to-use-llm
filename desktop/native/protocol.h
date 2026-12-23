#pragma once
#include "wifi/control.h"

#include <cstdio>
#include <cstdlib>
#include <iostream>
#include <string>
#include <utility>
#include <vector>

#ifdef _WIN32
#include <fcntl.h>
#include <io.h>
#endif

inline void nagiBinaryStdio() {
#ifdef _WIN32
    _setmode(_fileno(stdin), _O_BINARY);
    _setmode(_fileno(stdout), _O_BINARY);
#endif
}

struct NagiJobField {
    std::string key;
    std::string value;
};

inline bool readJobFields(std::istream& in, std::vector<NagiJobField>& fields) {
    std::string line;
    bool receivedWifi = false;
    while (std::getline(in, line)) {
        if (!line.empty() && line.back() == '\r') line.pop_back();
        if (line == "END") return true;
        if (fields.size() >= 1024) return false;
        size_t eq = line.find('=');
        if (eq == std::string::npos || eq == 0) return false;
        std::string key = line.substr(0, eq);
        std::string lenStr = line.substr(eq + 1);
        if (lenStr.empty()) return false;
        for (unsigned char c : lenStr) {
            if (c < '0' || c > '9') return false;
        }
        char* endp = nullptr;
        unsigned long long len = std::strtoull(lenStr.c_str(), &endp, 10);
        if (!endp || *endp != '\0' || len > 16ULL * 1024ULL * 1024ULL) return false;
        if (key == "wifi" && (receivedWifi || len > nagiMaxWifiConfig)) return false;
        std::string val(static_cast<size_t>(len), '\0');
        if (len > 0) {
            in.read(&val[0], static_cast<std::streamsize>(len));
            if (in.gcount() != static_cast<std::streamsize>(len)) return false;
        }
        int nl = in.get();
        if (nl == '\r') nl = in.get();
        if (nl != '\n') return false;
        if (key == "wifi") {
            nagiWifiPeers() = std::move(val);
            receivedWifi = true;
            continue;
        }
        fields.push_back({std::move(key), std::move(val)});
    }
    return false;
}
