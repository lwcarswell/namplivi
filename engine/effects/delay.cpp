#include "delay.h"
#include "../balanced_mix.h"
#include "text.h"
#include <algorithm>
#include <array>
#include <cmath>
#include <stdexcept>

namespace namplivi::effects {
namespace {
struct Ramp {
    double current=0,target=0,step=0;
    uint32_t remaining=0;
    explicit Ramp(double initial):current(initial),target(initial) {}
    void retarget(double value,uint32_t duration) noexcept {
        if(value==target)return;
        target=value;step=(target-current)/duration;remaining=duration;
    }
    void advance() noexcept {
        if(!remaining)return;
        current+=step;
        if(--remaining==0)current=target;
    }
};
class Delay final : public ProcessingNode {
    PrepareSpec spec;
    uint32_t capacity,position=0,rampFrames;
    Ramp time,feedback,mix,width,spread;
    std::unique_ptr<double[]> line;
    std::array<std::array<double,MaxBlockFrames>,2> staged{};
    // Linear read `frames` behind the write position; convex, which avoids the overflowing (b-a) form.
    double read(uint32_t channel,double frames) const noexcept {
        const double* history=line.get()+size_t(channel)*capacity;
        const uint32_t whole=static_cast<uint32_t>(std::floor(frames));
        const double fraction=frames-whole;
        const uint32_t newer=position>=whole?position-whole:position+capacity-whole;
        const uint32_t older=newer?newer-1:capacity-1;
        return fraction==0?history[newer]:(1-fraction)*history[newer]+fraction*history[older];
    }
    double blend(double input,double delayed) const noexcept {
        return balancedMix(input,delayed,mix.current);
    }
public:
    Delay(const PrepareSpec& prepared,const NodeParameters& initial,uint32_t frames)
        :spec(prepared),capacity(frames),rampFrames(static_cast<uint32_t>(std::ceil(.005*spec.sampleRate))),
         time(spec.sampleRate*initial[DelayTimeMs]/1000.),
         feedback(initial[DelayFeedbackPercent]/100.),mix(initial[DelayMixPercent]/100.),
         width(initial[DelayWidthPercent]/100.),spread(spec.sampleRate*initial[DelaySpreadMs]/1000.),
         line(std::make_unique<double[]>(size_t(capacity)*spec.channels)) {}

    bool process(const ProcessBlock& block,const NodeParameters& values) noexcept override {
        // Two lines may widen a mono block: both sides then read its one channel.
        const bool widening=block.channels==1 && spec.channels==2;
        if((block.channels!=spec.channels && !widening) || block.frames>spec.maxBlockFrames
            || !block.input || !block.output || !validDelayParameters(values))return false;
        // Validate the entire caller block before changing any delay/ramp state.
        for(uint32_t c=0;c<spec.channels;++c)if(!block.output[c])return false;
        for(uint32_t c=0;c<block.channels;++c) {
            if(!block.input[c])return false;
            for(uint32_t i=0;i<block.frames;++i)if(!std::isfinite(block.input[c][i]))return false;
        }
        const double* const source[]{block.input[0],block.input[widening?0:spec.channels-1]};
        if(block.frames==0)return true; // Do not even adopt a new target.
        time.retarget(spec.sampleRate*values[DelayTimeMs]/1000.,rampFrames);
        feedback.retarget(values[DelayFeedbackPercent]/100.,rampFrames);
        mix.retarget(values[DelayMixPercent]/100.,rampFrames);
        width.retarget(values[DelayWidthPercent]/100.,rampFrames);
        spread.retarget(spec.sampleRate*values[DelaySpreadMs]/1000.,rampFrames);
        // A mono preparation has one line: it can only play Normal.
        const auto mode=spec.channels==2?static_cast<uint32_t>(values[DelayModeIndex]):DelayNormal;
        const bool rightFirst=values[DelayRightFirst]!=0,rightAhead=values[DelayRightAhead]!=0;
        for(uint32_t i=0;i<block.frames;++i) {
            // First step is used by the first rendered sample, as in NAM tone.
            time.advance();feedback.advance();mix.advance();width.advance();spread.advance();
            if(mode==DelayNormal) {
                for(uint32_t c=0;c<spec.channels;++c) {
                    const double delayed=read(c,time.current);
                    const double input=source[c][i];
                    const double stored=input+feedback.current*delayed;
                    const double output=blend(input,delayed);
                    if(!std::isfinite(delayed) || !std::isfinite(stored) || !std::isfinite(output))return false;
                    // Read first, then write. Mix=0 and feedback=0 never clear history.
                    line[size_t(c)*capacity+position]=stored;staged[c][i]=output;
                }
            } else {
                const bool offset=mode==DelayOffset;
                const double left=read(0,time.current+(offset && rightAhead?spread.current:0));
                const double right=read(1,time.current+(offset && !rightAhead?spread.current:0));
                const double inLeft=source[0][i],inRight=source[1][i];
                double storeLeft,storeRight;
                if(offset) {storeLeft=inLeft+feedback.current*left;storeRight=inRight+feedback.current*right;}
                else {
                    // Ping-pong: the centred input enters one side, and each side feeds the other.
                    const double centre=(inLeft+inRight)/2;
                    storeLeft=(rightFirst?0:centre)+feedback.current*right;
                    storeRight=(rightFirst?centre:0)+feedback.current*left;
                }
                const double middle=(left+right)/2,side=width.current*(left-right)/2;
                const double outLeft=blend(inLeft,middle+side),outRight=blend(inRight,middle-side);
                if(!std::isfinite(left) || !std::isfinite(right) || !std::isfinite(storeLeft) || !std::isfinite(storeRight) || !std::isfinite(outLeft) || !std::isfinite(outRight))return false;
                line[position]=storeLeft;line[size_t(capacity)+position]=storeRight;
                staged[0][i]=outLeft;staged[1][i]=outRight;
            }
            if(++position==capacity)position=0;
        }
        // Contain numerical faults without partial caller output; in-place and
        // cross-channel input/output aliases also remain safe until this copy.
        for(uint32_t c=0;c<spec.channels;++c)std::copy_n(staged[c].data(),block.frames,block.output[c]);
        return true;
    }
};
}
std::unique_ptr<ProcessingNode> createDelay(const PrepareSpec& spec,const NodeParameters& initial) {
    const uint64_t bytes=delayLineBytes(spec); // Validate spec before any DSP allocation.
    if(!validDelayParameters(initial) || bytes+sizeof(Delay)>DelayInstanceMemoryBytes-65536)
        throw std::invalid_argument(npl::tr("Invalid delay parameters or memory requirement."));
    const auto frames=static_cast<uint32_t>(bytes/(spec.channels*sizeof(double)));
    return std::make_unique<Delay>(spec,initial,frames);
}
}
