#pragma once
// The bridge between two devices that run on their own clocks: the input device's callback, which
// runs the chain, pushes its stereo output here; the output device's thread pulls from here through
// a variable-ratio interpolator whose ratio a slow controller steers by the fill level, so that the
// buffer neither drains nor overflows however far the two clocks drift apart.
//
// One producer thread, one consumer thread: no lock, no allocation, no blocking call on either side.
// prepare() allocates, on the control thread, while neither side runs.
#include "block_size.h"
#include <juce_audio_basics/juce_audio_basics.h>
#include <algorithm>
#include <atomic>
#include <cmath>
#include <cstdint>
#include <vector>

namespace namplivi {
class DriftFifo {
public:
    // Frames the ring holds, a power of two: far above any target, so that an overrun means the
    // consumer stopped, not jitter.
    static constexpr uint32_t Capacity=65536;
    // The most frames one pull may ask for.
    static constexpr uint32_t MaximumPull=MaximumDeviceFrames;
    // The controller's correction never moves the ratio further than this from the nominal one:
    // wide enough for the drift between two audio clocks, the drift tests' 200 ppm included, and
    // narrow enough that a correction at its bound stays far below an audible change of pitch.
    static constexpr double MaximumCorrection=1e-3;
    // A proportional-integral controller on the fill error in seconds, critically damped at
    // Omega rad/s: Kp=2*Omega, Ki=Omega^2. Slow, so that the correction, filtered by the fill's
    // smoothing, moves the pitch by small steps rather than following each callback's jitter.
    static constexpr double Omega=0.1;
    static constexpr double Kp=2*Omega,Ki=Omega*Omega;
    // The fill measured at each pull jumps by up to a producer block with the phase of the two
    // callbacks: it is smoothed over this many seconds before it steers.
    static constexpr double Smoothing=1.0;

    // Control thread, neither side running. sourceRate and producerFrames are the input device's
    // rate and period, destinationRate and consumerFrames the output device's rate and the frames
    // it usually asks for at a time.
    void prepare(double sourceRate,double destinationRate,uint32_t producerFrames,uint32_t consumerFrames) {
        left.assign(Capacity,0.f);right.assign(Capacity,0.f);
        scratchLeft.assign(Capacity/2,0.f);scratchRight.assign(Capacity/2,0.f);
        destination=destinationRate;consumerBlock=consumerFrames;
        writeIndex.store(0);readPublished.store(0);readIndex=0;paused.store(false);
        underrunCount.store(0);overrunCount.store(0);pullCount.store(0);
        source.store(sourceRate);producerBlock.store(producerFrames);
        reconfigure();
        reset.store(false);
    }
    // Control thread, the producer stopped: the input device restarted at another rate or period.
    // The consumer starts again from silence at its next pull.
    void sourceChanged(double sourceRate,uint32_t producerFrames) noexcept {
        source.store(sourceRate);producerBlock.store(producerFrames);reset.store(true,std::memory_order_release);
    }

    // Any thread: the producer stopped (its device stopped, or its callback runs without the
    // chain). Until its next push, the consumer plays silence and waits for the target again, with
    // no underrun counted: an underrun raises the target, and a stopped producer is no jitter.
    void pause() noexcept { paused.store(true,std::memory_order_release); }

    // Producer. A block that does not fit is dropped whole and counted.
    void push(const float* l,const float* r,uint32_t frames) noexcept {
        if(paused.load(std::memory_order_relaxed))paused.store(false,std::memory_order_release);
        const uint64_t w=writeIndex.load(std::memory_order_relaxed);
        const uint64_t used=w-readPublished.load(std::memory_order_acquire);
        if(frames>Capacity || used+frames>Capacity) {overrunCount.fetch_add(1,std::memory_order_relaxed);return;}
        for(uint32_t i=0;i<frames;++i) {
            const auto at=static_cast<size_t>((w+i)&(Capacity-1));
            left[at]=l[i];right[at]=r ? r[i] : l[i];
        }
        writeIndex.store(w+frames,std::memory_order_release);
    }

    // Consumer. `muted` silences at once; otherwise the sound comes back by a 5 ms ramp.
    void pull(float* l,float* r,uint32_t frames,bool muted) noexcept {
        if(frames==0)return;
        if(frames>MaximumPull) {std::fill_n(l,frames,0.f);std::fill_n(r,frames,0.f);return;}
        if(reset.exchange(false,std::memory_order_acquire))reconfigure();
        pullCount.fetch_add(1,std::memory_order_relaxed);
        if(paused.load(std::memory_order_acquire)) {priming=true;silence(l,r,frames);return;}
        const uint64_t w=writeIndex.load(std::memory_order_acquire);
        uint64_t available=w-readIndex;
        if(priming) {
            if(available<target) {silence(l,r,frames);return;}
            // Starts exactly at the target: what came in beyond it while the consumer waited is
            // dropped, the oldest first.
            readIndex=w-target;available=target;publishRead();
            priming=false;leftInterpolator.reset();rightInterpolator.reset();
        }
        const auto needed=static_cast<uint64_t>(std::ceil(frames*ratio))+2;
        if(needed>Capacity/2) {silence(l,r,frames);return;}
        if(available<needed) {
            underrunCount.fetch_add(1,std::memory_order_relaxed);
            // Each underrun after the first start raises the target, up to a bound: the jitter
            // of the two callbacks proved wider than the margin.
            target=std::min<uint64_t>(target+static_cast<uint64_t>(sourceRate*0.002),maximumTarget);
            targetPublished.store(static_cast<uint32_t>(target),std::memory_order_relaxed);
            priming=true;silence(l,r,frames);return;
        }
        steer(static_cast<double>(available),frames);
        for(uint64_t i=0;i<needed;++i) {
            const auto at=static_cast<size_t>((readIndex+i)&(Capacity-1));
            scratchLeft[i]=left[at];scratchRight[i]=right[at];
        }
        const int used=leftInterpolator.process(ratio,scratchLeft.data(),l,static_cast<int>(frames),static_cast<int>(needed),0);
        rightInterpolator.process(ratio,scratchRight.data(),r,static_cast<int>(frames),static_cast<int>(needed),0);
        readIndex+=static_cast<uint64_t>(used);publishRead();
        for(uint32_t i=0;i<frames;++i) {
            gain=muted ? 0.0 : std::min(1.0,gain+1.0/(destination*0.005));
            l[i]*=static_cast<float>(gain);r[i]*=static_cast<float>(gain);
        }
    }

