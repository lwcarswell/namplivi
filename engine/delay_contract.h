#pragma once
#include "processing_node.h"
#include "text.h"
#include <algorithm>
#include <array>
#include <cmath>
#include <memory>
#include <stdexcept>
#include <string_view>
#include <utility>

namespace namplivi {
// A line holds the longest time plus the longest spread, on each side.
inline constexpr uint64_t DelayInstanceMemoryBytes=12ULL*1024*1024;
inline constexpr uint64_t DelayMaximumPlanMemoryBytes=32*DelayInstanceMemoryBytes;
inline constexpr uint64_t DelayMaximumLiveMemoryBytes=64*DelayInstanceMemoryBytes;
inline constexpr double DelayMaximumTimeMs=2000,DelayMaximumSpreadMs=1000;
enum DelayMode : uint32_t { DelayNormal=0,DelayPingPong=1,DelayOffset=2 };
inline constexpr uint32_t DelayModeCount=3;
// Tempo sync's note values, in quarter notes: whole, dotted half, half, half triplet, and so on to
// the thirty-second.
inline constexpr std::array<double,14> DelayDivisionBeats{4,3,2,4./3,1.5,1,2./3,.75,.5,1./3,.375,.25,1./6,.125};
inline constexpr double DelayMinimumTempo=20,DelayMaximumTempo=300;
// The EQ's ends: a cut at its end, or a band at 0 dB, leaves the sound as is.
inline constexpr double DelayLowCutOff=20,DelayHighCutOff=20000;
inline NodeParameters delayDefaults() noexcept {
    NodeParameters values{};values[DelayTimeMs]=400;values[DelayFeedbackPercent]=values[DelayMixPercent]=25;
    values[DelayWidthPercent]=100;values[DelaySpreadMs]=20;
    values[DelayDivision]=5;values[DelayTempoBpm]=120;
    values[DelayLowCutHz]=DelayLowCutOff;values[DelayHighCutHz]=DelayHighCutOff;
    values[DelayLowShelfHz]=200;values[DelayMidHz]=1000;values[DelayMidQ]=.7;values[DelayHighShelfHz]=4000;
    return values;
}
// The time the delay plays: its own, or the note value at the host's tempo, else at its own.
inline double delayTimeMs(const NodeParameters& values,double hostTempo) noexcept {
    if(values[DelaySync]==0)return values[DelayTimeMs];
    const double tempo=std::isfinite(hostTempo) && hostTempo>=DelayMinimumTempo && hostTempo<=DelayMaximumTempo*4
        ? hostTempo : values[DelayTempoBpm];
    const double ms=DelayDivisionBeats[static_cast<size_t>(values[DelayDivision])]*60000/tempo;
    return std::clamp(ms,1.,DelayMaximumTimeMs);
}
inline DelayParameterSlot delayParameterSlot(std::string_view id) {
    if(id=="delay.time.ms")return DelayTimeMs;
    if(id=="delay.feedback.percent")return DelayFeedbackPercent;
    if(id=="delay.mix.percent")return DelayMixPercent;
    if(id=="delay.mode")return DelayModeIndex;
    if(id=="delay.width.percent")return DelayWidthPercent;
    if(id=="delay.right.first")return DelayRightFirst;
    if(id=="delay.spread.ms")return DelaySpreadMs;
    if(id=="delay.right.ahead")return DelayRightAhead;
    if(id=="delay.sync")return DelaySync;
    if(id=="delay.division")return DelayDivision;
    if(id=="delay.tempo.bpm")return DelayTempoBpm;
    if(id=="delay.lowcut.hz")return DelayLowCutHz;
    if(id=="delay.highcut.hz")return DelayHighCutHz;
    if(id=="delay.low.hz")return DelayLowShelfHz;
    if(id=="delay.low.db")return DelayLowShelfDb;
    if(id=="delay.mid.hz")return DelayMidHz;
    if(id=="delay.mid.db")return DelayMidDb;
    if(id=="delay.mid.q")return DelayMidQ;
    if(id=="delay.high.hz")return DelayHighShelfHz;
    if(id=="delay.high.db")return DelayHighShelfDb;
    if(id=="delay.model.input.db")return DelayModelInputDb;
    if(id=="delay.model.output.db")return DelayModelOutputDb;
    throw std::invalid_argument(npl::tr("Unknown delay parameter identifier."));
}
inline bool validDelayParameters(const NodeParameters& values) noexcept {
    const auto flag=[](double value) {return value==0 || value==1;};
    const auto within=[](double value,double low,double high) {return std::isfinite(value) && value>=low && value<=high;};
    const double mode=values[DelayModeIndex];
    return std::isfinite(values[DelayTimeMs]) && values[DelayTimeMs]>=1 && values[DelayTimeMs]<=DelayMaximumTimeMs
        && std::isfinite(values[DelayFeedbackPercent]) && values[DelayFeedbackPercent]>=0 && values[DelayFeedbackPercent]<=95
        && std::isfinite(values[DelayMixPercent]) && values[DelayMixPercent]>=0 && values[DelayMixPercent]<=100
        && mode>=0 && mode<DelayModeCount && std::floor(mode)==mode
        && std::isfinite(values[DelayWidthPercent]) && values[DelayWidthPercent]>=0 && values[DelayWidthPercent]<=100
        && values[DelaySpreadMs]>=0 && values[DelaySpreadMs]<=DelayMaximumSpreadMs && std::floor(values[DelaySpreadMs])==values[DelaySpreadMs]
        && flag(values[DelayRightFirst]) && flag(values[DelayRightAhead])
        && flag(values[DelaySync]) && values[DelayDivision]>=0 && values[DelayDivision]<DelayDivisionBeats.size()
        && std::floor(values[DelayDivision])==values[DelayDivision]
        && within(values[DelayTempoBpm],DelayMinimumTempo,DelayMaximumTempo)
        && within(values[DelayLowCutHz],DelayLowCutOff,1000) && within(values[DelayHighCutHz],1000,DelayHighCutOff)
        && within(values[DelayLowShelfHz],50,500) && within(values[DelayLowShelfDb],-12,12)
        && within(values[DelayMidHz],200,5000) && within(values[DelayMidDb],-12,12) && within(values[DelayMidQ],.3,4)
        && within(values[DelayHighShelfHz],1000,10000) && within(values[DelayHighShelfDb],-12,12)
        && within(values[DelayModelInputDb],-24,24) && within(values[DelayModelOutputDb],-24,24);
}
// The channels a delay renders: Ping-pong and Offset make stereo out of mono; Normal keeps the input's.
inline uint32_t delayChannels(const NodeParameters& values,uint32_t input) noexcept {
    return values[DelayModeIndex]==DelayNormal ? input : 2;
}
inline uint64_t delayLineBytes(const PrepareSpec& spec) {
    if(!std::isfinite(spec.sampleRate) || spec.sampleRate<8000 || spec.sampleRate>192000
        || spec.maxBlockFrames<32 || spec.maxBlockFrames>MaxBlockFrames || spec.channels<1 || spec.channels>2)
        throw std::invalid_argument(npl::tr("Invalid delay preparation."));
    return (static_cast<uint64_t>(std::ceil((DelayMaximumTimeMs+DelayMaximumSpreadMs)/1000*spec.sampleRate))+2)*spec.channels*sizeof(double);
}
inline void admitDelayPlanMemory(uint64_t& bytes) {
    if(bytes>DelayMaximumPlanMemoryBytes-DelayInstanceMemoryBytes)throw std::invalid_argument(npl::tr("Delay memory of the plan over budget."));
    bytes+=DelayInstanceMemoryBytes;
}
struct DelayMemoryBudget {uint64_t used=0;}; // One Engine; control thread only.
class DelayMemoryLease {
    std::shared_ptr<DelayMemoryBudget> budget;
public:
    explicit DelayMemoryLease(std::shared_ptr<DelayMemoryBudget> owner):budget(std::move(owner)) {
        if(!budget || budget->used>DelayMaximumLiveMemoryBytes-DelayInstanceMemoryBytes)
            throw std::invalid_argument(npl::tr("Delay memory of the instances in flight over budget."));
        budget->used+=DelayInstanceMemoryBytes;
    }
    ~DelayMemoryLease() {budget->used-=DelayInstanceMemoryBytes;}
    DelayMemoryLease(const DelayMemoryLease&)=delete;
    DelayMemoryLease& operator=(const DelayMemoryLease&)=delete;
};
struct PreparedDelay {
    // Destruction order: processor first, reservation last. No audio ownership.
    std::shared_ptr<DelayMemoryLease> memory;
    std::unique_ptr<ProcessingNode> processor;
};
// Specific delay admission seam. Production passes createDelay; contract tests
// may pass explicitly named test doubles without exporting a Delay capability.
template<class Factory> PreparedDelay prepareDelay(const PrepareSpec& spec,const NodeParameters& values,
    const std::shared_ptr<DelayMemoryBudget>& budget,Factory factory) {
    if(delayLineBytes(spec)>DelayInstanceMemoryBytes || !validDelayParameters(values))
        throw std::invalid_argument(npl::tr("Invalid delay parameters or memory requirement."));
    PreparedDelay result;result.memory=std::make_shared<DelayMemoryLease>(budget);
    result.processor=factory(spec,values);
    if(!result.processor || result.processor->latencyFrames()!=0)
        throw std::invalid_argument(npl::tr("Delay factory returned no processor or nonzero algorithmic latency."));
    return result;
}
}
