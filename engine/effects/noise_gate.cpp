// Port of the TONE3000 plugin's NoiseGate (plugin/include/NoiseGate.h): the same detector, state
// machine, expander curve and gain smoothing, in double precision, as a ProcessingNode.
//
// MIT License
// Copyright (c) 2026 TONE3000.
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

#include "noise_gate.h"
#include <algorithm>
#include <array>
#include <limits>
#include <numbers>

namespace namplivi::effects {
namespace {
constexpr double HighpassHz=80, LowpassHz=5000;
constexpr double DetectorRiseMs=.2, DetectorFallMs=25, AttackMs=.2, HysteresisDb=5;

double decibelsToGain(double db) noexcept { return std::pow(10.0,db/20.0); }

class NoiseGate final : public ProcessingNode {
    enum class State { Closed, Open, Holding };
    struct Channel {
        double ic1=0, ic2=0, lowpass=0, envelope=0, gain=0;
        int64_t holdCounter=0;
        State state=State::Closed;
    };
    PrepareSpec spec;
    std::array<Channel,2> channels{};
    NodeParameters applied{};
    double riseCoefficient, fallCoefficient, attackCoefficient, releaseCoefficient=1;
    double openThreshold=1, closeThreshold=1, inverseOpenThreshold=1, floorGain=1e-4;
    int64_t holdSamples=0;
    double svfK, svfA1, svfA2, svfA3, lowpassCoefficient;

    double onePole(double ms) const noexcept {
        return ms<=0 ? 1.0 : 1.0-std::exp(-1.0/(.001*ms*spec.sampleRate));
    }
    void apply(const NodeParameters& values) noexcept {
        if(values[NoiseGateThresholdDb]!=applied[NoiseGateThresholdDb]) {
            openThreshold=decibelsToGain(values[NoiseGateThresholdDb]);
            closeThreshold=decibelsToGain(values[NoiseGateThresholdDb]-HysteresisDb);
            inverseOpenThreshold=1.0/openThreshold;
        }
        if(values[NoiseGateReleaseMs]!=applied[NoiseGateReleaseMs])releaseCoefficient=onePole(values[NoiseGateReleaseMs]);
        if(values[NoiseGateHoldMs]!=applied[NoiseGateHoldMs])
            holdSamples=static_cast<int64_t>(values[NoiseGateHoldMs]*.001*spec.sampleRate);
        // Never a hard zero: the floor is a gain, so the closed gate still glides.
        if(values[NoiseGateRangeDb]!=applied[NoiseGateRangeDb])floorGain=decibelsToGain(-values[NoiseGateRangeDb]);
        applied=values;
    }
    double gate(Channel& c,double x) const noexcept {
        // The detector hears the band-passed signal; the audible path is never filtered.
        const double v3=x-c.ic2;
        const double v1=svfA1*c.ic1+svfA2*v3;
        const double v2=c.ic2+svfA2*c.ic1+svfA3*v3;
        c.ic1=2*v1-c.ic1;c.ic2=2*v2-c.ic2;
        const double highpassed=x-svfK*v1-v2;
        c.lowpass+=lowpassCoefficient*(highpassed-c.lowpass);
        const double rectified=std::abs(c.lowpass);
        c.envelope+=(rectified>c.envelope ? riseCoefficient : fallCoefficient)*(rectified-c.envelope);
        switch(c.state) {
        case State::Closed: if(c.envelope>=openThreshold)c.state=State::Open;break;
        case State::Open: if(c.envelope<closeThreshold) {c.state=State::Holding;c.holdCounter=holdSamples;} break;
        case State::Holding:
            if(c.envelope>=closeThreshold)c.state=State::Open;
            else if(--c.holdCounter<=0)c.state=State::Closed;
            break;
        }
        double target=1;
        if(c.state==State::Closed) {
            const double ratio=c.envelope*inverseOpenThreshold;
            target=std::max(ratio*ratio*ratio,floorGain);
        }
        c.gain+=(target>c.gain ? attackCoefficient : releaseCoefficient)*(target-c.gain);
        return x*c.gain;
    }
public:
    NoiseGate(PrepareSpec prepared,const NodeParameters& initial):spec(prepared) {
        if(!std::isfinite(spec.sampleRate) || spec.sampleRate<8000 || spec.sampleRate>192000
           || spec.maxBlockFrames<32 || spec.maxBlockFrames>MaxBlockFrames
           || spec.channels<1 || spec.channels>2 || !validNoiseGateParameters(initial))
            throw std::invalid_argument(npl::tr("Invalid noise gate preparation."));
        riseCoefficient=onePole(DetectorRiseMs);fallCoefficient=onePole(DetectorFallMs);attackCoefficient=onePole(AttackMs);
        // Highpass: TPT state-variable filter, Butterworth Q. Lowpass: one pole.
        const double g=std::tan(std::numbers::pi*HighpassHz/spec.sampleRate);
        svfK=std::numbers::sqrt2;svfA1=1.0/(1.0+g*(g+svfK));svfA2=g*svfA1;svfA3=g*svfA2;
        lowpassCoefficient=1.0-std::exp(-2*std::numbers::pi*LowpassHz/spec.sampleRate);
        applied.fill(std::numeric_limits<double>::quiet_NaN());apply(initial);
    }
    bool process(const ProcessBlock& block,const NodeParameters& values) noexcept override {
        if(block.channels!=spec.channels || block.frames>spec.maxBlockFrames || !block.input || !block.output
           || !validNoiseGateParameters(values))return false;
        for(uint32_t c=0;c<spec.channels;++c) {
            if(!block.input[c] || !block.output[c])return false;
            // A non-finite sample would poison the detector for good: refuse the block first.
            for(uint32_t i=0;i<block.frames;++i)if(!std::isfinite(block.input[c][i]))return false;
        }
        apply(values);
        for(uint32_t i=0;i<block.frames;++i) {
            // Read every channel before writing any: input and output may alias across channels.
            std::array<double,2> x{};
            for(uint32_t c=0;c<spec.channels;++c)x[c]=block.input[c][i];
            for(uint32_t c=0;c<spec.channels;++c)block.output[c][i]=gate(channels[c],x[c]);
        }
        return true;
    }
};
}

std::unique_ptr<ProcessingNode> createNoiseGate(const PrepareSpec& spec,const NodeParameters& initial) {
    return std::make_unique<NoiseGate>(spec,initial);
}
}