    // Readable from any thread.
    uint64_t underruns() const noexcept { return underrunCount.load(std::memory_order_relaxed); }
    uint64_t overruns() const noexcept { return overrunCount.load(std::memory_order_relaxed); }
    uint64_t pulls() const noexcept { return pullCount.load(std::memory_order_relaxed); }
    double currentRatio() const noexcept { return ratioPublished.load(std::memory_order_relaxed); }
    // Source frames over the nominal ratio, minus one: the controller's correction, in parts.
    double correction() const noexcept { return correctionPublished.load(std::memory_order_relaxed); }
    // The smoothed fill measured before each pull, in source frames.
    double fill() const noexcept { return fillPublished.load(std::memory_order_relaxed); }
    uint32_t targetFill() const noexcept { return targetPublished.load(std::memory_order_relaxed); }
    // The target computed from the two devices' periods alone, before any underrun raised it.
    static uint32_t initialTarget(double sourceRate,double destinationRate,uint32_t producerFrames,uint32_t consumerFrames) noexcept {
        const double consumed=consumerFrames*sourceRate/destinationRate;
        // A pull takes `consumed`; the fill before it varies by up to one producer block with the
        // callbacks' phase; the margin absorbs the output thread's wake-up jitter: half a pull,
        // at least 2 ms.
        return static_cast<uint32_t>(std::ceil(consumed+producerFrames+std::max(consumed*0.5,sourceRate*0.002)));
    }
    // The mean delay the buffer adds, in source frames: the fill before a pull is the target on
    // average, and falls by one pull's worth during it.
    uint32_t meanDelay() const noexcept {
        const double consumed=consumerBlock*source.load()/destination;
        const double value=targetFill()-consumed*0.5;
        return value>0 ? static_cast<uint32_t>(std::lround(value)) : 0u;
    }

private:
    void reconfigure() noexcept {
        sourceRate=source.load();
        nominal=sourceRate/destination;
        target=initialTarget(sourceRate,destination,producerBlock.load(),consumerBlock);
        maximumTarget=std::min<uint64_t>(target+static_cast<uint64_t>(sourceRate*0.03),Capacity/2);
        targetPublished.store(static_cast<uint32_t>(target),std::memory_order_relaxed);
        priming=true;smoothed=0;integral=0;gain=0;ratio=nominal;
        ratioPublished.store(ratio,std::memory_order_relaxed);correctionPublished.store(0,std::memory_order_relaxed);
        fillPublished.store(0,std::memory_order_relaxed);
        readIndex=writeIndex.load(std::memory_order_acquire);publishRead();
        leftInterpolator.reset();rightInterpolator.reset();
    }
    // One controller step per pull, `frames` output frames long.
    void steer(double available,uint32_t frames) noexcept {
        const double dt=frames/destination;
        const double error=(available-static_cast<double>(target))/sourceRate;
        smoothed+=(error-smoothed)*(1-std::exp(-dt/Smoothing));
        const double nextIntegral=integral+smoothed*dt;
        // The integral stops while the correction is at its bound, so that it never winds up.
        if(std::abs(Kp*smoothed+Ki*nextIntegral)<=MaximumCorrection)integral=nextIntegral;
        const double correction=std::clamp(Kp*smoothed+Ki*integral,-MaximumCorrection,MaximumCorrection);
        ratio=nominal*(1+correction);
        ratioPublished.store(ratio,std::memory_order_relaxed);correctionPublished.store(correction,std::memory_order_relaxed);
        fillPublished.store(smoothed*sourceRate+static_cast<double>(target),std::memory_order_relaxed);
    }
    void silence(float* l,float* r,uint32_t frames) noexcept {
        std::fill_n(l,frames,0.f);std::fill_n(r,frames,0.f);gain=0;
    }
    void publishRead() noexcept { readPublished.store(readIndex,std::memory_order_release); }

    std::vector<float> left,right,scratchLeft,scratchRight;
    std::atomic<uint64_t> writeIndex{0},readPublished{0};
    std::atomic<uint64_t> underrunCount{0},overrunCount{0},pullCount{0};
    std::atomic<double> source{48000},ratioPublished{1},correctionPublished{0},fillPublished{0};
    std::atomic<uint32_t> producerBlock{128},targetPublished{0};
    std::atomic<bool> reset{false},paused{false};
    // The consumer's own.
    uint64_t readIndex=0,target=0,maximumTarget=0;
    uint32_t consumerBlock=480;
    double destination=48000,sourceRate=48000,nominal=1,ratio=1,smoothed=0,integral=0,gain=0;
    bool priming=true;
    juce::LagrangeInterpolator leftInterpolator,rightInterpolator;
};
}
