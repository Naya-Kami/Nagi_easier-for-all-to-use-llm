#pragma once
#include "planner.h"

namespace wifi {
// All supported ABIs use little-endian IEEE floats and GGUF block layouts.
// No graph, pointers, offsets, filenames or executable operations cross the LAN.
// The fields are slot, type, inner width, output width, columns, mapping number.
using Request = std::array<uint32_t, 6>;
constexpr Request probe{maxSlots+1};
constexpr Request refresh{maxSlots+2};
constexpr Request releaseMapping(uint32_t id) { return {maxSlots, 0, 0, 0, 0, id}; }
constexpr Request releaseSlot(uint32_t slot, uint32_t id) { return {maxSlots+3, slot, 0, 0, 0, id}; }
using Offer = std::array<uint32_t, 2>; // accept, CPU prefix rows

constexpr uint32_t protocolVersion = 0x4e470004;
constexpr uint8_t modePairControl = 1;
constexpr uint8_t modeCompute = 2;
constexpr uint8_t modeControlReconnect = 3;
constexpr uint8_t frameInfo = 1;
constexpr uint8_t framePing = 2;
constexpr uint8_t framePong = 3;
constexpr uint8_t frameBye = 4;
constexpr size_t maxFrameBytes = 8192;

// Aggregate resources and timings only. A recoverable GPU error retires
// exactly one slot. The receiver must ignore its incomplete output.
struct Report {
    uint32_t ramKiB, vramKiB, budgetKiB;
    uint32_t cpuRate, gpuRate, elapsedUs;
    uint32_t retryCpu;
};
constexpr size_t headerFloats = sizeof(Report)/sizeof(float);
static_assert(sizeof(Report) == 7*sizeof(float) && sizeof(float) == 4);
} // namespace wifi
