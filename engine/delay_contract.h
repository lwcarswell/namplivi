#pragma once
#include "processing_node.h"
#include "text.h"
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
inline NodeParameters delayDefaults() noexcept {
    NodeParameters values{};values[DelayTimeMs]=400;values[DelayFeedbackPercent]=values[DelayMixPercent]=25;
    values[DelayWidthPercent]=100;values[DelaySpreadMs]=20;return values;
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
    throw std::invalid_argument(npl::tr("Unknown delay parameter identifier."));
}
inline bool validDelayParameters(const NodeParameters& values) noexcept {
    const auto flag=[](double value) {return value==0 || value==1;};
    const double mode=values[DelayModeIndex];
    return std::isfinite(values[DelayTimeMs]) && values[DelayTimeMs]>=1 && values[DelayTimeMs]<=DelayMaximumTimeMs
        && std::isfinite(values[DelayFeedbackPercent]) && values[DelayFeedbackPercent]>=0 && values[DelayFeedbackPercent]<=95
        && std::isfinite(values[DelayMixPercent]) && values[DelayMixPercent]>=0 && values[DelayMixPercent]<=100
        && mode>=0 && mode<DelayModeCount && std::floor(mode)==mode
        && std::isfinite(values[DelayWidthPercent]) && values[DelayWidthPercent]>=0 && values[DelayWidthPercent]<=100
        && values[DelaySpreadMs]>=0 && values[DelaySpreadMs]<=DelayMaximumSpreadMs && std::floor(values[DelaySpreadMs])==values[DelaySpreadMs]
        && flag(values[DelayRightFirst]) && flag(values[DelayRightAhead]);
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
