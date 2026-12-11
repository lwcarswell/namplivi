#pragma once
// The tuner, from Chooner (github.com/lwcarswell/chooner): a YIN pitch estimate on a thread of
// its own, the nearest note locked after a hysteresis, and a reference tone at that note whose two
// upper octaves fade in as the input comes closer to it. Turned on, it is heard in place of the
// chain (or over it), at the device's rate, before the emergency mute.
//
// Real time: the audio thread only writes into a ring of fixed size and reads atomics; every
// buffer is allocated once, at construction. The analysis thread runs only while the tuner is on.

#include <algorithm>
#include <array>
#include <atomic>
#include <chrono>
#include <cmath>
#include <condition_variable>
#include <cstdint>
#include <mutex>
#include <thread>
#include <vector>

namespace namplivi::tuner {

enum class Wave : uint32_t { Square = 0, Sawtooth = 1, Sine = 2, Triangle = 3 };

struct Settings {
    bool bypassChain=false;
    Wave wave=Wave::Sawtooth;
    double referenceHz=440, thresholdCents=6, hysteresisMs=100;
    double toneDb=-6, baseDb=-12, octaveOneDb=-8, octaveTwoDb=-6;
};

// What the tuner heard: the note locked (a MIDI number), how far the input is from it, and how
// many times a note was locked, so that a reader sees a new lock of the same note.
struct Reading {
    bool locked=false;
    int note=0;
    double cents=0, frequency=0;
    uint64_t locks=0;
};

inline double midiToFrequency(double note,double reference) { return reference*std::pow(2.0,(note-69.0)/12.0); }

// The YIN estimate of `window`'s fundamental, 0 for silence or no clear pitch. `scratch` holds
// at least tauMax+1 values.
inline double yin(const float* window,int windowSize,int tauMin,int tauMax,double rate,float* scratch) {
    constexpr float threshold=.15f;
    constexpr double silence=.001; // -60 dBFS
    double sum=0;
    for(int i=0;i<windowSize;++i) sum+=double(window[i])*window[i];
    if(std::sqrt(sum/windowSize)<silence) return 0;
    scratch[0]=1;
    for(int tau=1;tau<=tauMax;++tau) {
        float s=0;
        for(int j=0;j<tauMax;++j) { const float d=window[j]-window[j+tau];s+=d*d; }
        scratch[tau]=s;
    }
    float running=0;
    for(int tau=1;tau<=tauMax;++tau) {
        running+=scratch[tau];
        scratch[tau]=running<=0 ? 1.f : scratch[tau]*float(tau)/running;
    }
    int estimate=-1;
    for(int tau=tauMin;tau<=tauMax;++tau) {
        if(scratch[tau]<threshold) {
            while(tau+1<=tauMax && scratch[tau+1]<scratch[tau]) ++tau;
            estimate=tau;break;
        }
    }
    if(estimate<=0) return 0;
    double better=estimate;
    if(estimate>tauMin && estimate<tauMax) {
        const float s0=scratch[estimate-1],s1=scratch[estimate],s2=scratch[estimate+1];
        const float denominator=2.f*(2.f*s1-s2-s0);
        if(std::abs(denominator)>1e-9f) better+=double((s2-s0)/denominator);
    }
    return better>0 ? rate/better : 0;
}

class Tuner {
public:
    // The lowest note heard (below low E with a margin) and the highest.
    static constexpr double MinimumHz=60, MaximumHz=1500, MaximumRate=192000;
    static constexpr int MaximumTau=int(MaximumRate/MinimumHz)+1;
    static constexpr int MaximumWindow=8192; // The next power of two above 2*MaximumTau.
    static constexpr uint32_t RingSize=1u<<15;

    Tuner() : ring(RingSize), window(MaximumWindow*2), scratch(MaximumTau+2) {}
    ~Tuner() { enable(false); }
    Tuner(const Tuner&)=delete;
    Tuner& operator=(const Tuner&)=delete;

    // Control: the device's rate, before its callbacks start.
    void prepare(double rate) {
        if(!(rate>=8000 && rate<=MaximumRate)) return;
        deviceRate.store(rate);
        resetTone=true;
    }

