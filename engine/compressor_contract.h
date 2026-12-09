#pragma once
#include "processing_node.h"
#include "text.h"
#include <bit>
#include <cmath>
#include <memory>
#include <stdexcept>
#include <string_view>
#include <utility>

namespace namplivi {
inline constexpr uint64_t CompressorInstanceMemoryBytes=64ULL*1024;
inline constexpr uint64_t CompressorMaximumPlanMemoryBytes=2ULL*1024*1024;
inline constexpr uint64_t CompressorMaximumLiveMemoryBytes=4ULL*1024*1024;
inline constexpr uint64_t CompressorPreparationReserveBytes=32768;
inline constexpr uint64_t CompressorScratchBytes=2ULL*MaxBlockFrames*sizeof(double);
inline NodeParameters compressorDefaults() noexcept {
    NodeParameters values{};
    values[CompressorThresholdDb]=-18;values[CompressorRatio]=4;
    values[CompressorAttackMs]=10;values[CompressorReleaseMs]=100;
    values[CompressorOutputGainDb]=0;values[CompressorMixPercent]=100;return values;
}
inline CompressorParameterSlot compressorParameterSlot(std::string_view id) {
    if(id=="compressor.threshold.db")return CompressorThresholdDb;
    if(id=="compressor.ratio")return CompressorRatio;
    if(id=="compressor.attack.ms")return CompressorAttackMs;
    if(id=="compressor.release.ms")return CompressorReleaseMs;
    if(id=="compressor.output.gain.db")return CompressorOutputGainDb;
    if(id=="compressor.mix.percent")return CompressorMixPercent;
    throw std::invalid_argument(npl::tr("Unknown compressor parameter identifier."));
}
inline bool validCompressorParameters(const NodeParameters& values) noexcept {
    // DAZ can compare a positive subnormal as zero. The upper threshold bound
    // is exactly zero, so reject every positive nonzero bit pattern first.
    // Both signed zeros remain valid; ordinary bounds below handle other slots.
    const auto thresholdBits=std::bit_cast<uint64_t>(values[CompressorThresholdDb]);
    if(thresholdBits!=0 && (thresholdBits&(uint64_t{1}<<63))==0)return false;
    constexpr std::array<double,6> minimum{-60,1,.1,10,-24,0},maximum{0,20,100,2000,24,100};
    for(std::size_t slot=0;slot<minimum.size();++slot)
        if(!std::isfinite(values[slot]) || values[slot]<minimum[slot] || values[slot]>maximum[slot])return false;
    return true;
}
inline bool validCompressorPreparation(const PrepareSpec& spec) noexcept {
    return std::isfinite(spec.sampleRate) && spec.sampleRate>=8000 && spec.sampleRate<=192000
        && spec.maxBlockFrames>=32 && spec.maxBlockFrames<=MaxBlockFrames && spec.channels>=1 && spec.channels<=2;
}
inline void admitCompressorPlanMemory(uint64_t& bytes) {
    if(bytes>CompressorMaximumPlanMemoryBytes-CompressorInstanceMemoryBytes)
        throw std::invalid_argument(npl::tr("Compressor memory of the plan over budget."));
    bytes+=CompressorInstanceMemoryBytes;
}
struct CompressorMemoryBudget {uint64_t used=0;}; // One Engine; control thread only.
class CompressorMemoryLease {
    std::shared_ptr<CompressorMemoryBudget> budget;
public:
    explicit CompressorMemoryLease(std::shared_ptr<CompressorMemoryBudget> owner):budget(std::move(owner)) {
        if(!budget || budget->used>CompressorMaximumLiveMemoryBytes-CompressorInstanceMemoryBytes)
            throw std::invalid_argument(npl::tr("Memory of the compressors in flight over budget."));
        budget->used+=CompressorInstanceMemoryBytes;
    }
    ~CompressorMemoryLease() {budget->used-=CompressorInstanceMemoryBytes;}
    CompressorMemoryLease(const CompressorMemoryLease&)=delete;
    CompressorMemoryLease& operator=(const CompressorMemoryLease&)=delete;
};
struct PreparedCompressor {
    // Destruction order: processor first, reservation last. No audio ownership.
    std::shared_ptr<CompressorMemoryLease> memory;
    std::unique_ptr<ProcessingNode> processor;
};
// Specific admission only: the real factory must check concrete sizeof
// including its 4096-byte fixed scratch + 32768 preparation reserve <= 65536.
// Named test doubles exercise admission without enabling a production feature.
template<class Factory> PreparedCompressor prepareCompressor(const PrepareSpec& spec,const NodeParameters& values,
    const std::shared_ptr<CompressorMemoryBudget>& budget,Factory factory) {
    if(!validCompressorPreparation(spec) || !validCompressorParameters(values))
        throw std::invalid_argument(npl::tr("Invalid compressor preparation or parameters."));
    PreparedCompressor result;result.memory=std::make_shared<CompressorMemoryLease>(budget);
    result.processor=factory(spec,values);
    if(!result.processor || result.processor->latencyFrames()!=0)
        throw std::invalid_argument(npl::tr("Compressor factory returned no processor or nonzero algorithmic latency."));
    return result;
}
}
