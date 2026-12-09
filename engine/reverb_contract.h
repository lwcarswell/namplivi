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
// An instance holds the lines of its four types, so that a change of type needs no allocation.
inline constexpr uint64_t ReverbInstanceMemoryBytes=4ULL*1024*1024;
inline constexpr uint64_t ReverbMaximumPlanMemoryBytes=32*ReverbInstanceMemoryBytes;
inline constexpr uint64_t ReverbMaximumLiveMemoryBytes=64*ReverbInstanceMemoryBytes;
enum ReverbType : uint32_t { ReverbDigital=0,ReverbRoom=1,ReverbPlate=2,ReverbSpring=3 };
inline constexpr uint32_t ReverbTypeCount=4;
inline constexpr uint64_t ReverbPreparationReserveBytes=65536;
inline NodeParameters reverbDefaults() noexcept {
    NodeParameters values{};values[ReverbDecayPercent]=values[ReverbDampingPercent]=50;
    values[ReverbMixPercent]=25;values[ReverbWidthPercent]=100;return values;
}
inline ReverbParameterSlot reverbParameterSlot(std::string_view id) {
    if(id=="reverb.decay.percent")return ReverbDecayPercent;
    if(id=="reverb.damping.percent")return ReverbDampingPercent;
    if(id=="reverb.mix.percent")return ReverbMixPercent;
    if(id=="reverb.type")return ReverbTypeIndex;
    if(id=="reverb.width.percent")return ReverbWidthPercent;
    throw std::invalid_argument(npl::tr("Unknown reverb parameter identifier."));
}
inline bool validReverbParameters(const NodeParameters& values) noexcept {
    for(auto slot:{ReverbDecayPercent,ReverbDampingPercent,ReverbMixPercent,ReverbWidthPercent})
        if(!std::isfinite(values[slot]) || values[slot]<0 || values[slot]>100)return false;
    const double type=values[ReverbTypeIndex];
    return type>=0 && type<ReverbTypeCount && std::floor(type)==type;
}
// Topology only, no signal processing. First eight lengths are combs,
// last four diffusion cells, in their fixed order. A mono input renders both networks too:
// the reverb always gives two channels.
inline std::array<std::array<uint32_t,12>,2> reverbLineLengths(const PrepareSpec& spec) {
    if(!std::isfinite(spec.sampleRate) || spec.sampleRate<8000 || spec.sampleRate>192000
        || spec.maxBlockFrames<32 || spec.maxBlockFrames>MaxBlockFrames || spec.channels<1 || spec.channels>2)
        throw std::invalid_argument(npl::tr("Invalid reverb preparation."));
    constexpr std::array<uint32_t,12> tunings{1116,1188,1277,1356,1422,1491,1557,1617,556,441,341,225};
    const auto rate=static_cast<uint64_t>(std::floor(spec.sampleRate));
    std::array<std::array<uint32_t,12>,2> lengths{};
    for(uint32_t c=0;c<2;++c)for(std::size_t i=0;i<tunings.size();++i)
        lengths[c][i]=static_cast<uint32_t>(rate*(tunings[i]+23*c)/44100);
    return lengths;
}
// Dattorro's plate (1997), at its reference rate.
inline constexpr double PlateReferenceRate=29761,PlateExcursion=16;
inline constexpr std::array<uint32_t,4> PlateDiffusers{142,107,379,277};
inline constexpr std::array<uint32_t,2> PlateModulated{672,908};
// Left first delay, left allpass, left second delay, right first delay, right allpass, right second delay.
inline constexpr std::array<uint32_t,6> PlateTank{4453,1800,3720,4217,2656,3163};
// The room: a line of early reflections, then eight lines fed back through a Hadamard matrix.
inline constexpr double RoomEarlyMs=40,RoomPredelayMs=10;
inline constexpr std::array<double,8> RoomLinesMs{23.1,27.7,31.9,36.7,41.3,45.1,51.7,57.3};
// The spring, per channel: a loop of dispersive allpasses for the chirps, another for the highs.
inline constexpr std::array<double,2> SpringLowMs{50,53.5},SpringHighMs{21,22.7};
inline constexpr uint32_t SpringStages=80,SpringHighStages=40;
inline constexpr double SpringTransitionHz=4400;
struct ReverbLayout {
    std::array<uint32_t,4> plateDiffusers{};
    std::array<uint32_t,2> plateModulated{};
    std::array<uint32_t,6> plateTank{};
    double plateScale=1,plateExcursion=0;
    uint32_t roomEarly=0;
    std::array<uint32_t,8> roomLines{};
    std::array<uint32_t,2> springLow{},springHigh{};
    uint32_t springStretch=1;
    // Doubles of the lines of the room, the plate and the spring.
    uint64_t doubles=0;
};
inline uint32_t reverbSamples(double milliseconds,double rate) {
    return std::max<uint32_t>(1,static_cast<uint32_t>(std::floor(milliseconds*rate/1000)));
}
inline ReverbLayout reverbLayout(const PrepareSpec& spec) {
    reverbLineLengths(spec); // Validates the preparation.
    ReverbLayout l;const double rate=spec.sampleRate;
    l.plateScale=rate/PlateReferenceRate;l.plateExcursion=PlateExcursion*l.plateScale;
    const auto plate=[&](uint32_t reference) {return std::max<uint32_t>(1,static_cast<uint32_t>(std::floor(reference*l.plateScale)));};
    for(size_t i=0;i<4;++i)l.plateDiffusers[i]=plate(PlateDiffusers[i]);
    // Room for the excursion and the interpolation's second sample.
    for(size_t i=0;i<2;++i)l.plateModulated[i]=plate(PlateModulated[i])+static_cast<uint32_t>(std::ceil(l.plateExcursion))+2;
    for(size_t i=0;i<6;++i)l.plateTank[i]=plate(PlateTank[i]);
    l.roomEarly=reverbSamples(RoomEarlyMs,rate)+1;
    for(size_t i=0;i<8;++i)l.roomLines[i]=reverbSamples(RoomLinesMs[i],rate);
    for(size_t c=0;c<2;++c) {l.springLow[c]=reverbSamples(SpringLowMs[c],rate);l.springHigh[c]=reverbSamples(SpringHighMs[c],rate);}
    l.springStretch=std::max<uint32_t>(1,static_cast<uint32_t>(std::lround(rate/(2*SpringTransitionHz))));
    uint64_t count=l.roomEarly;
    for(auto n:l.plateDiffusers)count+=n;
    for(auto n:l.plateModulated)count+=n;
    for(auto n:l.plateTank)count+=n;
    for(auto n:l.roomLines)count+=n;
    for(uint32_t c=0;c<2;++c)count+=l.springLow[c]+l.springHigh[c]+uint64_t(SpringStages)*l.springStretch;
    l.doubles=count;
    return l;
}
inline uint64_t reverbDigitalBytes(const PrepareSpec& spec) {
    uint64_t count=0;
    for(const auto& channel:reverbLineLengths(spec))for(auto length:channel)count+=length;
    return count*sizeof(double);
}
// The lines of the four types together.
inline uint64_t reverbLineBytes(const PrepareSpec& spec) {
    return reverbDigitalBytes(spec)+reverbLayout(spec).doubles*sizeof(double);
}
inline void admitReverbPlanMemory(uint64_t& bytes) {
    if(bytes>ReverbMaximumPlanMemoryBytes-ReverbInstanceMemoryBytes)
        throw std::invalid_argument(npl::tr("Reverb memory of the plan over budget."));
    bytes+=ReverbInstanceMemoryBytes;
}
struct ReverbMemoryBudget {uint64_t used=0;}; // One Engine; control thread only.
class ReverbMemoryLease {
    std::shared_ptr<ReverbMemoryBudget> budget;
public:
    explicit ReverbMemoryLease(std::shared_ptr<ReverbMemoryBudget> owner):budget(std::move(owner)) {
        if(!budget || budget->used>ReverbMaximumLiveMemoryBytes-ReverbInstanceMemoryBytes)
            throw std::invalid_argument(npl::tr("Memory of the reverbs in flight over budget."));
        budget->used+=ReverbInstanceMemoryBytes;
    }
    ~ReverbMemoryLease() {budget->used-=ReverbInstanceMemoryBytes;}
    ReverbMemoryLease(const ReverbMemoryLease&)=delete;
    ReverbMemoryLease& operator=(const ReverbMemoryLease&)=delete;
};
struct PreparedReverb {
    // Destruction order: processor first, reservation last. No audio ownership.
    std::shared_ptr<ReverbMemoryLease> memory;
    std::unique_ptr<ProcessingNode> processor;
};
// Specific reverb admission seam. Real factory must also check its concrete
// sizeof + line bytes + preparation reserve <= 1 MiB, then measure allocation.
// Local factory test doubles do not enable the production feature.
template<class Factory> PreparedReverb prepareReverb(const PrepareSpec& spec,const NodeParameters& values,
    const std::shared_ptr<ReverbMemoryBudget>& budget,Factory factory) {
    if(reverbLineBytes(spec)>ReverbInstanceMemoryBytes-ReverbPreparationReserveBytes || !validReverbParameters(values))
        throw std::invalid_argument(npl::tr("Invalid reverb parameters or memory requirement."));
    PreparedReverb result;result.memory=std::make_shared<ReverbMemoryLease>(budget);
    result.processor=factory(spec,values);
    if(!result.processor || result.processor->latencyFrames()!=0)
        throw std::invalid_argument(npl::tr("Reverb factory returned no processor or nonzero algorithmic latency."));
    return result;
}
}
