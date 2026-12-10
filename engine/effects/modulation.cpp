// The modulation block: chorus, three-voice chorus, flanger, phaser, vibrato and tremolo, with the
// imperfections that make the analog circuits sound as they do: a bucket-brigade delay's bandwidth,
// noise and compander, soft saturation, drifting and rounded oscillators, mismatched parts, and a
// lamp and photoresistor for the optical tremolo.
//
// Written for Namplivi from the textbook structure of each effect and from these published works,
// not from any product's code or measurements:
// - the bucket-brigade delay's clocked bandwidth, after M. Holters and J. D. Parker, "A Combined
//   Model for a Bucket Brigade Device and its Input and Output Filters", DAFx 2018 (simplified here:
//   the clock's Nyquist frequency, which falls as the delay grows, bounds the bandwidth);
// - the 2:1 compressor and 1:2 expander around the delay, as in the NE570-type compander's
//   datasheet block diagram; their detectors' time constants differ, so that the wet sound breathes;
// - the saturation's antiderivative antialiasing, after J. D. Parker, V. Zavalishin and E. Le Bihan,
//   "Reducing the Aliasing of Nonlinear Waveshaping Using Continuous-Time Convolution", DAFx 2016;
// - the zero-delay-feedback filters, after V. Zavalishin, "The Art of VA Filter Design", 2018.

#include "modulation.h"
#include <algorithm>
#include <array>
#include <numbers>
#include <vector>

namespace namplivi::effects {
namespace {
constexpr double Pi=std::numbers::pi;
constexpr double MaximumDelayMs=45;
// The compander's unity level: a rectified average of -20 dBFS.
constexpr double CompanderReference=.1;
// A bucket-brigade delay of 512 stages: its clock's Nyquist frequency is 128 / delay.
constexpr double BucketStagesQuarter=128;
// Each phaser stage's own error of frequency, at full age: real parts are never equal.
constexpr std::array<double,12> StageMismatch{-.9,.6,-.3,.95,-.7,.2,.8,-.45,.35,-.85,.5,-.15};

// A deterministic noise source: the same hiss and drift at each run, between -1 and 1.
struct Noise {
    uint32_t seed;
    explicit Noise(uint32_t start):seed(start) {}
    double next() noexcept {seed=seed*1664525u+1013904223u;return static_cast<double>(seed>>8)/8388608.0-1;}
};

// A setting that glides to its value over about 20 ms.
struct Smoothed {
    double value=0,target=0;
    void reset(double v) noexcept {value=target=v;}
    double next(double coefficient) noexcept {value+=coefficient*(target-value);return value;}
};

// A zero-delay-feedback state-variable filter of Q 0.707, its low pass (Zavalishin).
struct Svf {
    double ic1=0,ic2=0;
    void clear() noexcept {ic1=ic2=0;}
    double lowpass(double x,double g) noexcept {
        constexpr double k=1.4142135623730951;
        const double a1=1/(1+g*(g+k)),a2=g*a1,a3=g*a2;
        const double v3=x-ic2,v1=a1*ic1+a2*v3,v2=ic2+a2*ic1+a3*v3;
        ic1=2*v1-ic1;ic2=2*v2-ic2;
        return v2;
    }
};
double svfGain(double hz,double rate) noexcept {return std::tan(Pi*std::clamp(hz,10.0,.45*rate)/rate);}

// The saturation x / sqrt(1 + x^2), bounded by 1 and nearly linear under 0.1, with first-order
// antiderivative antialiasing: the mean of the curve between two samples, from its antiderivative.
struct Saturator {
    double previous=0;
    void clear() noexcept {previous=0;}
    static double curve(double x) noexcept {return x/std::sqrt(1+x*x);}
    double operator()(double x) noexcept {
        const double step=x-previous;
        const double y=std::abs(step)<1e-5 ? curve(.5*(x+previous))
            : (std::sqrt(1+x*x)-std::sqrt(1+previous*previous))/step;
        previous=x;
        return y;
    }
};

// The rectified average of a signal.
struct Envelope {
    double value=0;
    void clear() noexcept {value=0;}
    double next(double x,double coefficient) noexcept {value+=coefficient*(std::abs(x)-value);return value;}
};

// A delay line, read between samples by a four-point Hermite curve.
struct Line {
    std::vector<double> data;
    size_t at=0;
    void allocate(size_t frames) {data.assign(frames,0);}
    void clear() noexcept {std::fill(data.begin(),data.end(),0.0);at=0;}
    void write(double x) noexcept {data[at]=x;at=at+1==data.size() ? 0 : at+1;}
    // The value written `delay` samples before the last one written; 1 at least.
    double read(double delay) const noexcept {
        const size_t n=data.size();
        delay=std::clamp(delay,1.0,static_cast<double>(n-4));
        const auto whole=static_cast<size_t>(delay);
        const double f=delay-static_cast<double>(whole);
        auto back=[&](size_t frames) {return data[(at+2*n-1-frames)%n];};
        const double xm1=back(whole-1),x0=back(whole),x1=back(whole+1),x2=back(whole+2);
        const double c1=.5*(x1-xm1),c2=xm1-2.5*x0+2*x1-.5*x2,c3=.5*(x2-xm1)+1.5*(x0-x1);
        return ((c3*f+c2)*f+c1)*f+x0;
    }
};

// An oscillator whose triangle is rounded toward a sine, as an analog one's corners are.
struct Lfo {
    double phase=0;
    void advance(double hz,double rate) noexcept {phase+=hz/rate;phase-=std::floor(phase);}
    // At `offset` cycles from the phase: 0 a triangle, 1 a sine, between them a rounded triangle.
    double value(double offset,double round) const noexcept {
        double p=phase+offset;p-=std::floor(p);
        const double triangle=p<.25 ? 4*p : p<.75 ? 2-4*p : 4*p-4;
        return (1-round)*triangle+round*std::sin(2*Pi*p);
    }
};

class Modulation final : public ProcessingNode {
    PrepareSpec spec;
    uint32_t type,stages;
    std::array<Line,2> lines;
    std::array<Svf,2> inputFilters,crossovers;
    std::array<Svf,3> outputFilters;
    std::array<Envelope,2> compressors;
    std::array<Envelope,3> expanders;
    std::array<Saturator,2> drives,loops;
    std::array<double,2> fedBack{};
    std::array<std::array<double,12>,2> allpass{};
    std::array<double,12> coefficients{};
    double light=0,drift=0;
    Lfo lfo,fast;
    Noise hiss{0x2545f491u},wander{0x9e3779b9u};
    Smoothed depth,mix,feedback,manual,width,age,drive,compander;
    double glide,compressorCoefficient,lampRise;

