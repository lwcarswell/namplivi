// Targeted port: NAM plugin v0.7.15 ToneStack.cpp and AudioDSPTools
// 0827c6c2fc0deced568536142ea86f189e0b98a1 RecursiveLinearFilter.cpp.
// Direct Form I, fixed histories; normalized coefficients and bypass mix
// interpolate for 5 ms. Stationary responses retain the reference formulas.
//
// MIT License
// Copyright (c) 2022, 2023 Steven Atkinson
// Permission is hereby granted, free of charge, to any person obtaining a copy
// of this software and associated documentation files (the "Software"), to deal
// in the Software without restriction, including without limitation the rights
// to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
// copies of the Software, and to permit persons to whom the Software is
// furnished to do so, subject to the following conditions:
// The above copyright notice and this permission notice shall be included in all
// copies or substantial portions of the Software.
// THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
// IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
// FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
// AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
// LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
// OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
// SOFTWARE.

#include "nam_tone_stack.h"
#include "text.h"
#include <algorithm>
#include <array>
#include <cmath>
#include <numbers>
#include <stdexcept>

namespace namplivi::effects {
namespace {
using Coefficients=std::array<double,5>; // b0,b1,b2,-a1,-a2, all divided by a0
bool valid(const NodeParameters& p) noexcept {
    if(p[ToneEnabled]!=0 && p[ToneEnabled]!=1)return false;
    for(uint32_t slot=ToneBass;slot<=ToneTreble;++slot)
        if(!std::isfinite(p[slot]) || p[slot]<0 || p[slot]>10)return false;
    return true;
}
Coefficients coefficients(uint32_t band,double value,double rate) noexcept {
    constexpr std::array<double,3> frequencies{150,425,1800},scales{4,3,2};
    const double db=scales[band]*(value-5);
    const double q=band==1 ? (db<0 ? 1.5 : .7) : .707;
    const double a=std::pow(10.0,db/40.0);
    const double omega=2.0*std::numbers::pi*frequencies[band]/rate;
    const double alpha=std::sin(omega)/(2.0*q),cw=std::cos(omega);
    double a0,a1,a2,b0,b1,b2;
    if(band==1) {
        b0=1+alpha*a;b1=-2*cw;b2=1-alpha*a;
        a0=1+alpha/a;a1=-2*cw;a2=1-alpha/a;
    } else {
        const double ap=a+1,am=a-1,r=2.0*std::sqrt(a)*alpha;
        if(band==0) {
            b0=a*(ap-am*cw+r);b1=2*a*(am-ap*cw);b2=a*(ap-am*cw-r);
            a0=ap+am*cw+r;a1=-2*(am+ap*cw);a2=ap+am*cw-r;
        } else {
            b0=a*(ap+am*cw+r);b1=-2*a*(am+ap*cw);b2=a*(ap+am*cw-r);
            a0=ap-am*cw+r;a1=2*(am-ap*cw);a2=ap-am*cw-r;
        }
    }
    return {b0/a0,b1/a0,b2/a0,-a1/a0,-a2/a0};
}
struct History {
    double x1=0,x2=0,y1=0,y2=0;
    bool process(double input,const Coefficients& c,double& output) noexcept {
        // Same summation order as the reference, without growing ring buffers.
        double sample=c[0]*input;sample+=c[1]*x1;sample+=c[2]*x2;
        sample+=c[3]*y1;sample+=c[4]*y2;
        if(!std::isfinite(sample))return false;
        x2=x1;x1=input;y2=y1;y1=sample;output=sample;return true;
    }
};
struct Band {
    Coefficients current{},target{},step{};
    double value=5;
    uint32_t remaining=0;
    std::array<History,2> history{};
    void advance() noexcept {
        if(remaining==0)return;
        for(uint32_t i=0;i<current.size();++i)current[i]+=step[i];
        if(--remaining==0)current=target;
    }
};
class NamToneStack final : public ProcessingNode {
    PrepareSpec spec;
    std::array<Band,3> bands{};
    std::array<std::array<double,MaxBlockFrames>,2> staged{};
    uint32_t duration,mixRemaining=0;
    double mix,mixTarget,mixStep=0;
public:
    NamToneStack(PrepareSpec prepared,const NodeParameters& initial):spec(prepared) {
        if(!std::isfinite(spec.sampleRate) || spec.sampleRate<8000 || spec.sampleRate>192000
           || spec.maxBlockFrames<32 || spec.maxBlockFrames>MaxBlockFrames
           || spec.channels<1 || spec.channels>2 || !valid(initial))
            throw std::invalid_argument(npl::tr("Invalid NAM tone stack preparation."));
        duration=static_cast<uint32_t>(std::ceil(.005*spec.sampleRate));
        mix=mixTarget=initial[ToneEnabled];
        for(uint32_t i=0;i<bands.size();++i) {
            auto& band=bands[i];band.value=initial[ToneBass+i];
            band.current=band.target=coefficients(i,band.value,spec.sampleRate);
        }
    }
    bool process(const ProcessBlock& block,const NodeParameters& p) noexcept override {
        if(block.channels!=spec.channels || block.frames>spec.maxBlockFrames
           || !block.input || !block.output || !valid(p))return false;
        for(uint32_t c=0;c<spec.channels;++c) {
            if(!block.input[c] || !block.output[c])return false;
            for(uint32_t i=0;i<block.frames;++i)if(!std::isfinite(block.input[c][i]))return false;
        }
        if(block.frames==0)return true;
        for(uint32_t i=0;i<bands.size();++i) {
            auto& band=bands[i];
            if(p[ToneBass+i]!=band.value) {
                band.value=p[ToneBass+i];band.target=coefficients(i,band.value,spec.sampleRate);
                band.remaining=duration;
                for(uint32_t j=0;j<band.current.size();++j)band.step[j]=(band.target[j]-band.current[j])/duration;
            }
        }
        if(p[ToneEnabled]!=mixTarget) {
            mixTarget=p[ToneEnabled];mixRemaining=duration;mixStep=(mixTarget-mix)/duration;
        }
        for(uint32_t i=0;i<block.frames;++i) {
            for(auto& band:bands)band.advance();
            if(mixRemaining) {mix+=mixStep;if(--mixRemaining==0)mix=mixTarget;}
            for(uint32_t c=0;c<spec.channels;++c) {
                const double dry=block.input[c][i];double filtered=dry;
                for(auto& band:bands)if(!band.history[c].process(filtered,band.current,filtered))return false;
                const double out=mix==0 ? dry : (mix==1 ? filtered : (1-mix)*dry+mix*filtered);
                if(!std::isfinite(out))return false;
                staged[c][i]=out;
            }
        }
        // No partial caller output on numerical failure; also supports in-place.
        for(uint32_t c=0;c<spec.channels;++c)std::copy_n(staged[c].data(),block.frames,block.output[c]);
        return true;
    }
};
}
std::unique_ptr<ProcessingNode> createNamToneStack(const PrepareSpec& spec,const NodeParameters& initial) {
    return std::make_unique<NamToneStack>(spec,initial);
}
}
