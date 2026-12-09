#pragma once
// The room, plate and spring reverbs. Original code written from the published algorithms:
// J. Dattorro, "Effect Design, Part 1: Reverberator and Other Filters", JAES 1997 (the plate);
// a feedback delay network after Jot and Chaigne, 1991 (the room); V. Välimäki, J. Parker and
// J. S. Abel, "Parametric Spring Reverberation Effect", JAES 2010 (the spring).
// Each type renders one sample of a mono excitation into a left and a right output, in place in
// the storage the reverb hands it. No allocation, lock or call outside this file while processing.
#include "../reverb_contract.h"
#include <algorithm>
#include <array>
#include <cmath>
#include <numbers>

namespace namplivi::effects::reverbtypes {
struct DelayLine {
    double* data=nullptr;
    uint32_t length=0,position=0;
    double* attach(double* at,uint32_t size) noexcept {data=at;length=size;position=0;return at+size;}
    // The value written `delay` samples before the next write, 1 <= delay <= length.
    double read(uint32_t delay) const noexcept {
        uint32_t index=position+length-std::min(delay,length);
        if(index>=length)index-=length;
        return data[index];
    }
    double readFraction(double delay) const noexcept {
        const double whole=std::floor(delay);const double fraction=delay-whole;
        const auto first=static_cast<uint32_t>(whole);
        return read(first)+fraction*(read(first+1)-read(first));
    }
    void write(double value) noexcept {data[position]=value;if(++position==length)position=0;}
    void clear() noexcept {std::fill_n(data,length,0.);position=0;}
};
// (g + z^-N) / (1 + g z^-N) on the line's length.
inline double allpass(DelayLine& line,double input,double g) noexcept {
    const double delayed=line.read(line.length);
    const double inner=input-g*delayed;
    line.write(inner);
    return g*inner+delayed;
}
// A one-pole lowpass coefficient given at `reference` Hz, carried to `rate` with the same pole
// frequency: y = (1-c)x + c y.
inline double poleAt(double coefficient,double reference,double rate) noexcept {
    return coefficient<=0 ? 0 : std::pow(coefficient,reference/rate);
}
inline bool finite(double a,double b) noexcept {return std::isfinite(a) && std::isfinite(b);}

class Plate {
    std::array<DelayLine,4> diffusers;
    std::array<DelayLine,2> modulated;
    // d, e, f: left first delay, allpass, second delay; a, b, c: the same on the right.
    DelayLine d,e,f,a,b,c;
    double excursion=0,bandwidth=0,damping=0,decay=.5,diffusion=.5;
    double inputLowpass=0,leftLowpass=0,rightLowpass=0,phase=0,phaseStep=0;
    std::array<double,2> modulatedCentres{};
    // Dattorro's output taps at his rate, left then right, in the order render reads them.
    static constexpr std::array<uint32_t,14> TapReferences{266,2974,1913,1996,1990,187,1066,353,3627,1228,2673,2111,335,121};
    std::array<uint32_t,14> taps{};
public:
    double* attach(double* at,const ReverbLayout& l,double rate) noexcept {
        for(size_t i=0;i<4;++i)at=diffusers[i].attach(at,l.plateDiffusers[i]);
        for(size_t i=0;i<2;++i) {
            at=modulated[i].attach(at,l.plateModulated[i]);
            modulatedCentres[i]=std::floor(PlateModulated[i]*l.plateScale);
        }
        at=d.attach(at,l.plateTank[0]);at=e.attach(at,l.plateTank[1]);at=f.attach(at,l.plateTank[2]);
        at=a.attach(at,l.plateTank[3]);at=b.attach(at,l.plateTank[4]);at=c.attach(at,l.plateTank[5]);
        excursion=l.plateExcursion;
        for(size_t i=0;i<taps.size();++i)taps[i]=std::max<uint32_t>(1,static_cast<uint32_t>(std::floor(TapReferences[i]*l.plateScale)));
        bandwidth=poleAt(.0005,PlateReferenceRate,rate);
        phaseStep=2*std::numbers::pi/rate; // One cycle a second.
        return at;
    }
    void configure(double decayPercent,double dampingPercent,double rate) noexcept {
        decay=.25+.72*decayPercent/100;
        diffusion=std::clamp(decay+.15,.25,.5);
        damping=poleAt(.6*dampingPercent/100,PlateReferenceRate,rate);
    }
    void clear() noexcept {
        for(auto& line:diffusers)line.clear();
        for(auto& line:modulated)line.clear();
        for(auto* line:{&d,&e,&f,&a,&b,&c})line->clear();
        inputLowpass=leftLowpass=rightLowpass=phase=0;
    }
    bool render(double input,double& left,double& right) noexcept {
        inputLowpass=(1-bandwidth)*input+bandwidth*inputLowpass;
        double x=inputLowpass;
        x=allpass(diffusers[0],x,.75);x=allpass(diffusers[1],x,.75);
        x=allpass(diffusers[2],x,.625);x=allpass(diffusers[3],x,.625);
        const double leftIn=x+decay*c.read(c.length),rightIn=x+decay*f.read(f.length);
        phase+=phaseStep;if(phase>=2*std::numbers::pi)phase-=2*std::numbers::pi;
        const double sweep[2]{excursion*std::sin(phase),excursion*std::cos(phase)};
        const double ins[2]{leftIn,rightIn};double outs[2];
        for(size_t i=0;i<2;++i) {
            // A modulated allpass of coefficient -0.7: Dattorro's decay diffusion 1.
            auto& line=modulated[i];
            const double delayed=line.readFraction(modulatedCentres[i]+sweep[i]);
            const double inner=ins[i]+.7*delayed;
            line.write(inner);outs[i]=-.7*inner+delayed;
        }
        d.write(outs[0]);
        leftLowpass=(1-damping)*d.read(d.length)+damping*leftLowpass;
        f.write(allpass(e,decay*leftLowpass,diffusion));
        a.write(outs[1]);
        rightLowpass=(1-damping)*a.read(a.length)+damping*rightLowpass;
        c.write(allpass(b,decay*rightLowpass,diffusion));
        left=.6*(a.read(taps[0])+a.read(taps[1])-b.read(taps[2])+c.read(taps[3])
            -d.read(taps[4])-e.read(taps[5])-f.read(taps[6]));
        right=.6*(d.read(taps[7])+d.read(taps[8])-e.read(taps[9])+f.read(taps[10])
            -a.read(taps[11])-b.read(taps[12])-c.read(taps[13]));
        return finite(left,right) && finite(leftLowpass,rightLowpass);
    }
};

class Room {
    struct Tap {double ms,left,right;};
    static constexpr std::array<Tap,8> Taps{{{4.3,.84,.70},{7.1,.72,.80},{11.9,.62,.55},{15.3,.50,.58},
        {19.7,.42,.38},{24.1,.33,.36},{29.3,.26,.24},{35.9,.19,.21}}};
    // Output signs of the eight lines, left and right, and of their excitation.
    static constexpr std::array<double,8> LeftSigns{1,1,-1,1,-1,-1,1,-1},RightSigns{1,-1,1,1,-1,1,-1,-1},
        InputSigns{1,-1,1,-1,1,-1,1,-1};
    DelayLine early;
    std::array<DelayLine,8> lines;
    std::array<uint32_t,8> tapSamples{};
    std::array<double,8> gains{},lowpass{};
    uint32_t predelay=1;
    double damping=0;
public:
    double* attach(double* at,const ReverbLayout& l,double rate) noexcept {
        at=early.attach(at,l.roomEarly);
        for(size_t i=0;i<8;++i)at=lines[i].attach(at,l.roomLines[i]);
        for(size_t i=0;i<8;++i)tapSamples[i]=reverbSamples(Taps[i].ms,rate);
        predelay=reverbSamples(RoomPredelayMs,rate);
        return at;
    }
    void configure(double decayPercent,double dampingPercent,double rate) noexcept {
        const double seconds=.2*std::pow(10.,decayPercent/100);
        for(size_t i=0;i<8;++i)gains[i]=std::pow(10.,-3.*lines[i].length/(seconds*rate));
        damping=poleAt(.7*dampingPercent/100,48000,rate);
    }
    void clear() noexcept {early.clear();for(auto& line:lines)line.clear();lowpass={};}
    bool render(double input,double& left,double& right) noexcept {
        double earlyLeft=0,earlyRight=0;
        for(size_t i=0;i<8;++i) {
            const double value=early.read(tapSamples[i]);
            earlyLeft+=Taps[i].left*value;earlyRight+=Taps[i].right*value;
        }
        const double feed=.5*early.read(predelay);
        early.write(input);
        std::array<double,8> z;
        for(size_t i=0;i<8;++i)z[i]=lines[i].read(lines[i].length);
        double lateLeft=0,lateRight=0;
        for(size_t i=0;i<8;++i) {lateLeft+=LeftSigns[i]*z[i];lateRight+=RightSigns[i]*z[i];}
        // An orthonormal Hadamard matrix of order eight, in place.
        for(size_t span=1;span<8;span*=2)for(size_t i=0;i<8;i+=2*span)for(size_t j=i;j<i+span;++j) {
            const double sum=z[j]+z[j+span],difference=z[j]-z[j+span];z[j]=sum;z[j+span]=difference;
        }
        for(size_t i=0;i<8;++i) {
            lowpass[i]=(1-damping)*(z[i]/std::sqrt(8.))+damping*lowpass[i];
            const double stored=InputSigns[i]*feed+gains[i]*lowpass[i];
            if(!std::isfinite(stored))return false;
            lines[i].write(stored);
        }
        left=.5*earlyLeft+.35*lateLeft;right=.5*earlyRight+.35*lateRight;
        return finite(left,right);
    }
};

class Spring {
    struct Biquad {
        double b0=0,b1=0,b2=0,a1=0,a2=0,z1=0,z2=0;
        void lowpass(double hz,double q,double rate) noexcept {
            const double w=2*std::numbers::pi*std::min(hz,.45*rate)/rate,alpha=std::sin(w)/(2*q),cw=std::cos(w),a0=1+alpha;
            b0=(1-cw)/2/a0;b1=(1-cw)/a0;b2=b0;a1=-2*cw/a0;a2=(1-alpha)/a0;
        }
        double run(double x) noexcept {const double y=b0*x+z1;z1=b1*x-a1*y+z2;z2=b2*x-a2*y;return y;}
    };
    struct Network {
        DelayLine low,high;
        double* stages=nullptr; // SpringStages lines of springStretch samples, one shared position.
        std::array<double,SpringHighStages> highStates{};
        std::array<Biquad,2> smoothing;
        double lowpass=0,gainLow=0,gainHigh=0;
    };
    std::array<Network,2> networks;
    uint32_t channels=1,stretch=1,position=0;
    double damping=0;
    static constexpr double Dispersion=.75,HighDispersion=-.6;
public:
    double* attach(double* at,const ReverbLayout& l,double rate,uint32_t count) noexcept {
        channels=count;stretch=l.springStretch;
        for(uint32_t c=0;c<channels;++c) {
            auto& n=networks[c];
            at=n.low.attach(at,l.springLow[c]);at=n.high.attach(at,l.springHigh[c]);
            n.stages=at;at+=uint64_t(SpringStages)*stretch;
            // A fourth-order lowpass at the transition: the stretched allpasses repeat above it.
            n.smoothing[0].lowpass(SpringTransitionHz,.54,rate);n.smoothing[1].lowpass(SpringTransitionHz,1.31,rate);
        }
        return at;
    }
    void configure(double decayPercent,double dampingPercent,double rate) noexcept {
        const double seconds=.6*std::pow(6.,decayPercent/100);
        for(uint32_t c=0;c<channels;++c) {
            auto& n=networks[c];
            n.gainLow=std::pow(10.,-3.*n.low.length/(seconds*rate));
            n.gainHigh=std::pow(10.,-3.*n.high.length/(.6*seconds*rate));
        }
        damping=poleAt(.6*dampingPercent/100,48000,rate);
    }
    void clear() noexcept {
        position=0;
        for(uint32_t c=0;c<channels;++c) {
            auto& n=networks[c];
            n.low.clear();n.high.clear();std::fill_n(n.stages,uint64_t(SpringStages)*stretch,0.);
            n.highStates={};n.lowpass=0;
            for(auto& f:n.smoothing)f.z1=f.z2=0;
        }
    }
    bool render(double input,double& left,double& right) noexcept {
        double outs[2]{};
        for(uint32_t c=0;c<channels;++c) {
            auto& n=networks[c];
            const double returned=n.low.read(n.low.length);
            n.lowpass=(1-damping)*returned+damping*n.lowpass;
            double v=input+n.gainLow*n.lowpass;
            // Stretched first-order allpasses, (a + z^-K) / (1 + a z^-K): the spring's chirps.
            for(uint32_t s=0;s<SpringStages;++s) {
                double& cell=n.stages[uint64_t(s)*stretch+position];
                const double delayed=cell,inner=v-Dispersion*delayed;
                cell=inner;v=Dispersion*inner+delayed;
            }
            n.low.write(v);
            const double highReturned=n.high.read(n.high.length);
            double h=input+n.gainHigh*highReturned;
            for(auto& state:n.highStates) {
                const double inner=h-HighDispersion*state;
                h=HighDispersion*inner+state;state=inner;
            }
            n.high.write(h);
            outs[c]=n.smoothing[1].run(n.smoothing[0].run(returned))+.2*highReturned;
            if(!std::isfinite(outs[c]) || !std::isfinite(v) || !std::isfinite(h))return false;
        }
        if(++position==stretch)position=0;
        left=outs[0];right=channels==2?outs[1]:outs[0];
        return true;
    }
};
}
