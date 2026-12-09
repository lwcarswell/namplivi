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
// Targeted Namplivi adaptation of JUCE 9.0.1 juce_Reverb.h, AGPLv3 option.
// Local source SHA256: 28f16c56bd0d8e504a4d8abd8d26528ec25d01ba0456f140eff69de2538ecb38.
// Preserve the eight-comb/four-diffuser topology, tunings and cell equations.
// Adaptations: double storage/arithmetic; one checked contiguous allocation;
// a constant-power width on the tail, no freeze; physical percent slots and ceil(10 ms) ramps;
// floor(Fs) line lengths but true Fs for ramps; exact dry/wet endpoints; weighted
// stereo excitation with symmetric rounding; no JUCE_UNDENORMALISE; complete
// validation and staged output.
// Engine FTZ/DAZ, cache, bypass and retirement remain outside this processor.
#include "reverb.h"
#include "reverb_types.h"
#include "../balanced_mix.h"
#include "text.h"
#include <algorithm>
#include <cmath>
#include <numbers>
#include <stdexcept>

namespace namplivi::effects {
namespace {
// JUCE's own wet scale, which brings the tail back to the level of the dry guitar.
constexpr double ReverbWetGain=3;
struct Ramp {
    double value=0,target=0,step=0;
    uint32_t remaining=0;
    explicit Ramp(double initial):value(initial),target(initial) {}
    void retarget(double next,uint32_t frames) noexcept {
        if(next==target)return;
        target=next;remaining=frames;step=(target-value)/frames;
    }
    double advance() noexcept {
        if(remaining && --remaining==0)value=target;
        else if(remaining)value+=step;
        return value;
    }
};
struct Line {
    uint32_t offset=0,length=0,position=0;
    double lowpass=0;
    void advance() noexcept {if(++position==length)position=0;}
};
// Room, plate and spring: the scale that brings their stereo tail on a plucked guitar, at the
// default settings, near the digital type's level, as the mix-level suite measures. The room's early
// reflections add to the dry guitar at half mix: its scale is lower to keep that under +4 dB.
constexpr std::array<double,ReverbTypeCount> TypeWetGain{0,.98,.81,.72};
// Room, plate and spring take their decay and damping from the ramped percentages this often.
constexpr uint32_t CoefficientPeriod=16;
class Reverb final:public ProcessingNode {
    PrepareSpec spec;
    uint32_t rampFrames;
    Ramp gain,damping,mix,width,decayPercent,dampingPercent;
    std::array<std::array<Line,12>,2> lines{};
    std::unique_ptr<double[]> storage;
    reverbtypes::Room room;
    reverbtypes::Plate plate;
    reverbtypes::Spring spring;
    // The type that plays, and the one it replaces while their outputs cross over rampFrames.
    uint32_t active,fading=ReverbTypeCount,fadeRemaining=0,sinceConfigure=0;
    std::array<std::array<double,MaxBlockFrames>,2> staged{};
    void configure(uint32_t type,double decay,double damp) noexcept {
        if(type==ReverbRoom)room.configure(decay,damp,spec.sampleRate);
        if(type==ReverbPlate)plate.configure(decay,damp,spec.sampleRate);
        if(type==ReverbSpring)spring.configure(decay,damp,spec.sampleRate);
    }
    void clear(uint32_t type) noexcept {
        if(type==ReverbDigital)for(uint32_t c=0;c<2;++c)for(size_t i=0;i<12;++i) {
            auto& line=lines[c][i];std::fill_n(storage.get()+line.offset,line.length,0.);line.position=0;line.lowpass=0;
        }
        if(type==ReverbRoom)room.clear();
        if(type==ReverbPlate)plate.clear();
        if(type==ReverbSpring)spring.clear();
    }
    // Freeverb's sample: three times its sum, per network.
    bool digital(double excitation,double g,double a,std::array<double,2>& wet) noexcept {
        for(uint32_t c=0;c<2;++c) {
            double q=0;
            for(size_t i=0;i<8;++i) {
                auto& line=lines[c][i];auto& cell=storage[line.offset+line.position];
                const double z=cell;
                // Convex products are individually bounded by the finite prior states.
                const double h=(1-a)*z+a*line.lowpass;
                const double stored=excitation+g*h,next=q+z;
                if(!std::isfinite(z) || !std::isfinite(h) || !std::isfinite(stored) || !std::isfinite(next))return false;
                line.lowpass=h;cell=stored;line.advance();q=next;
            }
            for(size_t i=8;i<12;++i) {
                auto& line=lines[c][i];auto& cell=storage[line.offset+line.position];
                const double z=cell,stored=q+.5*z,next=z-q;
                if(!std::isfinite(z) || !std::isfinite(stored) || !std::isfinite(next))return false;
                cell=stored;line.advance();q=next;
            }
            wet[c]=ReverbWetGain*q;
        }
        return true;
    }
    bool render(uint32_t type,double excitation,double mono,double g,double a,std::array<double,2>& wet) noexcept {
        if(type==ReverbDigital)return digital(excitation,g,a,wet);
        bool ok=false;
        if(type==ReverbRoom)ok=room.render(mono,wet[0],wet[1]);
        if(type==ReverbPlate)ok=plate.render(mono,wet[0],wet[1]);
        if(type==ReverbSpring)ok=spring.render(mono,wet[0],wet[1]);
        for(auto& value:wet)value*=TypeWetGain[type];
        return ok;
    }
public:
    Reverb(const PrepareSpec& s,const NodeParameters& p,uint64_t bytes):spec(s),
        rampFrames(static_cast<uint32_t>(std::ceil(.01*s.sampleRate))),
        gain(.7+.28*p[ReverbDecayPercent]/100),damping(.4*p[ReverbDampingPercent]/100),
        mix(p[ReverbMixPercent]/100),width(p[ReverbWidthPercent]/100),decayPercent(p[ReverbDecayPercent]),dampingPercent(p[ReverbDampingPercent]),
        storage(std::make_unique<double[]>(bytes/sizeof(double))),active(static_cast<uint32_t>(p[ReverbTypeIndex])) {
        const auto lengths=reverbLineLengths(s);
        uint32_t offset=0;
        for(uint32_t c=0;c<2;++c)for(size_t i=0;i<12;++i) {
            auto& line=lines[c][i];line.offset=offset;line.length=lengths[c][i];offset+=line.length;
        }
        const auto layout=reverbLayout(s);
        double* at=storage.get()+offset;
        at=room.attach(at,layout,s.sampleRate);
        at=plate.attach(at,layout,s.sampleRate);
        spring.attach(at,layout,s.sampleRate,2);
        for(uint32_t type=ReverbRoom;type<ReverbTypeCount;++type)configure(type,p[ReverbDecayPercent],p[ReverbDampingPercent]);
    }
    bool process(const ProcessBlock& block,const NodeParameters& p) noexcept override {
        if(block.channels!=spec.channels || block.frames>spec.maxBlockFrames || !validReverbParameters(p))return false;
        if(block.frames==0)return true; // Do not even adopt targets on an empty call.
        if(!block.input || !block.output || !block.output[0] || !block.output[1])return false;
        for(uint32_t c=0;c<spec.channels;++c) {
            if(!block.input[c])return false;
            for(uint32_t n=0;n<block.frames;++n)if(!std::isfinite(block.input[c][n]))return false;
        }
        gain.retarget(.7+.28*p[ReverbDecayPercent]/100,rampFrames);
        damping.retarget(.4*p[ReverbDampingPercent]/100,rampFrames);
        mix.retarget(p[ReverbMixPercent]/100,rampFrames);
        width.retarget(p[ReverbWidthPercent]/100,rampFrames);
        decayPercent.retarget(p[ReverbDecayPercent],rampFrames);
        dampingPercent.retarget(p[ReverbDampingPercent],rampFrames);
        const auto type=static_cast<uint32_t>(p[ReverbTypeIndex]);
        if(type!=active) {
            // The new type starts empty; the one it replaces fades out over rampFrames.
            fading=active;active=type;fadeRemaining=rampFrames;
            clear(active);configure(active,decayPercent.value,dampingPercent.value);
        }
        for(uint32_t n=0;n<block.frames;++n) {
            const double g=gain.advance(),a=damping.advance(),m=mix.advance(),w=width.advance();
            const double decay=decayPercent.advance(),damp=dampingPercent.advance();
            if(++sinceConfigure==CoefficientPeriod) {
                sinceConfigure=0;configure(active,decay,damp);
                if(fadeRemaining)configure(fading,decay,damp);
            }
            // Weight before summing: two finite full-scale inputs need not have a finite unweighted sum.
            double excitation,mono;
            {
#pragma clang fp contract(off)
                // Both weighted products must round separately: a single FMA on the
                // right would leave a residue for exactly opposite finite inputs.
                const double left=.015*block.input[0][n];
                const double right=spec.channels==2?.015*block.input[1][n]:0;
                excitation=spec.channels==2?left+right:left;
                mono=spec.channels==2?.5*block.input[0][n]+.5*block.input[1][n]:block.input[0][n];
            }
            if(!std::isfinite(excitation) || !std::isfinite(mono))return false;
            std::array<double,2> wet{};
            if(!render(active,excitation,mono,g,a,wet))return false;
            if(fadeRemaining) {
                std::array<double,2> old{};
                if(!render(fading,excitation,mono,g,a,old))return false;
                const double rise=1-double(fadeRemaining)/rampFrames;
                for(size_t c=0;c<2;++c)wet[c]=rise*wet[c]+(1-rise)*old[c];
                --fadeRemaining;
            }
            // A constant-power width, in mid and side: at 0 both sides take the sum of the tail over
            // the square root of two, at 1 each keeps its own. Two uncorrelated sides, as the digital
            // type's, keep their level at every width.
            const double angle=w*std::numbers::pi/4;
            const double mid=std::cos(angle)*std::numbers::sqrt2/2*(wet[0]+wet[1]),side=std::sin(angle)*std::numbers::sqrt2/2*(wet[0]-wet[1]);
            wet={mid+side,mid-side};
            for(uint32_t c=0;c<2;++c) {
                const double dry=block.input[spec.channels==2 ? c : 0][n];
                const double output=balancedMix(dry,wet[c],m);
                if(!std::isfinite(output))return false;
                staged[c][n]=output;
            }
        }
        // All input reads precede any caller output write, including cross-channel overlaps.
        for(uint32_t c=0;c<2;++c)std::copy_n(staged[c].data(),block.frames,block.output[c]);
        return true;
    }
};
}
std::unique_ptr<ProcessingNode> createReverb(const PrepareSpec& spec,const NodeParameters& initial) {
    const uint64_t bytes=reverbLineBytes(spec); // Validates preparation before allocation.
    if(!validReverbParameters(initial) || bytes+sizeof(Reverb)+ReverbPreparationReserveBytes>ReverbInstanceMemoryBytes)
        throw std::invalid_argument(npl::tr("Invalid reverb parameters or concrete memory requirement."));
    return std::make_unique<Reverb>(spec,initial,bytes);
}
}
