#pragma once
#include "processing_node.h"
#include "text.h"
#include "gain.h"
#include <array>
#include <cmath>
#include <stdexcept>

namespace namplivi {
enum BoostParameterSlot : uint32_t { BoostGainDb=GainDb,BoostTypeIndex=1 };
inline constexpr int BoostClean=0,BoostTreble=1,BoostMid=2;
inline bool validBoostType(double value) noexcept { return value==BoostClean || value==BoostTreble || value==BoostMid; }

// The boost block. Clean is the plain gain, sample for sample. Treble and Mid shape the input,
// apply the gain, then saturate it softly: tanh keeps the output under full scale whatever the gain.
// Treble: a first-order high-pass at 800 Hz, the bass cut of a treble booster.
// Mid: 0.3 of the input plus 0.7 of a band-pass at 720 Hz (Q 0.7), unity at 720 Hz and about
// 10 dB lower far from it, the hump of a mid booster.
// Every path runs at all times, so that a change of type crossfades over 5 ms between running
// filters instead of starting one from rest.
class BoostNode final : public ProcessingNode {
    static constexpr double TrebleHertz=800, MidHertz=720, MidQ=.7, MidDry=.3, MidBand=.7;
    static PrepareSpec checked(PrepareSpec prepared,const NodeParameters& initial) {
        if(!std::isfinite(prepared.sampleRate) || prepared.sampleRate<8000 || prepared.sampleRate>192000
           || prepared.maxBlockFrames<32 || prepared.maxBlockFrames>MaxBlockFrames || prepared.channels<1 || prepared.channels>2
           || !std::isfinite(initial[BoostGainDb]) || initial[BoostGainDb]< -60 || initial[BoostGainDb]>24
           || !validBoostType(initial[BoostTypeIndex]))throw std::invalid_argument(npl::tr("Invalid gain preparation."));
        return prepared;
    }
    struct Channel {
        SmoothedGain gain;
        double highX=0,highY=0;           // First-order high-pass state.
        double bandX1=0,bandX2=0,bandY1=0,bandY2=0; // Band-pass state.
        std::array<double,3> weight{},step{};
        int remaining=0;
    };
    PrepareSpec spec;
    double gainDb;
    int type;
    int fade;
    double highB=0,highA=0;
    double bandB0=0,bandA1=0,bandA2=0;
    std::array<Channel,2> channels;
public:
    BoostNode(PrepareSpec prepared,const NodeParameters& initial)
        :spec(checked(prepared,initial)),gainDb(initial[BoostGainDb]),type(static_cast<int>(initial[BoostTypeIndex])),
          fade(static_cast<int>(std::ceil(spec.sampleRate*.005))),
          channels{Channel{SmoothedGain(std::pow(10.0,gainDb/20.0),spec.sampleRate)},Channel{SmoothedGain(std::pow(10.0,gainDb/20.0),spec.sampleRate)}} {
        const double pi=3.14159265358979323846;
        // Bilinear high-pass, prewarped at its corner: y = b (x - x1) + a y1.
        const double k=std::tan(pi*TrebleHertz/spec.sampleRate);
        highB=1/(1+k);highA=(1-k)/(1+k);
        // RBJ band-pass with a 0 dB peak: b0 = alpha, b1 = 0, b2 = -alpha.
        const double w=2*pi*MidHertz/spec.sampleRate, alpha=std::sin(w)/(2*MidQ), a0=1+alpha;
        bandB0=alpha/a0;bandA1=-2*std::cos(w)/a0;bandA2=(1-alpha)/a0;
        for(auto& channel:channels)channel.weight[static_cast<size_t>(type)]=1;
    }
    bool process(const ProcessBlock& block,const NodeParameters& values) noexcept override {
        if(block.channels!=spec.channels || block.channels<1 || block.channels>2 || block.frames>spec.maxBlockFrames
           || !block.input || !block.output)return false;
        if(!std::isfinite(values[BoostGainDb]) || values[BoostGainDb]<-60 || values[BoostGainDb]>24 || !validBoostType(values[BoostTypeIndex]))return false;
        for(uint32_t channel=0;channel<block.channels;++channel)if(!block.input[channel] || !block.output[channel])return false;
        if(values[BoostGainDb]!=gainDb) {
            gainDb=values[BoostGainDb];const double coefficient=std::pow(10.0,gainDb/20.0);
            for(auto& channel:channels)channel.gain.setTarget(coefficient);
        }
        if(const int next=static_cast<int>(values[BoostTypeIndex]);next!=type) {
            type=next;
            for(auto& channel:channels) {
                for(size_t path=0;path<3;++path)channel.step[path]=((path==static_cast<size_t>(type) ? 1.0 : 0.0)-channel.weight[path])/fade;
                channel.remaining=fade;
            }
        }
        for(uint32_t index=0;index<block.channels;++index) {
            auto& channel=channels[index];const double* input=block.input[index];double* output=block.output[index];
            for(uint32_t i=0;i<block.frames;++i) {
                const double x=input[i];
                const double high=highB*(x-channel.highX)+highA*channel.highY;channel.highX=x;channel.highY=high;
                const double band=bandB0*(x-channel.bandX2)-bandA1*channel.bandY1-bandA2*channel.bandY2;
                channel.bandX2=channel.bandX1;channel.bandX1=x;channel.bandY2=channel.bandY1;channel.bandY1=band;
                const double gain=channel.gain.next();
                const double clean=x*gain;
                const double treble=std::tanh(high*gain);
                const double mid=std::tanh((MidDry*x+MidBand*band)*gain);
                if(channel.remaining>0) {
                    for(size_t path=0;path<3;++path)channel.weight[path]+=channel.step[path];
                    if(--channel.remaining==0) {channel.weight={};channel.weight[static_cast<size_t>(type)]=1;}
                    output[i]=channel.weight[0]*clean+channel.weight[1]*treble+channel.weight[2]*mid;
                }
                else output[i]=type==BoostClean ? clean : type==BoostTreble ? treble : mid;
            }
        }
        return true;
    }
};
}
