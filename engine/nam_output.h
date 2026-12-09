#pragma once
#include "processing_node.h"
#include "text.h"
#include "gain.h"
#include "nam_meter.h"
#include <optional>
#include <stdexcept>

namespace namplivi {
enum class NormalizationAvailability : uint32_t { Available=0,ModelNotPrepared=1,LoudnessUnknown=2,CorrectionOutOfRange=3 };
struct ModelLevels {
    std::optional<double> loudness,inputLevel,outputLevel;
};
struct NormalizationInfo {
    NormalizationAvailability availability=NormalizationAvailability::ModelNotPrepared;
    std::optional<double> loudness,correction;
};
inline NormalizationInfo normalizationInfo(const std::optional<ModelLevels>& model) {
    if(!model)return {};
    if(!model->loudness)return {NormalizationAvailability::LoudnessUnknown,{},{}};
    const double value=*model->loudness;
    if(!std::isfinite(value))throw std::invalid_argument(npl::tr("NAM loudness not finite."));
    const double correction=-18-value;
    if(correction< -60 || correction>60 || !std::isfinite(correction))
        return {NormalizationAvailability::CorrectionOutOfRange,value,{}};
    return {NormalizationAvailability::Available,value,correction};
}
// Control-only derivation. The public JSON schema never accepts OutputCoefficient.
inline void prepareOutputParameters(NodeParameters& values,const NormalizationInfo& info,bool active) {
    const bool normalized=values[OutputMode]==1;
    if(normalized && active && info.availability!=NormalizationAvailability::Available)
        throw std::invalid_argument(info.availability==NormalizationAvailability::CorrectionOutOfRange
            ? npl::tr("Normalization correction out of range (-60 to +60 dB).")
            : npl::tr("Normalization unavailable: the prepared model gives no known loudness."));
    const double correction=normalized && info.correction ? *info.correction : 0;
    const double total=values[OutputGainDb]+correction;
    if(!std::isfinite(total) || total< -100 || total>100)throw std::invalid_argument(npl::tr("Total NAM output gain out of range."));
    values[OutputCoefficient]=std::pow(10.0,total/20);
    if(!std::isfinite(values[OutputCoefficient]))throw std::invalid_argument(npl::tr("NAM output coefficient not finite."));
}
class NamOutputStage final : public ProcessingNode {
    static PrepareSpec checked(PrepareSpec spec) {
        if(!std::isfinite(spec.sampleRate) || spec.sampleRate<8000 || spec.sampleRate>192000 || spec.channels<1 || spec.channels>2
            || spec.maxBlockFrames<32 || spec.maxBlockFrames>MaxBlockFrames)throw std::invalid_argument(npl::tr("Invalid NAM output preparation."));
        return spec;
    }
    static double checkedCoefficient(double value) {
        if(!std::isfinite(value) || value<1e-5 || value>1e5)throw std::invalid_argument(npl::tr("Invalid NAM output coefficient."));return value;
    }
    PrepareSpec spec;
    SmoothedGain gain;
public:
    NamOutputStage(PrepareSpec prepared,double coefficient):spec(checked(prepared)),gain(checkedCoefficient(coefficient),spec.sampleRate) {}
    bool process(const ProcessBlock& block,const NodeParameters& values) noexcept override {
        return processImpl<false>(block,values,nullptr);
    }
    bool processObserved(const ProcessBlock& block,const NodeParameters& values,MeterBlock& meter) noexcept {
        return processImpl<true>(block,values,&meter);
    }
private:
    template<bool Observe> bool processImpl(const ProcessBlock& block,const NodeParameters& values,MeterBlock* meter) noexcept {
        const double target=values[OutputCoefficient];
        if(block.channels!=spec.channels || block.frames>spec.maxBlockFrames || !block.input || !block.output
            || !std::isfinite(target) || target<1e-5 || target>1e5)return false;
        for(uint32_t c=0;c<block.channels;++c)if(!block.input[c] || !block.output[c])return false;
        gain.setTarget(target);
        for(uint32_t frame=0;frame<block.frames;++frame) {
            const double coefficient=gain.next();
            for(uint32_t c=0;c<block.channels;++c) {
                const double value=block.input[c][frame]*coefficient;
                if constexpr(Observe)meter->sample(2,c,frame,value);
                if(!std::isfinite(value))return false;
                block.output[c][frame]=value;
            }
        }
        return true;
    }
};
}
