#pragma once
#include "../compressor_contract.h"
#include "text.h"
#include <cmath>
#include <memory>
#include <stdexcept>
#include <string_view>

namespace namplivi {
enum PedalCompressorParameterSlot : uint32_t { PedalSustain=0,PedalAttack=1,PedalMixPercent=2,PedalLevelDb=3 };
inline constexpr double PedalAttackFast=0,PedalAttackSlow=1; // The plan's numbers for the choice.
// The compressor settings a pedal knob stands for. Ratio and release are a pedal's, fixed.
inline constexpr double PedalRatio=8,PedalReleaseMs=1000,PedalFastAttackMs=2,PedalSlowAttackMs=50;
// Sustain 0..10 lowers the threshold from -12 to -45 dBFS. The makeup gain cancels the reduction a
// steady tone peaking at the reference level would get, so that its level stays where it was.
inline constexpr double PedalReferenceDbfs=-18,PedalThresholdAtZeroDbfs=-12,PedalThresholdPerStepDb=-3.3;
inline NodeParameters pedalCompressorDefaults() noexcept {
    NodeParameters values{};
    values[PedalSustain]=5;values[PedalAttack]=PedalAttackFast;
    values[PedalMixPercent]=100;values[PedalLevelDb]=0;return values;
}
inline PedalCompressorParameterSlot pedalCompressorParameterSlot(std::string_view id) {
    if(id=="pedal.compressor.sustain")return PedalSustain;
    if(id=="pedal.compressor.attack")return PedalAttack;
    if(id=="pedal.compressor.mix.percent")return PedalMixPercent;
    if(id=="pedal.compressor.level.db")return PedalLevelDb;
    throw std::invalid_argument(npl::tr("Unknown pedal compressor parameter identifier."));
}
inline bool validPedalCompressorParameters(const NodeParameters& values) noexcept {
    constexpr double minimum[]{0,0,0,-24},maximum[]{10,1,100,24};
    for(uint32_t slot=0;slot<4;++slot)
        if(!std::isfinite(values[slot]) || values[slot]<minimum[slot] || values[slot]>maximum[slot])return false;
    return values[PedalAttack]==PedalAttackFast || values[PedalAttack]==PedalAttackSlow;
}
// The settings of the compressor that plays the pedal; its level is applied after it.
inline NodeParameters pedalCompressorSettings(const NodeParameters& pedal) noexcept {
    NodeParameters values=compressorDefaults();
    const double threshold=PedalThresholdAtZeroDbfs+PedalThresholdPerStepDb*pedal[PedalSustain];
    values[CompressorThresholdDb]=threshold;
    values[CompressorRatio]=PedalRatio;
    values[CompressorAttackMs]=pedal[PedalAttack]==PedalAttackSlow ? PedalSlowAttackMs : PedalFastAttackMs;
    values[CompressorReleaseMs]=PedalReleaseMs;
    values[CompressorOutputGainDb]=threshold<PedalReferenceDbfs ? (PedalReferenceDbfs-threshold)*(1-1/PedalRatio) : 0;
    values[CompressorMixPercent]=pedal[PedalMixPercent];
    return values;
}
}

namespace namplivi::effects {
// Implemented in effects/pedal_compressor.cpp, on createCompressor: the same preparation limits,
// detector, mix law and 5 ms ramps, with the settings of pedalCompressorSettings. The level,
// PedalLevelDb -24..24 dB, multiplies the mixed output and ramps over the same 5 ms.
// PedalSustain 0..10 (default 5), PedalAttack fast 0 or slow 1 (fast), PedalMixPercent 0..100
// (100), PedalLevelDb (0). latencyFrames()==0; no allocation, lock or I/O in process.
std::unique_ptr<ProcessingNode> createPedalCompressor(const PrepareSpec&,const NodeParameters& initial);
}
