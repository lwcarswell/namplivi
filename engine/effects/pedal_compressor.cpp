#include "pedal_compressor.h"
#include "compressor.h"
#include <algorithm>
#include <array>
#include <cmath>

namespace namplivi::effects {
namespace {
class PedalCompressor final:public ProcessingNode {
    PrepareSpec spec;
    std::unique_ptr<ProcessingNode> compressor;
    uint32_t rampFrames;
    double levelDb,level,levelTarget,levelStep=0;
    uint32_t levelRemaining=0;
    std::array<std::array<double,MaxBlockFrames>,2> staged{};
public:
    PedalCompressor(const PrepareSpec& s,const NodeParameters& p):spec(s),
        compressor(createCompressor(s,pedalCompressorSettings(p))),
        rampFrames(static_cast<uint32_t>(std::ceil(.005*s.sampleRate))),
        levelDb(p[PedalLevelDb]),level(std::pow(10.,p[PedalLevelDb]/20.)),levelTarget(level) {}
    bool process(const ProcessBlock& block,const NodeParameters& p) noexcept override {
        if(block.channels!=spec.channels || block.frames>spec.maxBlockFrames || !validPedalCompressorParameters(p))return false;
        if(block.frames==0)return true;
        if(!block.output)return false;
        for(uint32_t c=0;c<spec.channels;++c)if(!block.output[c])return false;
        // The compressor writes into the staging, so the caller's output stays untouched on a fault.
        double* const staging[2]{staged[0].data(),staged[1].data()};
        const ProcessBlock inner{block.input,staging,block.channels,block.frames,nullptr};
        if(!compressor->process(inner,pedalCompressorSettings(p)))return false;
        if(p[PedalLevelDb]!=levelDb) {
            levelDb=p[PedalLevelDb];levelTarget=std::pow(10.,levelDb/20.);
            levelRemaining=rampFrames;levelStep=(levelTarget-level)/rampFrames;
        }
        for(uint32_t n=0;n<block.frames;++n) {
            if(levelRemaining && --levelRemaining==0)level=levelTarget;
            else if(levelRemaining)level+=levelStep;
            for(uint32_t c=0;c<spec.channels;++c) {
                const double value=staged[c][n]*level;
                if(!std::isfinite(value))return false;
                staged[c][n]=value;
            }
        }
        for(uint32_t c=0;c<spec.channels;++c)std::copy_n(staged[c].data(),block.frames,block.output[c]);
        return true;
    }
};
}
std::unique_ptr<ProcessingNode> createPedalCompressor(const PrepareSpec& spec,const NodeParameters& initial) {
    if(!validCompressorPreparation(spec) || !validPedalCompressorParameters(initial))
        throw std::invalid_argument(npl::tr("Invalid pedal compressor preparation or parameters."));
    return std::make_unique<PedalCompressor>(spec,initial);
}
}
