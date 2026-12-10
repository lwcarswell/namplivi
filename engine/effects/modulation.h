#pragma once
#include "../processing_node.h"
#include "text.h"
#include <cmath>
#include <memory>
#include <stdexcept>
#include <string_view>

// The modulation block: chorus, three-voice chorus, flanger, phaser, vibrato and tremolo, written for this
// project from textbook circuits and published models (references in modulation.cpp).
namespace namplivi {
enum ModulationType : uint32_t { ModulationChorus=0,ModulationThreeVoiceChorus=1,ModulationFlanger=2,ModulationPhaser=3,ModulationVibrato=4,
    ModulationOpticalTremolo=5,ModulationBiasTremolo=6,ModulationHarmonicTremolo=7 };
inline constexpr uint32_t ModulationParameterCount=11;
inline constexpr double ModulationPhaserStages[]{4,6,8,12};

inline NodeParameters modulationDefaults() noexcept {
    NodeParameters values{};
    values[ModulationTypeIndex]=ModulationChorus;values[ModulationRateHz]=.8;values[ModulationDepthPercent]=50;
    values[ModulationMixPercent]=50;values[ModulationFeedbackPercent]=0;values[ModulationManualMs]=2;
    values[ModulationStagesIndex]=0;values[ModulationWidthPercent]=100;
    values[ModulationAgePercent]=50;values[ModulationDrivePercent]=25;values[ModulationCompanderPercent]=50;
    return values;
}
inline ModulationParameterSlot modulationParameterSlot(std::string_view id) {
    if(id=="modulation.type")return ModulationTypeIndex;
    if(id=="modulation.rate.hz")return ModulationRateHz;
    if(id=="modulation.depth.percent")return ModulationDepthPercent;
    if(id=="modulation.mix.percent")return ModulationMixPercent;
    if(id=="modulation.feedback.percent")return ModulationFeedbackPercent;
    if(id=="modulation.manual.ms")return ModulationManualMs;
    if(id=="modulation.stages")return ModulationStagesIndex;
    if(id=="modulation.width.percent")return ModulationWidthPercent;
    if(id=="modulation.age.percent")return ModulationAgePercent;
    if(id=="modulation.drive.percent")return ModulationDrivePercent;
    if(id=="modulation.compander.percent")return ModulationCompanderPercent;
    throw std::invalid_argument(npl::tr("Unknown modulation parameter identifier."));
}
inline bool validModulationParameters(const NodeParameters& values) noexcept {
    constexpr double minimum[ModulationParameterCount]{0,.05,0,0,-95,.2,0,0,0,0,0};
    constexpr double maximum[ModulationParameterCount]{7,10,100,100,95,10,3,100,100,100,100};
    for(uint32_t slot=0;slot<ModulationParameterCount;++slot)
        if(!std::isfinite(values[slot]) || values[slot]<minimum[slot] || values[slot]>maximum[slot])return false;
    for(const auto slot:{ModulationTypeIndex,ModulationStagesIndex})
        if(values[slot]!=std::floor(values[slot]))return false;
    return true;
}
// The two choruses render two channels, a stereo image of their voices; the other types
// keep the channels they receive. A change between the two needs a new plan.
inline uint32_t modulationChannels(const NodeParameters& values,uint32_t input) noexcept {
    return values[ModulationTypeIndex]==ModulationChorus || values[ModulationTypeIndex]==ModulationThreeVoiceChorus ? 2 : input;
}
}

namespace namplivi::effects {
// Implemented in effects/modulation.cpp. 8..192 kHz, 32..256 frames; prepared with the channels it
// renders (modulationChannels), it reads one or two. latencyFrames()==0. No allocation, lock or I/O
// in process: the delay lines are allocated here.
std::unique_ptr<ProcessingNode> createModulation(const PrepareSpec&,const NodeParameters& initial);
}
