#pragma once
#include "../processing_node.h"
#include "text.h"
#include <cmath>
#include <memory>
#include <stdexcept>
#include <string_view>

namespace namplivi {
inline NodeParameters noiseGateDefaults() noexcept {
    NodeParameters values{};
    values[NoiseGateThresholdDb]=-80;values[NoiseGateReleaseMs]=50;
    values[NoiseGateHoldMs]=20;values[NoiseGateRangeDb]=80;return values;
}
inline NoiseGateParameterSlot noiseGateParameterSlot(std::string_view id) {
    if(id=="gate.threshold.db")return NoiseGateThresholdDb;
    if(id=="gate.release.ms")return NoiseGateReleaseMs;
    if(id=="gate.hold.ms")return NoiseGateHoldMs;
    if(id=="gate.range.db")return NoiseGateRangeDb;
    throw std::invalid_argument(npl::tr("Unknown noise gate parameter identifier."));
}
inline bool validNoiseGateParameters(const NodeParameters& values) noexcept {
    constexpr double minimum[]{-100,5,0,20},maximum[]{0,500,200,80};
    for(uint32_t slot=0;slot<4;++slot)
        if(!std::isfinite(values[slot]) || values[slot]<minimum[slot] || values[slot]>maximum[slot])return false;
    return true;
}
}

namespace namplivi::effects {
// Implemented in effects/noise_gate.cpp. 8..192 kHz, 32..256 frames, one or two channels, each
// gated on its own, latencyFrames()==0. NoiseGateThresholdDb -100..0 (default -80),
// NoiseGateReleaseMs 5..500 (50), NoiseGateHoldMs 0..200 (20), NoiseGateRangeDb 20..80 (80).
// The detector hears the input band-passed to 80 Hz..5 kHz; the gate opens at the threshold and
// starts closing once the detector has stayed the hold time 5 dB below it. Closed, the gain
// follows the cube of the detector over the threshold, never under -range dB.
// No allocation, lock or I/O in process.
std::unique_ptr<ProcessingNode> createNoiseGate(const PrepareSpec&,const NodeParameters& initial);
}
