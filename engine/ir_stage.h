#pragma once
#include "processing_node.h"
#include "balanced_mix.h"
#include "text.h"
#include "gain.h"
#include <algorithm>
#include <cmath>
#include <memory>
#include <stdexcept>

namespace namplivi {
// IR stage: owns the prepared, always-wet convolution and applies the enable
// transition. Separate from NamNode so IR changes reuse NAM.
class IrStage final : public ProcessingNode {
    static PrepareSpec checked(PrepareSpec spec) {
        if(!std::isfinite(spec.sampleRate) || spec.sampleRate<8000 || spec.sampleRate>192000
            || spec.channels<1 || spec.channels>2 || spec.maxBlockFrames<32 || spec.maxBlockFrames>MaxBlockFrames)
            throw std::invalid_argument(npl::tr("Invalid IR preparation."));
        return spec;
    }
    PrepareSpec spec;
    std::unique_ptr<ProcessingNode> convolution;
    SmoothedGain wetGain;
    std::array<std::array<double,MaxBlockFrames>,2> wet{};
public:
    IrStage(PrepareSpec prepared,std::unique_ptr<ProcessingNode> processor,bool enabled)
        :spec(checked(prepared)),convolution(std::move(processor)),wetGain(enabled ? 1.0 : 0.0,spec.sampleRate) {
        if(!convolution || convolution->latencyFrames()!=0)throw std::invalid_argument(npl::tr("Invalid IR preparation or latency."));
    }
    bool process(const ProcessBlock& block,const NodeParameters& values) noexcept override {
        if(block.channels!=spec.channels || block.frames>spec.maxBlockFrames || !block.input || !block.output
            || (values[IrEnabled]!=0 && values[IrEnabled]!=1))return false;
        for(uint32_t channel=0;channel<block.channels;++channel)if(!block.input[channel] || !block.output[channel])return false;
        double* filtered[]{wet[0].data(),wet[1].data()};
        if(!convolution->process({block.input,filtered,block.channels,block.frames},NodeParameters{}))return false;
        wetGain.setTarget(values[IrEnabled]);
        for(uint32_t frame=0;frame<block.frames;++frame) {
            const double mix=wetGain.next();
            for(uint32_t channel=0;channel<block.channels;++channel) {
                const double dry=block.input[channel][frame],processed=wet[channel][frame];
                if(!std::isfinite(dry) || !std::isfinite(processed))return false;
                block.output[channel][frame]=mix==0 ? dry : mix==1 ? processed : dry*(1-mix)+processed*mix;
            }
        }
        return true;
    }
};
// A convolution block's defaults: its response at the file's corrected level, alone.
inline NodeParameters convolutionDefaults() noexcept {
    NodeParameters values{};values[ConvolutionLevelDb]=0;values[ConvolutionMixPercent]=100;return values;
}
inline bool validConvolutionParameters(const NodeParameters& values) noexcept {
    return std::isfinite(values[ConvolutionLevelDb]) && values[ConvolutionLevelDb]>=-24 && values[ConvolutionLevelDb]<=24
        && std::isfinite(values[ConvolutionMixPercent]) && values[ConvolutionMixPercent]>=0 && values[ConvolutionMixPercent]<=100;
}
// A convolution block: the same prepared convolution as IrStage, its wet level then the mix law of
// the reverb and the delay (the dry signal whole up to half mix, the wet whole from half mix). At
// 0 dB and full mix it renders IrStage's enabled output to the bit; at no mix, its input.
class ConvolutionStage final : public ProcessingNode {
    PrepareSpec spec;
    std::unique_ptr<ProcessingNode> convolution;
    SmoothedGain level,mix;
    std::array<std::array<double,MaxBlockFrames>,2> wet{};
    static double gain(double decibels) noexcept {return decibels==0 ? 1.0 : std::pow(10.0,decibels/20);}
public:
    ConvolutionStage(PrepareSpec prepared,std::unique_ptr<ProcessingNode> processor,const NodeParameters& initial)
        :spec(prepared),convolution(std::move(processor)),
         level(gain(initial[ConvolutionLevelDb]),prepared.sampleRate),mix(initial[ConvolutionMixPercent]/100,prepared.sampleRate) {
        if(!convolution || convolution->latencyFrames()!=0 || spec.channels<1 || spec.channels>2 || spec.maxBlockFrames>MaxBlockFrames)
            throw std::invalid_argument(npl::tr("Invalid IR preparation or latency."));
    }
    bool process(const ProcessBlock& block,const NodeParameters& values) noexcept override {
        if(block.channels!=spec.channels || block.frames>spec.maxBlockFrames || !block.input || !block.output
            || !validConvolutionParameters(values))return false;
        for(uint32_t channel=0;channel<block.channels;++channel)if(!block.input[channel] || !block.output[channel])return false;
        double* filtered[]{wet[0].data(),wet[1].data()};
        if(!convolution->process({block.input,filtered,block.channels,block.frames},NodeParameters{}))return false;
        level.setTarget(gain(values[ConvolutionLevelDb]));mix.setTarget(values[ConvolutionMixPercent]/100);
        for(uint32_t frame=0;frame<block.frames;++frame) {
            const double g=level.next(),m=mix.next();
            for(uint32_t channel=0;channel<block.channels;++channel) {
                const double dry=block.input[channel][frame],processed=g*wet[channel][frame];
                if(!std::isfinite(dry) || !std::isfinite(processed))return false;
                block.output[channel][frame]=balancedMix(dry,processed,m);
            }
        }
        return true;
    }
};
}
