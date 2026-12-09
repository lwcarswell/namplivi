/*
  ==============================================================================

   This file is part of the JUCE framework.
   Copyright (c) Raw Material Software Limited

   JUCE is an open source framework subject to commercial or open source
   licensing.

   By downloading, installing, or using the JUCE framework, or combining the
   JUCE framework with any other source code, object code, content or any other
   copyrightable work, you agree to the terms of the JUCE End User Licence
   Agreement, and all incorporated terms including the JUCE Privacy Policy and
   the JUCE Website Terms of Service, as applicable, which will bind you. If you
   do not agree to the terms of these agreements, we will not license the JUCE
   framework to you, and you must discontinue the installation or download
   process and cease use of the JUCE framework.

   JUCE End User Licence Agreement: https://juce.com/legal/juce-9-licence/
   JUCE Privacy Policy: https://juce.com/juce-privacy-policy
   JUCE Website Terms of Service: https://juce.com/juce-website-terms-of-service/

   Or:

   You may also use this code under the terms of the AGPLv3:
   https://www.gnu.org/licenses/agpl-3.0.en.html

   THE JUCE FRAMEWORK IS PROVIDED "AS IS" WITHOUT ANY WARRANTY, AND ALL
   WARRANTIES, WHETHER EXPRESSED OR IMPLIED, INCLUDING WARRANTY OF
   MERCHANTABILITY OR FITNESS FOR A PARTICULAR PURPOSE, ARE DISCLAIMED.

  ==============================================================================
*/
// Targeted double adaptation of JUCE 9.0.1 Compressor/BallisticsFilter, AGPLv3.
// Local cpp SHA256: 43c18c72c99b19b749a55a739da277ab928879d55d2961d02bd5f94b58ddb3f7
// and 52fc34576e4649f77c5fbc92631ddd0f891593c77dba56bd5fa938a3403f5532.
// Linked stereo maximum, log difference, manual output gain, five 5 ms
// coefficient ramps, full prevalidation and transactional caller output.
// No JUCE reset/snap-to-zero, threshold floor, RMS or lookahead is imported.
#include "compressor.h"
#include "../balanced_mix.h"
#include "text.h"
#include <algorithm>
#include <array>
#include <bit>
#include <cmath>
#include <cstdint>
#include <limits>
#include <numbers>
#include <stdexcept>