    void configure(const Settings& s) {
        bypass.store(s.bypassChain);
        wave.store(s.wave);
        reference.store(finiteIn(s.referenceHz,400,480,440));
        threshold.store(finiteIn(s.thresholdCents,1,25,6));
        hysteresis.store(finiteIn(s.hysteresisMs,50,500,100));
        toneGain.store(gain(finiteIn(s.toneDb,-60,6,-6)));
        baseGain.store(gain(finiteIn(s.baseDb,-60,0,-12)));
        octaveOneGain.store(gain(finiteIn(s.octaveOneDb,-60,0,-8)));
        octaveTwoGain.store(gain(finiteIn(s.octaveTwoDb,-60,0,-6)));
    }

    // Control: on starts the analysis thread with nothing heard yet; off stops it.
    void enable(bool on) {
        std::lock_guard lock(lifecycle);
        if(on==enabled.load()) return;
        if(on) {
            reading.store({});
            lockedNote=-1000;candidate=-1000;locks=0;
            noteValid.store(false);
            resetTone=true;
            quit=false;
            enabled.store(true);
            analysis=std::thread([this] { run(); });
        } else {
            enabled.store(false);
            { std::lock_guard l(wake);quit=true; }
            woken.notify_all();
            if(analysis.joinable()) analysis.join();
        }
    }

    bool on() const noexcept { return enabled.load(std::memory_order_relaxed); }
    bool bypassing() const noexcept { return bypass.load(std::memory_order_relaxed); }

    Reading read() const noexcept { return reading.load(); }

    // Audio: hears `dry` (null: silence) and gives the tone of `frames` samples into `tone`.
    void render(const float* dry,float* tone,int frames) noexcept {
        const double rate=deviceRate.load(std::memory_order_relaxed);
        if(resetTone.exchange(false)) {
            phase=octavePhase=secondPhase=0;presence=octave=secondOctave=0;
            frequency=targetHz.load();
        }
        double level=0;
        const uint32_t w=writeAt.load(std::memory_order_relaxed);
        for(int i=0;i<frames;++i) {
            float x=dry ? dry[i] : 0.f;
            if(!std::isfinite(x)) x=0;
            level+=double(x)*x;
            ring[(w+uint32_t(i))&(RingSize-1)]=x;
        }
        writeAt.store(w+uint32_t(frames),std::memory_order_release);
        const bool present=frames>0 && std::sqrt(level/frames)>.001;
        const float targetPresence=noteValid.load(std::memory_order_relaxed) && present ? 1.f : 0.f;
        const double target=targetHz.load(std::memory_order_relaxed);
        const float oneTarget=octaveOneAmount.load(std::memory_order_relaxed);
        const float twoTarget=octaveTwoAmount.load(std::memory_order_relaxed);
        const float master=toneGain.load(std::memory_order_relaxed),base=baseGain.load(std::memory_order_relaxed);
        const float o1=octaveOneGain.load(std::memory_order_relaxed),o2=octaveTwoGain.load(std::memory_order_relaxed);
        const Wave kind=wave.load(std::memory_order_relaxed);
        // One-pole glides: 30 ms for the pitch and the presence, 80 ms for the octaves.
        const float fast=float(1-std::exp(-1/(.03*rate))),slow=float(1-std::exp(-1/(.08*rate)));
        for(int i=0;i<frames;++i) {
            frequency+=(target-frequency)*fast;
            presence+=(targetPresence-presence)*fast;
            octave+=(oneTarget-octave)*slow;
            secondOctave+=(twoTarget-secondOctave)*slow;
            const float value=master*presence*(sample(kind,phase)*base+sample(kind,octavePhase)*octave*o1
                                               +sample(kind,secondPhase)*secondOctave*o2);
            tone[i]=std::clamp(value,-1.f,1.f);
            phase=advance(phase,frequency/rate);
            octavePhase=advance(octavePhase,2*frequency/rate);
            secondPhase=advance(secondPhase,4*frequency/rate);
        }
    }