    void clear() noexcept {
        for(auto& line:lines)line.clear();
        for(auto& filter:inputFilters)filter.clear();
        for(auto& filter:crossovers)filter.clear();
        for(auto& filter:outputFilters)filter.clear();
        for(auto& envelope:compressors)envelope.clear();
        for(auto& envelope:expanders)envelope.clear();
        for(auto& saturator:drives)saturator.clear();
        for(auto& saturator:loops)saturator.clear();
        fedBack.fill(0);
        for(auto& states:allpass)states.fill(0);
        light=0;
    }
    void retarget(const NodeParameters& v) noexcept {
        depth.target=v[ModulationDepthPercent]/100;mix.target=v[ModulationMixPercent]/100;
        feedback.target=v[ModulationFeedbackPercent]/100;manual.target=v[ModulationManualMs];
        width.target=v[ModulationWidthPercent]/100;age.target=v[ModulationAgePercent]/100;
        drive.target=v[ModulationDrivePercent]/100;compander.target=v[ModulationCompanderPercent]/100;
    }
    static double driveGain(double amount) noexcept {return 1+15*amount*amount;}
    // Driven by `gain`, then brought back so that the compander's unity level passes at its own:
    // Drive adds the saturation of a louder signal, not its level.
    static double makeup(double gain) noexcept {return CompanderReference/Saturator::curve(CompanderReference*gain);}
    // Into the bucket-brigade line: compressed, driven, band-limited, with the chip's hiss.
    double intoLine(size_t c,double x,double squash,double gain,double inputG,double noise) noexcept {
        const double level=compressors[c].next(x,compressorCoefficient);
        const double compressed=x*std::clamp(std::pow(std::max(level,1e-5)/CompanderReference,-squash/2),.05,20.0);
        const double driven=drives[c](compressed*gain)*makeup(gain);
        return inputFilters[c].lowpass(driven,inputG)+noise;
    }
    // The line's bandwidth at `delayMs`: its clock's limit, which Age brings in, and the filters'.
    double bandwidth(double delayMs,double aged,double filtersHz) const noexcept {
        const double clock=BucketStagesQuarter/(delayMs/1000)*(1+3*(1-aged));
        return std::min(filtersHz,clock);
    }
    // Out of the line: the expander undoes the compressor; its slower detector makes it breathe.
    double expand(size_t voice,double y,double squash,double coefficient) noexcept {
        if(squash<=1e-6)return y;
        const double level=expanders[voice].next(y,coefficient);
        const double exponent=(squash/2)/(1-squash/2);
        return y*std::clamp(std::pow(std::max(level,1e-6)/CompanderReference,exponent),0.0,20.0);
    }
public:
    Modulation(const PrepareSpec& prepared,const NodeParameters& initial)
        :spec(prepared),type(static_cast<uint32_t>(initial[ModulationTypeIndex])),
         stages(static_cast<uint32_t>(initial[ModulationStagesIndex])) {
        if(!std::isfinite(spec.sampleRate) || spec.sampleRate<8000 || spec.sampleRate>192000 || spec.maxBlockFrames<32
            || spec.maxBlockFrames>MaxBlockFrames || spec.channels<1 || spec.channels>2 || !validModulationParameters(initial))
            throw std::invalid_argument(npl::tr("Invalid modulation preparation."));
        for(auto& line:lines)line.allocate(static_cast<size_t>(std::ceil(MaximumDelayMs/1000*spec.sampleRate))+8);
        glide=1-std::exp(-1/(.02*spec.sampleRate));
        compressorCoefficient=1-std::exp(-1/(.012*spec.sampleRate));
        lampRise=1-std::exp(-1/(.005*spec.sampleRate));
        retarget(initial);
        for(auto* value:{&depth,&mix,&feedback,&manual,&width,&age,&drive,&compander})value->reset(value->target);
    }
    bool process(const ProcessBlock& block,const NodeParameters& v) noexcept override {
        const uint32_t in=block.channels;
        if(!block.input || !block.output || block.frames==0 || block.frames>spec.maxBlockFrames || in<1 || in>2
            || modulationChannels(v,in)!=spec.channels)return false;
        const auto nextType=static_cast<uint32_t>(v[ModulationTypeIndex]),nextStages=static_cast<uint32_t>(v[ModulationStagesIndex]);
        if(nextType!=type || nextStages!=stages) {type=nextType;stages=nextStages;clear();}
        retarget(v);
        const double rate=spec.sampleRate,frames=block.frames;
        // The oscillator wanders a little, more with age: a slow random walk of its rate.
        drift+=(1-std::exp(-frames/(rate*.7)))*(wander.next()-drift);
        const double aged=age.value;
        const double hz=v[ModulationRateHz]*(1+2*aged*drift);
        const double filtersHz=20000*std::pow(.3,aged);
        const double inputG=svfGain(filtersHz,rate);
        const double hissLevel=1e-4*aged;
        const double expanderCoefficient=1-std::exp(-1/(.012*(1+.6*aged)*rate));
        const double lampFall=1-std::exp(-1/(.06*(1+aged)*rate));
        const uint32_t count=static_cast<uint32_t>(ModulationPhaserStages[std::min(stages,3u)]);
        const double crossoverG=svfGain(750,rate);
        for(uint32_t i=0;i<block.frames;++i) {
            const double d=depth.next(glide),m=mix.next(glide),fb=feedback.next(glide),man=manual.next(glide),
                w=width.next(glide),a=age.next(glide),gain=driveGain(drive.next(glide)),squash=compander.next(glide);
            const double left=block.input[0][i],right=in==2 ? block.input[1][i] : left;
            const double noise=hissLevel*hiss.next();
            lfo.advance(hz,rate);
            switch(type) {
            case ModulationChorus: {
                // Two voices on opposite phases of one oscillator, one to each side.
                lines[0].write(intoLine(0,left,squash,gain,inputG,noise));
                if(in==2)lines[1].write(intoLine(1,right,squash,gain,inputG,noise));
                const double u=lfo.value(0,.3),dl=7+3*d*u,dr=7-3*d*u;
                const double vl=expand(0,outputFilters[0].lowpass(lines[0].read(dl/1000*rate),svfGain(bandwidth(dl,a,filtersHz),rate)),squash,expanderCoefficient);
                const double vr=expand(1,outputFilters[1].lowpass(lines[in==2 ? 1 : 0].read(dr/1000*rate),svfGain(bandwidth(dr,a,filtersHz),rate)),squash,expanderCoefficient);
                const double mid=.5*(vl+vr),side=.5*(vl-vr)*w;
                block.output[0][i]=(1-m)*left+m*(mid+side);
                block.output[1][i]=(1-m)*right+m*(mid-side);
                break;
            }
            case ModulationThreeVoiceChorus: {
                // Three voices a third of a cycle apart, each on a slow and a fast oscillator, left,
                // centre and right.
                fast.advance(hz*5.3,rate);
                lines[0].write(intoLine(0,.5*(left+right),squash,gain,inputG,noise));
                std::array<double,3> voice{};
                for(size_t k=0;k<3;++k) {
                    const double offset=static_cast<double>(k)/3,u=.75*lfo.value(offset,.5)+.25*fast.value(offset,.9);
                    const double delay=8+2.5*d*u;
                    voice[k]=expand(k,outputFilters[k].lowpass(lines[0].read(delay/1000*rate),svfGain(bandwidth(delay,a,filtersHz),rate)),squash,expanderCoefficient);
                }
                const double toLeft=.5+.5*w,toRight=.5-.5*w;
                const double wl=.8*(toLeft*voice[0]+.7071*voice[1]+toRight*voice[2]);
                const double wr=.8*(toRight*voice[0]+.7071*voice[1]+toLeft*voice[2]);
                block.output[0][i]=(1-m)*left+m*wl;
                block.output[1][i]=(1-m)*right+m*wr;
                break;
            }
            case ModulationFlanger: {
                // The sweep from Manual, up and down by as much as two octaves of delay, the
                // feedback saturated inside the loop.
                const double delay=std::clamp(man*std::pow(4.0,d*lfo.value(0,.2)),.1,MaximumDelayMs-5);
                const double g=svfGain(bandwidth(delay,a,filtersHz),rate);
                for(uint32_t c=0;c<in;++c) {
                    const double x=c==0 ? left : right;
                    const double filtered=outputFilters[c].lowpass(lines[c].read(delay/1000*rate-1),g);
                    lines[c].write(intoLine(c,x,squash,gain,inputG,noise)+fb*loops[c](filtered*gain)*makeup(gain));
                    block.output[c][i]=(1-m)*x+m*expand(c,filtered,squash,expanderCoefficient);
                }
                break;
            }
            case ModulationVibrato: {
                // The pitch alone: the delayed sound, without the dry one.
                const double delay=5+4*d*lfo.value(0,.8);
                const double g=svfGain(bandwidth(delay,a,filtersHz),rate);
                for(uint32_t c=0;c<in;++c) {
                    lines[c].write(intoLine(c,c==0 ? left : right,squash,gain,inputG,noise));
                    block.output[c][i]=expand(c,outputFilters[c].lowpass(lines[c].read(delay/1000*rate),g),squash,expanderCoefficient);
                }
                break;
            }
            case ModulationPhaser: {
                // All-pass stages swept between 150 Hz and 2.4 kHz, the sweep bent as a transistor
                // bends it, each stage a little off with age, the feedback saturated.
                if(i%4==0) {
                    const double sweep=std::pow(.5+.5*d*lfo.value(0,.6),1.5);
                    const double centre=150*std::pow(16.0,sweep);
                    for(uint32_t k=0;k<count;++k) {
                        const double t=std::tan(Pi*std::min(centre*(1+.3*a*StageMismatch[k]),.45*rate)/rate);
                        coefficients[k]=(t-1)/(t+1);
                    }
                }
                for(uint32_t c=0;c<in;++c) {
                    const double x=c==0 ? left : right;
                    double y=drives[c]((x+fb*fedBack[c])*gain)*makeup(gain);
                    for(uint32_t k=0;k<count;++k) {
                        const double out=coefficients[k]*y+allpass[c][k];
                        allpass[c][k]=y-coefficients[k]*out;y=out;
                    }
                    fedBack[c]=y;
                    block.output[c][i]=(1-m)*x+m*y;
                }
                break;
            }
            default: {
                // Tremolo. Optical: a lamp that lights fast and dims slowly, seen by a photoresistor.
                // Bias: the level swings into a saturating stage. Harmonic: lows and highs swing
                // against each other.
                const double u=lfo.value(0,type==ModulationOpticalTremolo ? .4 : 1);
                if(type==ModulationOpticalTremolo) {
                    const double lamp=.5+.5*u;
                    light+=(lamp>light ? lampRise : lampFall)*(lamp-light);
                }
                for(uint32_t c=0;c<in;++c) {
                    const double x=c==0 ? left : right;
                    double y;
                    if(type==ModulationOpticalTremolo)y=x*(1-d*std::pow(std::max(light,0.0),.7));
                    else if(type==ModulationBiasTremolo)y=drives[c](x*(1-d*(.5+.5*u))*gain)*makeup(gain);
                    else {
                        const double low=crossovers[c].lowpass(x,crossoverG),high=x-low;
                        y=low*(1-d*(.5+.5*u))+high*(1-d*(.5-.5*u));
                    }
                    block.output[c][i]=y;
                }
                break;
            }
            }
            for(uint32_t c=0;c<spec.channels;++c)if(!std::isfinite(block.output[c][i]))return false;
        }
        return true;
    }
};
}

std::unique_ptr<ProcessingNode> createModulation(const PrepareSpec& spec,const NodeParameters& initial) {
    return std::make_unique<Modulation>(spec,initial);
}
}
