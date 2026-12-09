#pragma once
#include "processing_node.h"
#include "text.h"
#include "gain.h"
#include <algorithm>
#include <cmath>
#include <stdexcept>
#include <vector>

namespace namplivi {
// Stereo lane controls after its serial processors. Ring storage is allocated
// once on control. Manual delay is additional to automatic latency compensation.
// Delay changes glide the fractional read position over 5 ms (temporary pitch
// change), without resets, extra heads, growth or unbounded transition queues.
class LaneMixer final : public ProcessingNode {
    PrepareSpec spec;
    std::vector<std::array<double,2>> history;
    size_t cursor=0;
    double gainDb=0,gain=1;
    SmoothedGain left,right,delay;
    static PrepareSpec checked(PrepareSpec value) {
        if(!std::isfinite(value.sampleRate) || value.sampleRate<8000 || value.sampleRate>192000
            || value.maxBlockFrames<32 || value.maxBlockFrames>256 || value.channels!=2)
            throw std::invalid_argument(npl::tr("Invalid lane preparation."));
        return value;
    }
    static double coefficient(const NodeParameters& p,bool rightChannel) noexcept {
        const double pan=p[LanePan];
        return (p[LaneMute] ? 0 : p[LaneInvert] ? -1 : 1)
            * (rightChannel ? 1+std::min(0.0,pan) : 1-std::max(0.0,pan));
    }
public:
    static double maximumCompensation(double rate) noexcept { return std::ceil(rate*.5); }
    static bool valid(const NodeParameters& p,double rate) noexcept {
        return std::isfinite(p[LaneGainDb]) && p[LaneGainDb]>=-60 && p[LaneGainDb]<=24
            && std::isfinite(p[LanePan]) && p[LanePan]>=-1 && p[LanePan]<=1
            && (p[LaneInvert]==0 || p[LaneInvert]==1) && (p[LaneMute]==0 || p[LaneMute]==1)
            && (p[LaneSolo]==0 || p[LaneSolo]==1) && std::isfinite(p[LaneDelayMs]) && p[LaneDelayMs]>=0 && p[LaneDelayMs]<=250
            && std::isfinite(p[LaneCompensationFrames]) && p[LaneCompensationFrames]>=0
            && p[LaneCompensationFrames]<=maximumCompensation(rate);
    }
    LaneMixer(PrepareSpec prepared,const NodeParameters& p)
        :spec(checked(prepared)),history(static_cast<size_t>(std::ceil(spec.sampleRate*.75))+2),
        left(0,spec.sampleRate),right(0,spec.sampleRate),delay(0,spec.sampleRate) {
        if(!valid(p,spec.sampleRate))throw std::invalid_argument(npl::tr("Invalid lane parameters."));
        gainDb=p[LaneGainDb];gain=std::pow(10.0,gainDb/20.0);
        left=SmoothedGain(gain*coefficient(p,false),spec.sampleRate);
        right=SmoothedGain(gain*coefficient(p,true),spec.sampleRate);
        delay=SmoothedGain(p[LaneDelayMs]*spec.sampleRate/1000+p[LaneCompensationFrames],spec.sampleRate);
    }
    bool process(const ProcessBlock& block,const NodeParameters& p) noexcept override {
        if(block.channels!=2 || block.frames>spec.maxBlockFrames || !block.input || !block.output
            || !block.input[0] || !block.input[1] || !block.output[0] || !block.output[1] || !valid(p,spec.sampleRate))return false;
        if(p[LaneGainDb]!=gainDb) {gainDb=p[LaneGainDb];gain=std::pow(10.0,gainDb/20.0);}
        left.setTarget(gain*coefficient(p,false));right.setTarget(gain*coefficient(p,true));
        delay.setTarget(p[LaneDelayMs]*spec.sampleRate/1000+p[LaneCompensationFrames]);
        for(uint32_t i=0;i<block.frames;++i) {
            history[cursor]={block.input[0][i],block.input[1][i]};
            const double frames=std::clamp(delay.next(),0.0,static_cast<double>(history.size()-2));
            const auto whole=static_cast<size_t>(frames);const double fraction=frames-whole;
            const auto first=(cursor+history.size()-whole)%history.size();
            const auto second=(first+history.size()-1)%history.size();
            const double l=history[first][0]*(1-fraction)+history[second][0]*fraction;
            const double r=history[first][1]*(1-fraction)+history[second][1]*fraction;
            block.output[0][i]=l*left.next();block.output[1][i]=r*right.next();
            if(++cursor==history.size())cursor=0;
        }
        return true;
    }
};
}
