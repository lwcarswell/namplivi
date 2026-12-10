#include "reference.h"
#include <algorithm>
#include <bit>
#include <cmath>
#include <cstdint>
#include <limits>
#include <numbers>
#include <stdexcept>

namespace reference {
namespace {
using Real=long double;
constexpr Real U=std::numeric_limits<double>::epsilon(); // Deliberately conservative 2^-52.
// Keep this integer operation out of floating-point callers: clang-cl /O2
// otherwise lowers zero canonicalization to a floating comparison, which DAZ
// makes treat subnormal targets as zero. This is a reference-only boundary.
#ifdef _MSC_VER
__declspec(noinline)
#else
__attribute__((noinline))
#endif
std::uint64_t targetIdentity(std::uint64_t encoded) {
    return (encoded<<1)==0 ? 0 : encoded;
}
Real target(size_t slot,double value,double fs) {
    const Real v=value,rate=fs;
    if(slot==0 || slot==4)return std::exp(std::log(Real(10))*v/20);
    if(slot==1)return 1-1/v;
    return std::exp(-(2*std::numbers::pi_v<Real>)*(1000/v)/rate);
}
Real targetError(size_t slot,double physical,Real value) {
    if((slot==0 || slot==4) && physical==0)return 0;
    if(slot==1 && physical==1)return 0;
    return 128*U*std::abs(value);
}
struct Affine {
    Real start=0,value=0,end=0,startError=0,error=0,endError=0;
    size_t age=0,duration=1;
    void initialize(Real v,Real e) {start=value=end=v;startError=error=endError=e;age=duration;}
    void change(Real v,Real e,size_t n) {start=value;startError=error;end=v;endError=e;age=0;duration=n;}
    void next() {
        if(age==duration)return;
        ++age;
        if(age==duration){value=end;error=endError;return;}
        const Real fraction=Real(age)/duration,scale=std::max(std::abs(start),std::abs(end));
        value=(1-fraction)*start+fraction*end;
        // Initial/target mapping allowance plus repeated-addition and affine-reference
        // roundoff. This is fixed before observations, never fitted to actual error.
        error=(1-fraction)*startError+fraction*endError+(16*age+32)*U*scale;
    }
};
}
Result closedSegments(const Signal& input,double rate,unsigned channels,const namplivi::NodeParameters& initial,const std::vector<Event>& events) {
    if(!std::isfinite(rate)||rate<8000||rate>192000||channels<1||channels>2)
        throw std::runtime_error("Reference outside prepared domain");
    for(unsigned c=0;c<channels;++c) {
        if(input[c].size()!=input[0].size())throw std::runtime_error("Reference channel lengths differ");
        for(double x:input[c])if(!std::isfinite(x)||std::abs(x)>1)
            throw std::runtime_error("Closed-segment oracle is limited to finite amplitudes <=1");
    }
    const auto validate=[](const namplivi::NodeParameters& p) {
        const auto threshold=targetIdentity(std::bit_cast<std::uint64_t>(p[0]));
        if(threshold && !(threshold>>63))throw std::runtime_error("Positive reference threshold");
        constexpr double low[]{-60,1,.1,10,-24},high[]{0,20,100,2000,24};
        for(size_t j=0;j<5;++j)if(!std::isfinite(p[j])||p[j]<low[j]||p[j]>high[j])throw std::runtime_error("Invalid reference target");
    };
    validate(initial);for(const auto& e:events)validate(e.values);
    const size_t count=input[0].size(),ramp=size_t(std::ceil(.005*rate));
    Result result;result.envelope.resize(count);
    for(unsigned c=0;c<channels;++c){result.output[c].resize(count);result.tolerance[c].resize(count);}
    std::array<Affine,5> values;std::array<double,5> physical{};
    for(size_t j=0;j<5;++j){physical[j]=initial[j];const Real v=target(j,initial[j],rate);values[j].initialize(v,targetError(j,initial[j],v));}
    Real envelope=0,anchor=0,detector=-1,logProduct=0,envelopeError=0,maximumInput=0;
    bool attacking=false;size_t event=0;
    for(size_t n=0;n<count;++n) {
        while(event<events.size() && events[event].frame==n) {
            const auto& p=events[event++].values;
            for(size_t j=0;j<5;++j)if(targetIdentity(std::bit_cast<std::uint64_t>(p[j]))!=targetIdentity(std::bit_cast<std::uint64_t>(physical[j]))) {
                const Real v=target(j,p[j],rate);values[j].change(v,targetError(j,p[j],v),ramp);physical[j]=p[j];
            }
        }
        for(auto& v:values)v.next();
        Real detected=std::abs(Real(input[0][n]));
        if(channels==2)detected=std::max(detected,std::abs(Real(input[1][n])));
        if(detected!=detector){detector=detected;anchor=envelope;logProduct=0;attacking=detector>anchor;}
        // Within a constant-detector segment the real solution never crosses its
        // endpoint. Sum logarithms of the varying coefficients, not the DSP's recurrence.
        logProduct+=std::log(values[attacking?2:3].value);
        envelope=anchor==0 ? -detector*std::expm1(logProduct) : detector+(anchor-detector)*std::exp(logProduct);
        maximumInput=std::max(maximumInput,detector);
        const Real coefficientError=std::max(values[2].error,values[3].error);
        const Real contraction=std::max(values[2].value,values[3].value)+coefficientError;
        if(!(contraction<1))throw std::runtime_error("Reference error bound lost contraction");
        envelopeError=contraction*envelopeError+maximumInput*(coefficientError+16*U);
        const Real threshold=values[0].value,slope=values[1].value,makeup=values[4].value;
        // Independent dB-domain hard-knee law using the derived coefficient schedule.
        const Real reductionDb=envelope<=threshold || slope==0 ? 0 : -slope*(20*std::log10(envelope)-20*std::log10(threshold));
        const Real gain=std::pow(Real(10),reductionDb/20);
        const Real thresholdLow=threshold-values[0].error;
        if(!(thresholdLow>0))throw std::runtime_error("Reference threshold error interval includes zero");
        const Real derivative=(slope+values[1].error)/std::max(thresholdLow,envelope-envelopeError);
        const Real logRange=maximumInput>thresholdLow ? std::log(maximumInput)-std::log(thresholdLow) : 0;
        const Real gainError=derivative*envelopeError+(slope+values[1].error)/thresholdLow*values[0].error
                            +values[1].error*logRange+256*U;
        result.envelope[n]=double(envelope);
        for(unsigned c=0;c<channels;++c) {
            const Real x=input[c][n],amplitude=std::abs(x);
            result.output[c][n]=double(x*(makeup*gain));
            result.tolerance[c][n]=double(amplitude*((makeup+values[4].error)*gainError+values[4].error)
                                      +32*U*amplitude*(makeup+values[4].error));
            if(!std::isfinite(result.output[c][n])||!std::isfinite(result.tolerance[c][n])||result.tolerance[c][n]<0||result.tolerance[c][n]>1e-5)
                throw std::runtime_error("Reference output or fixed error budget is not admissible");
        }
    }
    if(event!=events.size())throw std::runtime_error("Reference event not reached");
    return result;
}
double staticDb(double level,const namplivi::NodeParameters& p) {
    return (level<=p[0]?level:p[0]+(level-p[0])/p[1])+p[4];
}
double risingEnvelope(double amplitude,double rate,double milliseconds,size_t frames) {
    const Real exponent=-(2*std::numbers::pi_v<Real>)*(1000/Real(milliseconds))*Real(frames)/Real(rate);
    return double(-Real(amplitude)*std::expm1(exponent));
}
double descendingEnvelope(double previous,double amplitude,double rate,double milliseconds,size_t frames) {
    const Real exponent=-(2*std::numbers::pi_v<Real>)*(1000/Real(milliseconds))*Real(frames)/Real(rate);
    return double(Real(amplitude)+(Real(previous)-amplitude)*std::exp(exponent));
}
}
