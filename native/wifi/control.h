#pragma once
#include <cstddef>
#include <string>

// One job per inference process. Set once from the private job pipe or
// the Android service's JNI argument before starting engine threads.
inline std::string& nagiWifiPeers() {
    static std::string peers;
    return peers;
}
// Four codes with optional ts: prefix, numeric IP, slash and 256-bit session key, separated by spaces.
constexpr std::size_t nagiMaxWifiConfig = 4*(3+45+1+64) + 3;

std::string nagiWifiControl(const std::string& command);