    // The note-locking step alone, for the analysis thread and the tests: `hz` heard (0: none) at
    // `nowMs`.
    void hear(double hz,double nowMs) {
        if(hz<=0) { candidate=-1000;return; }
        const double ref=reference.load(),exact=69+12*std::log2(hz/ref);
        const int nearest=int(std::lround(exact));
        if(nearest!=candidate) { candidate=nearest;candidateSince=nowMs; }
        if(nearest!=lockedNote && nowMs-candidateSince>=hysteresis.load()) {
            lockedNote=nearest;++locks;
            targetHz.store(midiToFrequency(nearest,ref));
            noteValid.store(true);
        }
        if(lockedNote==-1000) return;
        const double cents=1200*std::log2(hz/midiToFrequency(lockedNote,ref));
        const double limit=threshold.load(),wide=limit*8,distance=std::abs(cents);
        octaveOneAmount.store(float(std::clamp(1-distance/wide,0.0,1.0)));
        octaveTwoAmount.store(float(std::clamp(1-distance/limit,0.0,1.0)));
        reading.store({true,lockedNote,cents,hz,locks});
    }

private:
    static float sample(Wave kind,double p) noexcept {
        switch(kind) {
            case Wave::Sawtooth: return float(2*p-1);
            case Wave::Sine: return float(std::sin(p*6.283185307179586));
            case Wave::Triangle: return float(p<=.5 ? 4*p-1 : 3-4*p);
            case Wave::Square: default: return p<.5 ? 1.f : -1.f;
        }
    }
    static double advance(double p,double step) noexcept { p+=step;return p>=1 ? p-std::floor(p) : p; }
    static double finiteIn(double v,double lo,double hi,double fallback) { return std::isfinite(v) ? std::clamp(v,lo,hi) : fallback; }
    static float gain(double db) { return float(std::pow(10.0,db/20)); }

    void run() {
        double rate=0;
        int tauMin=2,tauMax=2,size=4,hop=1,filled=0;
        uint32_t readAt=writeAt.load(std::memory_order_acquire);
        const auto start=std::chrono::steady_clock::now();
        for(;;) {
            {
                std::unique_lock l(wake);
                woken.wait_for(l,std::chrono::milliseconds(5),[this] { return quit; });
                if(quit) return;
            }
            const double r=deviceRate.load();
            if(r!=rate) {
                rate=r;
                tauMax=std::min(MaximumTau,int(std::ceil(rate/MinimumHz)));
                tauMin=std::max(2,int(std::floor(rate/MaximumHz)));
                size=2;while(size<tauMax*2) size*=2;
                size=std::min(size,MaximumWindow);
                hop=size/4;filled=0;readAt=writeAt.load(std::memory_order_acquire);
            }
            const uint32_t w=writeAt.load(std::memory_order_acquire);
            uint32_t ready=w-readAt;
            if(ready>RingSize/2) { readAt=w-uint32_t(size);ready=uint32_t(size);filled=0; } // Fell behind.
            if(ready<uint32_t(hop)) continue;
            // The window keeps its last `size` samples: the older ones slide down once per batch.
            const int fresh=int(std::min<uint32_t>(ready,uint32_t(size)));
            const int keep=std::min(filled,size-fresh);
            std::copy(window.begin()+(filled-keep),window.begin()+filled,window.begin());
            const uint32_t from=readAt+ready-uint32_t(fresh);
            for(int i=0;i<fresh;++i) window[keep+i]=ring[(from+uint32_t(i))&(RingSize-1)];
            filled=keep+fresh;
            readAt+=ready;
            if(filled<size) continue;
            const double now=std::chrono::duration<double,std::milli>(std::chrono::steady_clock::now()-start).count();
            hear(yin(window.data(),size,tauMin,tauMax,rate,scratch.data()),now);
        }
    }

    std::vector<float> ring, window, scratch;
    std::atomic<uint32_t> writeAt{0};
    std::atomic<double> deviceRate{48000};

    std::mutex lifecycle, wake;
    std::condition_variable woken;
    bool quit=false;
    std::thread analysis;
    std::atomic<bool> enabled{false};

    std::atomic<bool> bypass{false};
    std::atomic<Wave> wave{Wave::Sawtooth};
    std::atomic<double> reference{440}, threshold{6}, hysteresis{100};
    std::atomic<float> toneGain{.5011872f}, baseGain{.2511886f}, octaveOneGain{.3981072f}, octaveTwoGain{.5011872f};

    // Analysis thread (and the tests' `hear`).
    int lockedNote=-1000, candidate=-1000;
    double candidateSince=0;
    uint64_t locks=0;
    std::atomic<Reading> reading{};

    // Analysis to audio.
    std::atomic<double> targetHz{220};
    std::atomic<float> octaveOneAmount{0}, octaveTwoAmount{0};
    std::atomic<bool> noteValid{false};

    // Audio only.
    std::atomic<bool> resetTone{true};
    double phase=0, octavePhase=0, secondPhase=0, frequency=220;
    float presence=0, octave=0, secondOctave=0;
};

}