namespace namplivi::effects {
namespace {
bool samePhysicalTarget(double first,double second) noexcept {
    // DAZ must not erase a new physical target whose coefficient rounds to the
    // same value. IEEE signed zeros still represent the same physical target.
    const auto a=std::bit_cast<uint64_t>(first),b=std::bit_cast<uint64_t>(second);
    return a==b || ((a|b)&0x7fffffffffffffffULL)==0;
}
struct Ramp {
    double value,target,step=0;
    uint32_t remaining=0;
    explicit Ramp(double initial):value(initial),target(initial) {}
    void retarget(double next,uint32_t frames) noexcept {
        target=next;remaining=frames;step=(target-value)/frames;
    }
    double advance() noexcept {
        if(remaining && --remaining==0)value=target;
        else if(remaining)value+=step;
        return value;
    }
};
double coefficient(size_t slot,double physical,double rate) noexcept {
    if(slot==CompressorThresholdDb || slot==CompressorOutputGainDb)return std::pow(10.,physical/20.);
    if(slot==CompressorRatio)return 1.-1./physical;
    if(slot==CompressorMixPercent)return physical/100.;
    return std::exp(-2.*std::numbers::pi*1000./(rate*physical));
}
// Integer address differences avoid relational comparisons of unrelated pointers.
// The caller still owns valid, accessible ranges; this checks their disjointness.
bool disjoint(double* left,double* right,uint32_t frames) noexcept {
    const auto a=reinterpret_cast<uintptr_t>(left),b=reinterpret_cast<uintptr_t>(right);
    const auto bytes=uintptr_t(frames)*sizeof(double),limit=std::numeric_limits<uintptr_t>::max();
    if(a>limit-bytes || b>limit-bytes)return false;
    return a+bytes<=b || b+bytes<=a;
}
class Compressor final:public ProcessingNode {
    PrepareSpec spec;
    uint32_t rampFrames;
    std::array<double,6> physical;
    std::array<Ramp,6> ramps;
    double envelope=0;
    std::array<std::array<double,MaxBlockFrames>,2> staged{};
public:
    Compressor(const PrepareSpec& s,const NodeParameters& p):spec(s),
        rampFrames(static_cast<uint32_t>(std::ceil(.005*s.sampleRate))),
        physical{p[0],p[1],p[2],p[3],p[4],p[5]},
        ramps{Ramp(coefficient(0,p[0],s.sampleRate)),Ramp(coefficient(1,p[1],s.sampleRate)),
              Ramp(coefficient(2,p[2],s.sampleRate)),Ramp(coefficient(3,p[3],s.sampleRate)),
              Ramp(coefficient(4,p[4],s.sampleRate)),Ramp(coefficient(5,p[5],s.sampleRate))} {}
    bool process(const ProcessBlock& block,const NodeParameters& p) noexcept override {
        if(block.channels!=spec.channels || block.frames>spec.maxBlockFrames || !validCompressorParameters(p))return false;
        if(block.frames==0)return true; // No target adoption, even with null buffers.
        if(!block.input || !block.output)return false;
        for(uint32_t c=0;c<spec.channels;++c)if(!block.input[c] || !block.output[c])return false;
        if(spec.channels==2 && !disjoint(block.output[0],block.output[1],block.frames))return false;
        for(uint32_t c=0;c<spec.channels;++c)
            for(uint32_t n=0;n<block.frames;++n)if(!std::isfinite(block.input[c][n]))return false;

        // Physical equality is intentional. Different physical values may round
        // to the same coefficient; they still request a ramp from attained state.
        for(size_t slot=0;slot<physical.size();++slot)if(!samePhysicalTarget(p[slot],physical[slot])) {
            ramps[slot].retarget(coefficient(slot,p[slot],spec.sampleRate),rampFrames);
            physical[slot]=p[slot];
        }
        for(uint32_t n=0;n<block.frames;++n) {
            const double threshold=ramps[0].advance(),slope=ramps[1].advance();
            const double attack=ramps[2].advance(),release=ramps[3].advance(),makeup=ramps[4].advance();
            const double mix=ramps[5].advance();
            const double left=block.input[0][n],right=spec.channels==2?block.input[1][n]:0.;
            const double detected=spec.channels==2?std::max(std::abs(left),std::abs(right)):std::abs(left);
            const double c=detected>envelope?attack:release;
            envelope=detected+c*(envelope-detected);
            if(!std::isfinite(envelope) || envelope<0)return false;
            const double gain=envelope<=threshold || slope==0 ? 1. : std::exp(-slope*(std::log(envelope)-std::log(threshold)));
            if(!std::isfinite(gain))return false;
            for(uint32_t channel=0;channel<spec.channels;++channel) {
                // Reduce before makeup: do not overflow x*M when x*g*M is finite.
                const double dry=channel?right:left,wet=(dry*gain)*makeup;
                const double value=balancedMix(dry,wet,mix);
                if(!std::isfinite(value))return false;
                staged[channel][n]=value;
            }
        }
        // Input ranges may overlap outputs in either direction and across channels.
        // All input reads and arithmetic checks precede the first caller write.
        for(uint32_t c=0;c<spec.channels;++c)std::copy_n(staged[c].data(),block.frames,block.output[c]);
        return true;
    }
};
static_assert(sizeof(Compressor)+CompressorPreparationReserveBytes<=CompressorInstanceMemoryBytes);
}
std::unique_ptr<ProcessingNode> createCompressor(const PrepareSpec& spec,const NodeParameters& initial) {
    if(!validCompressorPreparation(spec) || !validCompressorParameters(initial)
        || sizeof(Compressor)+CompressorPreparationReserveBytes>CompressorInstanceMemoryBytes)
        throw std::invalid_argument(npl::tr("Invalid compressor preparation, parameters or concrete memory requirement."));
    // Exactly one concrete allocation. Fixed scratch is part of sizeof; no
    // auxiliary allocation or temporary heap buffer is needed by preparation.
    return std::make_unique<Compressor>(spec,initial);
}
}
