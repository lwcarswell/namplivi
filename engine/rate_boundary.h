#pragma once
// The single resampling boundary between the device's (or host's) rate and the chain's rate.
// Every node runs at ChainSampleRate; only this boundary sees the outer rate.
#include <algorithm>
#include "text.h"
#include <cmath>
#include <cstdint>
#include <functional>
#include <map>
#include <memory>
#include <mutex>
#include <stdexcept>
#include <vector>

// The resampling headers take these two names from their host framework.
namespace iplug { inline constexpr double PI=3.14159265358979323846; }
namespace dsp { inline constexpr int DEFAULT_BLOCK_SIZE=256; }
#include <dsp/ResamplingContainer/ResamplingContainer.h>

namespace namplivi {
inline constexpr double ChainSampleRate=48000;
// The most outer frames one process call may carry, the engine's own bound.
inline constexpr uint32_t BoundaryMaximumFrames=8192;

class RateBoundary {
public:
    using Container=dsp::ResamplingContainer<double,2,12,2>;
    // Chain side: `frames` chain-rate samples in on both input planes, the same number out on both
    // output planes. Sizes vary from call to call; the callee must accept any count from 1 upward.
    using Inner=void(*)(void* context,const double* inputLeft,const double* inputRight,double* left,double* right,uint32_t frames);
    RateBoundary()=default;
    // The callback built by prepare holds this object's address.
    RateBoundary(const RateBoundary&)=delete;
    RateBoundary& operator=(const RateBoundary&)=delete;

    // Control thread only: allocates and measures. An outer rate equal to the chain's leaves the
    // boundary inactive: no resampling, no delay. `innerDelay` is the fixed delay, in chain frames,
    // of what the boundary encloses; it only enters totalLatency().
    void prepare(double outerRate,uint32_t innerDelay) {
        // The resampler fills shared filter tables on first construction, unguarded.
        static std::mutex construction;std::lock_guard lock(construction);
        container.reset();boundaryLatency=0;
        outer=outerRate;
        if(outerRate==ChainSampleRate) {totalDelay=innerDelay;return;}
        if(!(std::isfinite(outerRate) && outerRate>=8000 && outerRate<=192000 && outerRate==std::floor(outerRate)))
            throw std::runtime_error(npl::tr("Audio sample rate not an integer: the resampling boundary needs an integer rate."));
        boundaryLatency=measured(outerRate,0);
        totalDelay=measured(outerRate,innerDelay);
        container=std::make_unique<Container>(ChainSampleRate);
        container->Reset(outerRate,static_cast<int>(BoundaryMaximumFrames));
        callback=[this](double** in,double** out,int frames) {
            if(frames>0)inner(context,in[0],in[1],out[0],out[1],static_cast<uint32_t>(frames));
        };
    }
    bool active() const noexcept { return container!=nullptr; }
    double outerRate() const noexcept { return outer; }
    // Measured, never read from the resampler's own declaration, which leaves out the filters'
    // group delay. Outer frames; zero when inactive.
    uint32_t latency() const noexcept { return boundaryLatency; }
    // Boundary plus the enclosed delay given to prepare, measured end to end, in outer frames.
    uint32_t totalLatency() const noexcept { return totalDelay; }

    // Audio thread. No allocation: the callback was built by prepare and captures one pointer.
    bool process(const double* inputLeft,const double* inputRight,double* left,double* right,uint32_t frames,Inner function,void* data) noexcept {
        if(!container || frames==0 || frames>BoundaryMaximumFrames)return false;
        inner=function;context=data;
        double* in[]{const_cast<double*>(inputLeft),const_cast<double*>(inputRight)};double* out[]{left,right};
        try {container->ProcessBlock(in,out,static_cast<int>(frames),callback);return true;}
        catch(...) {return false;}
    }
    // Silences the history without moving the phases, so the delay stays the one measured.
    void clear() { if(container)container->Reset(outer,static_cast<int>(BoundaryMaximumFrames)); }

private:
    // A measure depends only on its two arguments; it is kept for the process's lifetime.
    // Called under the construction lock.
    static uint32_t measured(double outerRate,uint32_t innerDelay) {
        static std::map<std::pair<double,uint32_t>,uint32_t> known;
        const auto key=std::make_pair(outerRate,innerDelay);
        if(const auto found=known.find(key);found!=known.end())return found->second;
        return known[key]=measure(outerRate,innerDelay);
    }
    // The delay through a fresh container enclosing a pure delay of `innerDelay` chain frames.
    // Through a resampler, where an impulse's peak lands depends on its phase against the two
    // rates: one sample either way at 88.2 and 96 kHz. The delay is the rounded mean of the peaks
    // of impulses at every phase offset from 0 to Phases-1.
    static uint32_t measure(double outerRate,uint32_t innerDelay) {
        constexpr uint32_t Phases=160,Spacing=4096;
        auto probe=std::make_unique<Container>(ChainSampleRate);
        probe->Reset(outerRate,static_cast<int>(BoundaryMaximumFrames));
        struct Line { std::vector<double> samples;size_t cursor=0; } line{std::vector<double>(innerDelay+1,0.0)};
        const uint32_t frames=Phases*Spacing+Spacing;
        std::vector<double> input(frames,0.0),left(frames,0.0),right(frames,0.0);
        for(uint32_t k=0;k<Phases;++k)input[k*Spacing+k]=1;
        const Container::BlockProcessFunc delay=[&](double** chainIn,double** chainOut,int count) {
            for(int i=0;i<count;++i) {
                line.samples[line.cursor]=chainIn[0][i];
                line.cursor=(line.cursor+1)%line.samples.size();
                chainOut[0][i]=chainOut[1][i]=line.samples[line.cursor];
            }
        };
        for(uint32_t offset=0;offset<frames;offset+=BoundaryMaximumFrames) {
            double* in[]{input.data()+offset,input.data()+offset};double* out[]{left.data()+offset,right.data()+offset};
            probe->ProcessBlock(in,out,static_cast<int>(std::min(BoundaryMaximumFrames,frames-offset)),delay);
        }
        double sum=0;
        for(uint32_t k=0;k<Phases;++k) {
            const size_t start=k*Spacing+k;size_t peak=start;
            for(size_t i=start;i<start+Spacing-Phases;++i)if(std::abs(left[i])>std::abs(left[peak]))peak=i;
            sum+=static_cast<double>(peak-start);
        }
        return static_cast<uint32_t>(std::lround(sum/Phases));
    }
    std::unique_ptr<Container> container;
    std::function<void(double**,double**,int)> callback;
    Inner inner=nullptr;void* context=nullptr;
    double outer=ChainSampleRate;
    uint32_t boundaryLatency=0,totalDelay=0;
};
}
