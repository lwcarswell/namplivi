#pragma once
#include "processing_node.h"
#include "text.h"
#include "gain.h"
#include <array>
#include <cmath>
#include <stdexcept>

namespace namplivi {
class GainNode final : public ProcessingNode {
    static PrepareSpec checked(PrepareSpec prepared,double initialDb) {
        if(!std::isfinite(prepared.sampleRate) || prepared.sampleRate<8000 || prepared.sampleRate>192000
           || prepared.maxBlockFrames<32 || prepared.maxBlockFrames>MaxBlockFrames || prepared.channels<1 || prepared.channels>2
           || !std::isfinite(initialDb) || initialDb< -60 || initialDb>24)throw std::invalid_argument(npl::tr("Invalid gain preparation."));
        return prepared;
    }
    PrepareSpec spec;
    double gainDb;
    std::array<SmoothedGain,2> smooth;
public:
    GainNode(PrepareSpec prepared,double initialDb)
        :spec(checked(prepared,initialDb)),gainDb(initialDb),smooth{SmoothedGain(std::pow(10.0,initialDb/20.0),spec.sampleRate),
          SmoothedGain(std::pow(10.0,initialDb/20.0),spec.sampleRate)} {}
    bool process(const ProcessBlock& block,const NodeParameters& values) noexcept override {
        if(block.channels!=spec.channels || block.channels<1 || block.channels>2 || block.frames>spec.maxBlockFrames
           || !block.input || !block.output)return false;
        if(!std::isfinite(values[GainDb]) || values[GainDb]<-60 || values[GainDb]>24)return false;
        for(uint32_t channel=0;channel<block.channels;++channel)if(!block.input[channel] || !block.output[channel])return false;
        if(values[GainDb]!=gainDb) {
            gainDb=values[GainDb];const double coefficient=std::pow(10.0,gainDb/20.0);
            for(auto& channel:smooth)channel.setTarget(coefficient);
        }
        for(uint32_t channel=0;channel<block.channels;++channel) {
            smooth[channel].process(block.input[channel],block.output[channel],static_cast<int>(block.frames));
        }
        return true;
    }
};
}
