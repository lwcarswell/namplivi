// The tuner (tuner.h): the YIN estimate on known pitches, the note locked after its hysteresis,
// the tone's pitch, layers and silence, and the analysis thread end to end.
#include "tuner.h"
#include <chrono>
#include <cmath>
#include <cstdio>
#include <stdexcept>
#include <thread>
#include <vector>

namespace {
uint64_t checks=0;
void check(bool good,const char* label) { ++checks;if(!good)throw std::runtime_error(label); }
void near(double actual,double expected,double tolerance,const char* label) {
    ++checks;
    if(!std::isfinite(actual) || std::abs(actual-expected)>tolerance) {
        std::fprintf(stderr,"%s: actual %.9g expected %.9g tolerance %.9g\n",label,actual,expected,tolerance);
        throw std::runtime_error(label);
    }
}
constexpr double Pi=3.141592653589793;

// A plucked-string stand-in: the fundamental and two harmonics.
std::vector<float> note(double hz,double rate,int frames,double amplitude=.3) {
    std::vector<float> out(frames);
    for(int i=0;i<frames;++i) {
        const double t=i/rate;
        out[i]=float(amplitude*(std::sin(2*Pi*hz*t)+.5*std::sin(4*Pi*hz*t)+.25*std::sin(6*Pi*hz*t))/1.75);
    }
    return out;
}

double estimate(double hz,double rate) {
    const int tauMax=int(std::ceil(rate/namplivi::tuner::Tuner::MinimumHz));
    const int tauMin=std::max(2,int(std::floor(rate/namplivi::tuner::Tuner::MaximumHz)));
    int size=2;while(size<tauMax*2)size*=2;
    auto signal=note(hz,rate,size);
    std::vector<float> scratch(tauMax+2);
    return namplivi::tuner::yin(signal.data(),size,tauMin,tauMax,rate,scratch.data());
}

double cents(double a,double b) { return 1200*std::log2(a/b); }

// The fundamental of `x`, by counting upward zero crossings.
double crossings(const std::vector<float>& x,double rate) {
    int first=-1,last=-1,count=0;
    for(size_t i=1;i<x.size();++i) if(x[i-1]<0 && x[i]>=0) { if(first<0)first=int(i);last=int(i);++count; }
    return count>1 ? (count-1)*rate/(last-first) : 0;
}

void yinFindsTheGuitarsNotes() {
    // Low E, A, D, G, B, high E, and the twelfth fret of high E, at the common rates.
    for(double rate : {44100.0,48000.0,96000.0})
        for(double hz : {82.41,110.0,146.83,196.0,246.94,329.63,659.26})
            near(cents(estimate(hz,rate),hz),0,3,"YIN within 3 cents of the note played");
    std::vector<float> silence(4096,0.f),scratch(1000);
    check(namplivi::tuner::yin(silence.data(),2048,32,800,48000,scratch.data())==0,"silence has no pitch");
}

void aNoteLocksOnlyAfterItsHysteresis() {
    namplivi::tuner::Tuner t;
    namplivi::tuner::Settings s;s.hysteresisMs=100;t.configure(s);
    t.hear(110,0);
    check(!t.read().locked,"nothing locked at the first estimate");
    t.hear(110,60);
    check(!t.read().locked,"nothing locked before the hysteresis");
    t.hear(110,100);
    auto r=t.read();
    check(r.locked && r.note==45 && r.locks==1,"A2 locked once the hysteresis passed");
    near(r.cents,0,1e-9,"A2 heard in tune");
    // Five cents sharp: the same note, its distance said.
    t.hear(110*std::pow(2.0,5/1200.0),120);
    r=t.read();
    check(r.note==45 && r.locks==1,"a sharp A2 is still A2");
    near(r.cents,5,1e-6,"five cents sharp");
    // A brief slip to B2 changes nothing; a held one locks it.
    t.hear(123.47,130);t.hear(110,150);
    check(t.read().note==45,"a slip shorter than the hysteresis is ignored");
    t.hear(123.47,200);t.hear(123.47,300);
    r=t.read();
    check(r.note==47 && r.locks==2,"B2 locked once held");
    // Silence keeps the last note.
    t.hear(0,400);
    check(t.read().note==47,"silence keeps the note locked");
}

void theReferencePitchMovesTheNotes() {
    namplivi::tuner::Tuner t;
    namplivi::tuner::Settings s;s.referenceHz=432;s.hysteresisMs=50;t.configure(s);
    t.hear(432,0);t.hear(432,50);
    auto r=t.read();
    check(r.note==69,"432 Hz is A4 with A4 at 432 Hz");
    near(r.cents,0,1e-9,"and in tune");
}

std::vector<float> renderTone(namplivi::tuner::Tuner& t,const std::vector<float>& input,double rate) {
    std::vector<float> tone(input.size());
    for(size_t at=0;at<input.size();at+=256) {
        const int n=int(std::min<size_t>(256,input.size()-at));
        t.render(input.data()+at,tone.data()+at,n);
    }
    (void)rate;
    return tone;
}

void theToneSoundsTheLockedNoteWhileTheInputPlays() {
    const double rate=48000;
    namplivi::tuner::Tuner t;t.prepare(rate);
    namplivi::tuner::Settings s;s.wave=namplivi::tuner::Wave::Sine;s.toneDb=0;s.baseDb=-12;s.octaveOneDb=-60;s.octaveTwoDb=-60;
    t.configure(s);
    // Before a lock, silence.
    auto input=note(110,rate,4800);
    auto tone=renderTone(t,input,rate);
    float peak=0;for(float x : tone)peak=std::max(peak,std::abs(x));
    check(peak==0,"no tone before a note is locked");
    // Locked on A2, out of tune by 40 cents: the base tone at the note itself, at its level.
    t.hear(110*std::pow(2.0,40/1200.0),0);t.hear(110*std::pow(2.0,40/1200.0),100);
    tone=renderTone(t,note(110,rate,48000),rate);
    std::vector<float> settled(tone.begin()+24000,tone.end());
    near(cents(crossings(settled,rate),110),0,2,"the tone is at A2, not at the input's pitch");
    peak=0;for(float x : settled)peak=std::max(peak,std::abs(x));
    near(peak,std::pow(10.0,-12/20.0),.01,"the base layer at -12 dB");
    // Silence in: the tone fades out.
    tone=renderTone(t,std::vector<float>(48000,0.f),rate);
    peak=0;for(size_t i=24000;i<tone.size();++i)peak=std::max(peak,std::abs(tone[i]));
    check(peak<1e-4,"no tone without input");
}

void theOctavesComeInAsTheNoteComesInTune() {
    const double rate=48000;
    namplivi::tuner::Tuner t;t.prepare(rate);
    namplivi::tuner::Settings s;s.wave=namplivi::tuner::Wave::Sine;s.toneDb=0;s.baseDb=-60;s.octaveOneDb=-6;s.octaveTwoDb=-60;s.thresholdCents=6;
    t.configure(s);
    auto level=[&](double off) {
        t.hear(110*std::pow(2.0,off/1200.0),0);t.hear(110*std::pow(2.0,off/1200.0),1000);
        auto tone=renderTone(t,note(110,rate,48000),rate);
        float peak=0;for(size_t i=36000;i<tone.size();++i)peak=std::max(peak,std::abs(tone[i]));
        return double(peak);
    };
    const double far=level(49),closer=level(24),tuned=level(0);
    check(far<.01,"49 cents away: no first octave (beyond eight thresholds)");
    check(closer>far && closer<tuned,"the first octave grows as the note comes closer");
    near(tuned,std::pow(10.0,-6/20.0),.01,"in tune: the first octave at its level");
}

void theDefaultsKeepTheChainWithTheTone6DbDown() {
    const double rate=48000;
    namplivi::tuner::Tuner t;t.prepare(rate);
    check(!t.bypassing(),"the chain is kept by default");
    namplivi::tuner::Settings s;
    check(!s.bypassChain && s.toneDb==-6,"the default settings: chain kept, tone 6 dB down");
    s.wave=namplivi::tuner::Wave::Sine;s.octaveOneDb=-60;s.octaveTwoDb=-60;t.configure(s);
    t.hear(110,0);t.hear(110,100);
    auto tone=renderTone(t,note(110,rate,48000),rate);
    float peak=0;for(size_t i=24000;i<tone.size();++i)peak=std::max(peak,std::abs(tone[i]));
    near(peak,std::pow(10.0,-18/20.0),.01,"the base layer at -12 dB, 6 dB down: -18 dB");
}

void outOfRangeSettingsAreBroughtWithinIt() {
    namplivi::tuner::Tuner t;
    namplivi::tuner::Settings s;s.referenceHz=std::nan("");s.hysteresisMs=1e9;t.configure(s);
    t.hear(440,0);t.hear(440,499);
    check(!t.read().locked,"the hysteresis is at most 500 ms");
    t.hear(440,500);
    check(t.read().locked && t.read().note==69,"a non-finite reference falls back to 440 Hz");
}

void theAnalysisThreadHearsTheInput() {
    const double rate=48000;
    namplivi::tuner::Tuner t;t.prepare(rate);
    namplivi::tuner::Settings s;s.hysteresisMs=50;t.configure(s);
    t.enable(true);
    auto input=note(196,rate,int(rate)); // G3 for a second, at the device's pace.
    std::vector<float> tone(256);
    for(size_t at=0;at+256<=input.size();at+=256) {
        t.render(input.data()+at,tone.data(),256);
        std::this_thread::sleep_for(std::chrono::microseconds(5333));
    }
    t.enable(false);
    const auto r=t.read();
    check(r.locked && r.note==55,"G3 heard and locked by the analysis thread");
    near(r.cents,0,3,"G3 in tune");
    // Off and on again: nothing heard yet.
    t.enable(true);
    check(!t.read().locked,"a new start forgets the last note");
    t.enable(false);
}
}

int main() {
    try {
        yinFindsTheGuitarsNotes();
        aNoteLocksOnlyAfterItsHysteresis();
        theReferencePitchMovesTheNotes();
        theToneSoundsTheLockedNoteWhileTheInputPlays();
        theOctavesComeInAsTheNoteComesInTune();
        theDefaultsKeepTheChainWithTheTone6DbDown();
        outOfRangeSettingsAreBroughtWithinIt();
        theAnalysisThreadHearsTheInput();
    } catch(const std::exception& e) {
        std::fprintf(stderr,"FAIL: %s\n",e.what());
        return 1;
    }
    std::printf("tuner_tests: %llu checks passed\n",static_cast<unsigned long long>(checks));
    return 0;
}
