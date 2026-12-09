#include "reference.h"
#include <algorithm>
#include <cmath>
#include <numbers>

namespace reference {
std::array<unsigned,12> lengths(double fs,unsigned channel) {
    constexpr unsigned tuning[]{1116,1188,1277,1356,1422,1491,1557,1617,556,441,341,225};
    std::array<unsigned,12> result{};
    for(size_t i=0;i<12;++i)result[i]=unsigned(std::floor(std::floor(fs)*(tuning[i]+23*channel)/44100));
    return result;
}
namespace {
// The processor's wet signal is three times the network's output, as in JUCE.
constexpr double wetScale=3;
// Independent closed-form ramp; production accumulates steps instead.
struct Coefficient {
    double origin,target;size_t start=0,duration;bool moving=false;
    Coefficient(double initial,size_t count):origin(initial),target(initial),duration(count) {}
    double at(size_t frame) const {
        if(!moving || frame-start+1>=duration)return target;
        return origin+(target-origin)*double(frame-start+1)/double(duration);
    }
    void change(double next,size_t frame) {
        if(next==target)return;
        origin=frame?at(frame-1):origin;target=next;start=frame;moving=true;
    }
};
}
Signal recurrence(const Signal& in,double fs,unsigned channels,const namplivi::NodeParameters& initial,const std::vector<Event>& events) {
    const size_t count=in[0].size(),steps=size_t(std::ceil(.01*fs));
    Coefficient gain(.7+.28*initial[0]/100,steps),damp(.4*initial[1]/100,steps),mix(initial[2]/100,steps);
    std::vector<double> u(count),g(count),a(count),m(count);size_t event=0;
    for(size_t n=0;n<count;++n) {
        while(event<events.size() && events[event].frame==n) {
            const auto& p=events[event++].values;
            gain.change(.7+.28*p[0]/100,n);damp.change(.4*p[1]/100,n);mix.change(p[2]/100,n);
        }
        u[n]=.015*in[0][n]+(channels==2?.015*in[1][n]:0);
        g[n]=gain.at(n);a[n]=damp.at(n);m[n]=mix.at(n);
    }
    Signal result;
    for(unsigned c=0;c<channels;++c) {
        auto ls=lengths(fs,c);std::vector<double> sum(count,0);
        for(size_t i=0;i<8;++i) {
            std::vector<double> z(count,0);const size_t delay=ls[i];
            for(size_t n=delay;n<count;++n) {
                const size_t t=n-delay;
                const double previousInput=t?u[t-1]:0;
                const double previousGain=t?g[t-1]:(.7+.28*initial[0]/100);
                z[n]=u[t]+g[t]*(1-a[t])*z[t]+g[t]*a[t]/previousGain*(z[n-1]-previousInput);
            }
            for(size_t n=0;n<count;++n)sum[n]+=z[n];
        }
        for(size_t i=8;i<12;++i) {
            std::vector<double> next(count);const size_t delay=ls[i];
            for(size_t n=0;n<count;++n)next[n]=-sum[n]+(n>=delay?1.5*sum[n-delay]+.5*next[n-delay]:0);
            sum=std::move(next);
        }
        result[c].resize(count);
        for(size_t n=0;n<count;++n)result[c][n]=m[n]==0?in[c][n]:std::min(1.,2-2*m[n])*in[c][n]+std::min(1.,2*m[n])*wetScale*sum[n];
    }
    return result;
}
std::vector<double> impulse(size_t count,double fs,unsigned channel,double decay,double damping) {
    const auto ls=lengths(fs,channel);const double g=.7+.28*decay/100,a=.4*damping/100;
    std::vector<double> sum(count,0);
    for(size_t i=0;i<8;++i) {
        const size_t delay=ls[i];if(delay<count)sum[delay]+=1;
        for(size_t k=1;(k+1)*delay<count;++k) {
            const size_t origin=(k+1)*delay;double coefficient=std::pow(g*(1-a),double(k));
            for(size_t r=0;origin+r<count;++r) {
                sum[origin+r]+=coefficient;
                if(a==0)break;
                coefficient*=a*double(r+k)/double(r+1);
            }
        }
    }
    for(size_t i=8;i<12;++i) {
        std::vector<double> next(count);
        for(size_t n=0;n<count;++n)next[n]=-sum[n];
        double coefficient=1;
        for(size_t lag=ls[i];lag<count;lag+=ls[i],coefficient*=.5)
            for(size_t n=lag;n<count;++n)next[n]+=coefficient*sum[n-lag];
        sum=std::move(next);
    }
    for(auto& x:sum)x*=.015*wetScale;
    return sum;
}
std::complex<double> transfer(double fs,unsigned channel,double decay,double damping,double frequency) {
    const auto ls=lengths(fs,channel);const double g=.7+.28*decay/100,a=.4*damping/100;
    const auto z=std::polar(1.0,-2*std::numbers::pi*frequency/fs);
    std::complex<double> h=0;
    for(size_t i=0;i<8;++i) {auto delay=std::pow(z,ls[i]);h+=delay/(1.0-g*(1-a)*delay/(1.0-a*z));}
    h*=.015*wetScale;
    for(size_t i=8;i<12;++i) {auto delay=std::pow(z,ls[i]);h*=(-1.0+1.5*delay)/(1.0-.5*delay);}
    return h;
}
}
