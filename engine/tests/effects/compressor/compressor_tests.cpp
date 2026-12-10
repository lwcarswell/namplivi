#include "effects/compressor.h"
#include "reference.h"
#include "memory_probe.h"
#include <algorithm>
#include <array>
#include <bit>
#include <cmath>
#include <cstdio>
#include <cstring>
#include <limits>
#include <numbers>
#include <new>
#include <stdexcept>
#include <vector>
#include "tests/float_csr.h"

namespace {
using namespace namplivi;
using reference::Signal;
using reference::Event;
constexpr double Rates[]{8000,44100,48000,96000,192000,48000.25};
uint64_t checks=0,calls=0,mathCases=0,staticCases=0,timeCases=0,rampCases=0;
uint64_t bitDomainCases=0,bitRampCases=0,bitZeroCases=0,bitInvalidCases=0;
size_t concreteBytes=0;
double maximumError=0,maximumAllowedError=0,maximumExtremeRelativeError=0;
double maximumBitWaveformError=0;
const char* stage="initialization";
void require(bool value,const char* message){++checks;if(!value)throw std::runtime_error(message);}
NodeParameters parameters(double threshold=-18,double ratio=4,double attack=10,double release=100,double gain=0) {
    auto p=compressorDefaults();p[0]=threshold;p[1]=ratio;p[2]=attack;p[3]=release;p[4]=gain;return p;
}
Signal signal(size_t size,unsigned channels,double value=0) {
    Signal s;for(unsigned c=0;c<channels;++c)s[c].assign(size,value);return s;
}
bool process(ProcessingNode& node,const ProcessBlock& block,const NodeParameters& p) {
    const auto before=compressorprobe::allocations,freed=compressorprobe::deallocations;
    const bool ok=node.process(block,p);++calls;
    require(before==compressorprobe::allocations && freed==compressorprobe::deallocations,"process allocated or freed");return ok;
}
bool bits(double a,double b){return std::bit_cast<uint64_t>(a)==std::bit_cast<uint64_t>(b);}
void near(double actual,double expected,double tolerance,const char* message) {
    require(std::isfinite(actual)&&std::isfinite(expected)&&std::isfinite(tolerance)&&tolerance>=0,"nonfinite comparison operand or tolerance");
    const double error=std::abs(actual-expected);require(std::isfinite(error),"nonfinite comparison error");
    maximumError=std::max(maximumError,error);maximumAllowedError=std::max(maximumAllowedError,tolerance);
    if(error>tolerance)std::fprintf(stderr,"COMPARE stage=%s actual=%.17g expected=%.17g difference=%.17g tolerance=%.17g\n",stage,actual,expected,error,tolerance);
    require(error<=tolerance,message);
}
void relative(double actual,double expected,double tolerance,const char* message) {
    require(std::isfinite(actual)&&std::isfinite(expected)&&expected!=0&&std::isfinite(tolerance)&&tolerance>0,"invalid relative comparison");
    const double error=std::abs(actual/expected-1);require(std::isfinite(error),"nonfinite relative error");
    maximumExtremeRelativeError=std::max(maximumExtremeRelativeError,error);
    if(error>tolerance)std::fprintf(stderr,"RELATIVE stage=%s actual=%.17g expected=%.17g relative_error=%.17g tolerance=%.17g\n",stage,actual,expected,error,tolerance);
    require(error<=tolerance,message);
}
using Buffers=std::array<std::array<double,MaxBlockFrames+32>,2>;
void unchangedOutside(const Buffers& before,const Buffers& after,double* const* output,unsigned channels,unsigned frames) {
    for(unsigned c=0;c<2;++c)for(size_t n=0;n<after[c].size();++n) {
        const auto at=reinterpret_cast<uintptr_t>(&after[c][n]);bool writable=false;
        for(unsigned o=0;o<channels;++o) {
            const auto start=reinterpret_cast<uintptr_t>(output[o]);writable|=at>=start && at<start+frames*sizeof(double);
        }
        if(!writable)require(bits(before[c][n],after[c][n]),"write outside caller output range");
    }
}
// Modes: separate, in-place, forward/back partial, crossed, crossed partial.
Signal render(const Signal& in,const PrepareSpec& spec,const NodeParameters& initial,
              const std::vector<Event>& events={},const std::vector<unsigned>& partition={256},unsigned alias=0,bool zeros=false,bool sidechain=false) {
    auto node=effects::createCompressor(spec,initial);require(bool(node)&&node->latencyFrames()==0,"factory or algorithmic latency");
    const size_t total=in[0].size();auto result=signal(total,spec.channels);auto p=initial;
    Buffers source{},destination{},detector{};for(auto& channel:detector)channel.fill(std::numeric_limits<double>::quiet_NaN());
    size_t offset=0,event=0,part=0;
    while(offset<total) {
        while(event<events.size() && events[event].frame==offset)p=events[event++].values;
        unsigned frames=unsigned(std::min<size_t>({partition[part++%partition.size()],spec.maxBlockFrames,total-offset}));
        if(event<events.size())frames=unsigned(std::min<size_t>(frames,events[event].frame-offset));
        require(frames>0,"bad partition or event order");
        for(auto& channel:source)channel.fill(-789.25);for(auto& channel:destination)channel.fill(1234.5);
        const double* input[2]{},*external[2]{detector[0].data(),detector[1].data()};double* output[2]{};
        for(unsigned c=0;c<spec.channels;++c) {
            std::copy_n(in[c].data()+offset,frames,source[c].data()+8);input[c]=source[c].data()+8;
            const unsigned other=spec.channels==2?1-c:c;
            output[c]=alias==0?destination[c].data()+8:alias==1?source[c].data()+8:
                      alias==2?source[c].data()+9:alias==3?source[c].data()+7:
                      alias==4?source[other].data()+8:source[other].data()+(c?7:9);
        }
        const auto priorSource=source,priorDestination=destination;
        if(zeros)require(process(*node,{nullptr,nullptr,spec.channels,0},parameters(-60,1,100,2000,24)),"valid zero block");
        require(process(*node,{input,output,spec.channels,frames,sidechain?external:nullptr},p),"valid block refused");
        unchangedOutside(priorSource,source,output,spec.channels,frames);unchangedOutside(priorDestination,destination,output,spec.channels,frames);
        for(unsigned c=0;c<spec.channels;++c)std::copy_n(output[c],frames,result[c].data()+offset);
        offset+=frames;
    }
    require(event==events.size(),"unreached render event");return result;
}
void requireSameSignalBits(const Signal& a,const Signal& b,unsigned channels) {
    for(unsigned c=0;c<channels;++c){require(a[c].size()==b[c].size(),"different signal lengths");for(size_t n=0;n<a[c].size();++n)require(bits(a[c][n],b[c][n]),"partition or alias bit mismatch");}
}
void mathematical(const Signal& actual,const reference::Result& expected,unsigned channels) {
    ++mathCases;
    for(unsigned c=0;c<channels;++c)for(size_t n=0;n<actual[c].size();++n) {
        require(expected.tolerance[c][n]<=1e-5,"ordinary waveform rounding budget too broad");
        if(std::abs(actual[c][n]-expected.output[c][n])>expected.tolerance[c][n])std::fprintf(stderr,"WAVEFORM math_case=%llu channel=%u frame=%llu\n",mathCases,c,uint64_t(n));
        near(actual[c][n],expected.output[c][n],expected.tolerance[c][n],"closed segment waveform differs");
    }
}
void staticLaw() {
    // Fixed preparation chosen before testing. N makes the exact real residue
    // <= exp(-32); it is not an observed convergence or a loop-until-pass.
    for(double rate:Rates)for(double threshold:{-60.,-18.,0.})for(double offset:{-20.,-.001,0.,.001,12.,60.})
    for(double ratio:{1.,4.,20.})for(double makeup:{-24.,0.,24.}) {
        const auto p=parameters(threshold,ratio,.1,100,makeup);const double inputDb=threshold+offset;
        const double amplitude=std::pow(10.,inputDb/20.),gain=std::pow(10.,makeup/20.);
        const double k=2*std::numbers::pi*1000/(rate*.1);const size_t count=size_t(std::ceil(32/k));
        const double residue=std::exp(-k*count),T=std::pow(10.,threshold/20.),s=1-1/ratio;
        const double plateauBound=amplitude*gain*(s/T)*amplitude*residue;
        const double expected=std::pow(10.,reference::staticDb(inputDb,p)/20.);
        const double rounding=5e-11*std::abs(expected); // Separate predetermined arithmetic allowance.
        require(std::isfinite(plateauBound)&&std::isfinite(rounding)&&plateauBound>=0,"invalid a priori plateau bound");
        auto actual=render(signal(count,1,amplitude),{rate,256,1},p);
        near(actual[0].back(),expected,plateauBound+rounding,"static hard-knee law differs");++staticCases;
        std::printf("{\"static_case\":%llu,\"rate\":%.17g,\"input_db\":%.17g,\"threshold_db\":%.17g,\"ratio\":%.17g,\"makeup_db\":%.17g,\"frames\":%llu,\"plateau_bound\":%.17g,\"rounding_allowance\":%.17g,\"expected\":%.17g,\"actual\":%.17g}\n",
            staticCases,rate,inputDb,threshold,ratio,makeup,uint64_t(count),plateauBound,rounding,expected,actual[0].back());
    }
    // Published illustrative law, independent of the DSP: -20 + (0+20)/4 = -15 dB.
    near(reference::staticDb(0,parameters(-20,4)), -15,0,"static illustrative dB law");
}
void timeLaws() {
    for(double rate:Rates)for(auto times:std::array<std::array<double,2>,3>{{{.1,10},{10,100},{100,2000}}})for(unsigned channels:{1u,2u}) {
        const size_t up=size_t(std::ceil(rate*times[0]/1000)),down=size_t(std::ceil(rate*times[1]/1000)),quiet=size_t(std::ceil(rate*times[1]/4000));
        auto input=signal(up+down+quiet+17,channels);const auto p=parameters(-40,4,times[0],times[1]);
        for(unsigned c=0;c<channels;++c)for(size_t n=0;n<input[c].size();++n)input[c][n]=(c?.125:1.)*(n<up?.8:n<up+down?.2:n<up+down+quiet?0.:.02);
        auto expected=reference::closedSegments(input,rate,channels,p,{});auto actual=render(input,{rate,256,channels},p);
        mathematical(actual,expected,channels);
        const double top=reference::risingEnvelope(.8,rate,times[0],up);
        const double bottom=reference::descendingEnvelope(top,.2,rate,times[1],down);
        const double residual=reference::descendingEnvelope(bottom,0,rate,times[1],quiet);
        const double probeEnvelope=reference::descendingEnvelope(residual,.02,rate,times[1],1);
        require(residual>.02,"silent interval must leave observable envelope for following probe");
        const double probe=.02*std::pow(.01/probeEnvelope,.75);
        near(actual[0][up+down+quiet],probe,expected.tolerance[0][up+down+quiet]+1e-12,"first note probe omits own envelope update");
        near(expected.envelope[up-1],top,1e-10,"closed attack expression");
        near(expected.envelope[up+down-1],bottom,1e-10,"closed nonzero descent expression");
        near(expected.envelope[up+down+quiet-1],residual,1e-10,"closed silent release expression");
        const double firstEnvelope=reference::risingEnvelope(.8,rate,times[0],1);
        const double first=.8*(firstEnvelope<=.01?1:std::pow(.01/firstEnvelope,.75));
        near(actual[0][0],first,expected.tolerance[0][0]+1e-12,"first frame attack law");
        ++timeCases;std::printf("{\"time_case\":%llu,\"rate\":%.17g,\"channels\":%u,\"attack_ms\":%.17g,\"release_ms\":%.17g,\"up_frames\":%llu,\"down_frames\":%llu,\"silent_frames\":%llu,\"silent_envelope_expected\":%.17g,\"first_probe_expected\":%.17g,\"first_probe_actual\":%.17g}\n",timeCases,rate,channels,times[0],times[1],uint64_t(up),uint64_t(down),uint64_t(quiet),residual,probe,actual[0][up+down+quiet]);
    }
}
void rampAndPartition() {
    for(double rate:Rates)for(unsigned channels:{1u,2u}) {
        const size_t N=size_t(std::ceil(.005*rate)),total=6*N+1301;auto input=signal(total,channels);
        for(unsigned c=0;c<channels;++c)for(size_t n=0;n<total;++n)input[c][n]=(c?-.125:1.)*(n<2*N?.8:n<3*N?.2:n<4*N?0.:.3);
        const auto initial=parameters(-18,4,10,100,0),b=parameters(-30,10,80,1200,12),unity=parameters(-10,1,.1,20,-12);
        auto attackOnly=initial;attackOnly[2]=100;auto gainOnly=attackOnly;gainOnly[4]=24;
        std::vector<Event> events{{N/3,b},{N/2,b},{2*N/3,unity},{N+1,initial},{2*N+17,attackOnly},{3*N+1,gainOnly},{3*N+2,attackOnly},{4*N+1,gainOnly}};
        const auto oracle=reference::closedSegments(input,rate,channels,initial,events);
        const auto canonical=render(input,{rate,256,channels},initial,events);mathematical(canonical,oracle,channels);
        for(unsigned prepared:{32u,97u,128u,160u,256u})requireSameSignalBits(render(input,{rate,prepared,channels},initial,events,{1,97,160,32,256},0,true,true),canonical,channels);
        for(unsigned alias=1;alias<=5;++alias)requireSameSignalBits(render(input,{rate,256,channels},initial,events,{1,97,160},alias,true),canonical,channels);
        // Each independent physical slot gets its own target change, repeated
        // publication, reversal from attained state and exact full endpoint.
        for(size_t slot=0;slot<5;++slot) {
            auto changed=initial;changed[slot]=b[slot];std::vector<Event> one{{1,changed},{N/2,changed},{N/2+1,initial},{2*N+1,changed}};
            mathematical(render(input,{rate,256,channels},initial,one),reference::closedSegments(input,rate,channels,initial,one),channels);
        }
        auto constant=signal(2*N+5,channels,.25);const auto p=parameters(0,1,10,100,0),raised=parameters(0,1,10,100,24);
        auto gain=render(constant,{rate,256,channels},p,{{0,raised},{N/2,raised}});
        const double target=std::pow(10.,24./20.);
        for(size_t n=0;n<gain[0].size();++n) {
            const double expected=.25*(1+(target-1)*std::min<double>(double(n+1)/N,1));
            near(gain[0][n],expected,3e-12,"makeup ramp first step, duration or duplicate target");
        }
        require(bits(gain[0][N-1],.25*target)&&bits(gain[0][N],.25*target),"makeup endpoint not exact");
        ++rampCases;std::printf("{\"ramp_case\":%llu,\"rate\":%.17g,\"channels\":%u,\"ramp_frames\":%llu,\"status\":\"PASS\"}\n",rampCases,rate,channels,uint64_t(N));
    }
}
void linkedChannels() {
    for(double rate:Rates) {
        const size_t total=size_t(std::ceil(.02*rate))+97;const auto p=parameters(-30,8,.1,100,6);
        auto mono=signal(total,1,.8);auto coherent=signal(total,2,.8),opposed=coherent,leftStrong=coherent,rightStrong=coherent,onlyRight=coherent,switched=coherent;
        for(size_t n=0;n<total;++n) {
            opposed[1][n]=-.8;leftStrong[1][n]=.1;rightStrong[0][n]=.1;onlyRight[0][n]=0;
            switched[0][n]=n<total/2?.8:.1;switched[1][n]=n<total/2?.1:-.8;
        }
        const auto single=render(mono,{rate,256,1},p);
        const auto both=render(coherent,{rate,256,2},p),opposite=render(opposed,{rate,256,2},p);
        const auto left=render(leftStrong,{rate,256,2},p),right=render(rightStrong,{rate,256,2},p),only=render(onlyRight,{rate,256,2},p);
        for(const auto* in:{&coherent,&opposed,&leftStrong,&rightStrong,&onlyRight,&switched})mathematical(render(*in,{rate,256,2},p),reference::closedSegments(*in,rate,2,p,{}),2);
        for(size_t n=0;n<total;++n) {
            require(bits(single[0][n],both[0][n])&&bits(both[0][n],both[1][n]),"mono/coherent stereo linkage");
            require(bits(both[0][n],opposite[0][n])&&bits(-opposite[0][n],opposite[1][n]),"opposed inputs cancelled detector or changed gain");
            require(bits(left[0][n]*.125,left[1][n])&&bits(right[1][n]*.125,right[0][n]),"weak channel not attenuated with dominant side");
            require(bits(left[0][n],right[1][n])&&only[0][n]==0&&bits(only[1][n],both[1][n]),"side exchange or right-only detector");
        }
    }
}
void observableUnityAndPhysicalTargets() {
    constexpr double rate=48000;const size_t N=240,warm=N+7;
    const auto initial=parameters(-40,1,100,2000,0);auto compressed=initial;compressed[1]=20;
    auto input=signal(warm+3*N+17,1,.02);std::fill_n(input[0].begin(),warm,.8);
    std::vector<Event> events{{warm,compressed},{warm+N+1,initial},{warm+2*N+1,compressed}};
    const auto expected=reference::closedSegments(input,rate,1,initial,events);
    const auto actual=render(input,{rate,256,1},initial,events);
    mathematical(actual,expected,1);
    const double prior=reference::risingEnvelope(.8,rate,100,warm),firstEnvelope=reference::descendingEnvelope(prior,.02,rate,2000,1);
    require(prior>.02,"unity-ratio envelope probe precondition");
    const double first=.02*std::pow(.01/firstEnvelope,.95/N);
    near(actual[0][warm],first,expected.tolerance[0][warm]+1e-12,"ratio one failed to preserve envelope, including probe update");
    require(actual[0][warm]<.02,"unity-return probe must observe compression");

    auto a=parameters(-40,8,.1,10,0),b=a,c=a;b[3]=2000;c[3]=std::nextafter(2000.,0.);
    const auto coeff=[](double release){return std::exp(-2*std::numbers::pi*1000/(48000*release));};
    require(b[3]!=c[3]&&coeff(b[3])==coeff(c[3]),"adjacent physical release targets must share rounded coefficient in this fixture");
    auto releaseInput=signal(4*N+97,1,.02);std::fill_n(releaseInput[0].begin(),N+9,.8);
    std::vector<Event> retarget{{N+9,b},{N+9+N/3,c}};
    auto ref=reference::closedSegments(releaseInput,rate,1,a,retarget);
    mathematical(render(releaseInput,{rate,256,1},a,retarget),ref,1);
    auto noRestart=render(releaseInput,{rate,256,1},a,{{N+9,b}});
    double separation=0;for(size_t n=0;n<noRestart[0].size();++n)separation=std::max(separation,std::abs(noRestart[0][n]-ref.output[0][n]));
    const double allowed=*std::max_element(ref.tolerance[0].begin(),ref.tolerance[0].end());
    require(separation>std::max(1e-7,10*allowed),"physical-target restart fixture is not discriminating");
    std::printf("{\"unity_probe_expected\":%.17g,\"unity_probe_actual\":%.17g,\"physical_target_restart_separation\":%.17g}\n",first,actual[0][warm],separation);
}
void preparationAndMemory() {
    const size_t base=compressorprobe::live;const auto alloc=compressorprobe::allocations;
    compressorprobe::peak=base;
    {auto node=effects::createCompressor({192000,256,2},compressorDefaults());require(bool(node)&&node->latencyFrames()==0,"concrete factory");
     concreteBytes=compressorprobe::live-base;
     require(compressorprobe::allocations-alloc==1,"factory must have one concrete allocation");
     require(concreteBytes>=CompressorScratchBytes&&compressorprobe::peak-base+CompressorPreparationReserveBytes<=CompressorInstanceMemoryBytes,"concrete state/scratch exceeds memory budget");}
    require(compressorprobe::live==base,"factory/destruction leaked");
    compressorprobe::failAfter=0;bool allocationFailed=false;
    try{auto refused=effects::createCompressor({48000,256,2},compressorDefaults());}catch(const std::bad_alloc&){allocationFailed=true;}
    compressorprobe::failAfter=std::numeric_limits<size_t>::max();require(allocationFailed&&compressorprobe::live==base,"allocation failure not cleanly propagated");
    for(double rate:Rates)for(unsigned frames:{32u,97u,128u,160u,256u})for(unsigned channels:{1u,2u}) {
        auto node=effects::createCompressor({rate,frames,channels},compressorDefaults());require(bool(node),"valid preparation refused");
    }
    std::vector<PrepareSpec> invalid{{std::numeric_limits<double>::quiet_NaN(),256,1},{std::numeric_limits<double>::infinity(),256,1},
        {std::nextafter(8000.,0.),256,1},{std::nextafter(192000.,std::numeric_limits<double>::infinity()),256,1},{48000,31,1},{48000,257,1},{48000,256,0},{48000,256,3}};
    for(const auto& spec:invalid){bool refused=false;try{auto node=effects::createCompressor(spec,compressorDefaults());}catch(const std::invalid_argument&){refused=true;}require(refused,"invalid preparation accepted");}
    constexpr double minimum[]{-60,1,.1,10,-24},maximum[]{0,20,100,2000,24};
    for(size_t slot=0;slot<5;++slot) {
        for(double value:{minimum[slot],maximum[slot]}){auto p=compressorDefaults();p[slot]=value;require(bool(effects::createCompressor({48000,32,1},p)),"parameter endpoint refused");}
        for(double value:{std::nextafter(minimum[slot],-std::numeric_limits<double>::infinity()),std::nextafter(maximum[slot],std::numeric_limits<double>::infinity()),std::numeric_limits<double>::quiet_NaN(),std::numeric_limits<double>::infinity(),-std::numeric_limits<double>::infinity()}) {
            auto p=compressorDefaults();p[slot]=value;bool refused=false;try{auto node=effects::createCompressor({48000,256,2},p);}catch(const std::invalid_argument&){refused=true;}require(refused,"invalid factory parameter accepted");
        }
    }
    require(compressorprobe::live==base+invalid.capacity()*sizeof(PrepareSpec),"unexpected allocation survives preparation tests");
    std::printf("{\"concrete_allocation_bytes\":%llu,\"fixed_scratch_bytes\":%llu,\"reserve_bytes\":%llu,\"instance_limit_bytes\":%llu,\"allocation_failure\":\"PASS\"}\n",uint64_t(concreteBytes),CompressorScratchBytes,CompressorPreparationReserveBytes,CompressorInstanceMemoryBytes);
}
void invalidCallsPreserveState() {
    const auto initial=parameters(-24,8,10,100,0),changed=parameters(-60,20,.1,2000,24);
    const auto active=parameters(-30,4,80,1200,-12);
    constexpr unsigned frames=97;Buffers source{},out{},witnessOut{};
    static_assert(frames<240 && 2*frames>240-frames); // In flight, then past its original endpoint.
    for(auto& c:source)c.fill(.3);for(auto& c:out)c.fill(17.25);for(auto& c:witnessOut)c.fill(17.25);
    const double* in[]{source[0].data()+8,source[1].data()+8};double* output[]{out[0].data()+8,out[1].data()+8};double* witnessOutput[]{witnessOut[0].data()+8,witnessOut[1].data()+8};
    auto exercise=[&](auto badCall) {
      for(bool ramping:{false,true}) {
        auto node=effects::createCompressor({48000,128,2},initial),witness=effects::createCompressor({48000,128,2},initial);
        require(process(*node,{in,output,2,frames},initial)&&process(*witness,{in,witnessOutput,2,frames},initial),"state prelude");
        const auto& continuing=ramping?active:initial;
        if(ramping)require(process(*node,{in,output,2,frames},active)&&process(*witness,{in,witnessOutput,2,frames},active),"in-flight state prelude");
        const auto savedSource=source,savedOut=out;
        require(!badCall(*node),"invalid process call accepted");
        require(std::memcmp(&out,&savedOut,sizeof(out))==0&&std::memcmp(&source,&savedSource,sizeof(source))==0,"invalid call changed caller buffers");
        // Continuing the already active target must not restart its remaining
        // 143 steps as a new 240-step ramp. A rejected target adopted without
        // advancing coefficients is invisible in the stable case, but not here.
        // Two blocks cover the original endpoint and 51 plateau frames.
        for(unsigned continuation=0;continuation<2;++continuation) {
            require(process(*node,{in,output,2,frames},continuing)&&process(*witness,{in,witnessOutput,2,frames},continuing),"valid continuation after rejection");
            for(unsigned c=0;c<2;++c)for(unsigned n=0;n<frames;++n)require(bits(output[c][n],witnessOutput[c][n]),ramping?"prevalidation changed in-flight targets, ramps or envelope":"prevalidation changed stable targets, ramps or envelope");
        }
      }
    };
    for(size_t slot=0;slot<5;++slot)for(double bad:{std::numeric_limits<double>::quiet_NaN(),std::numeric_limits<double>::infinity(),-std::numeric_limits<double>::infinity(),-100.,3000.}) {
        auto p=changed;p[slot]=bad;exercise([&](auto& node){return process(node,{in,output,2,frames},p);});
    }
    for(unsigned channel=0;channel<2;++channel)for(unsigned at:{0u,frames-1})for(double bad:{std::numeric_limits<double>::quiet_NaN(),std::numeric_limits<double>::infinity(),-std::numeric_limits<double>::infinity()}) {
        exercise([&](auto& node){const double old=source[channel][8+at];source[channel][8+at]=bad;const bool ok=process(node,{in,output,2,frames},changed);source[channel][8+at]=old;return ok;});
    }
    exercise([&](auto& node){return process(node,{in,output,1,frames},changed);});
    exercise([&](auto& node){return process(node,{in,output,2,129},changed);});
    exercise([&](auto& node){return process(node,{nullptr,output,2,frames},changed);});
    exercise([&](auto& node){return process(node,{in,nullptr,2,frames},changed);});
    const double* badInput[]{in[0],nullptr};double* badOutput[]{output[0],nullptr};
    exercise([&](auto& node){return process(node,{badInput,output,2,frames},changed);});
    exercise([&](auto& node){return process(node,{in,badOutput,2,frames},changed);});
    double* overlap[]{output[0],output[0]+1};exercise([&](auto& node){return process(node,{in,overlap,2,frames},changed);});
    double* identical[]{output[0],output[0]};exercise([&](auto& node){return process(node,{in,identical,2,frames},changed);});
    // Zero calls with a new valid target must preserve an in-flight ramp too.
    auto input=signal(1500,2,.3);std::vector<Event> events{{17,changed},{500,initial}};
    requireSameSignalBits(render(input,{48000,97,2},initial,events,{97},0,true),render(input,{48000,97,2},initial,events,{97}),2);
}
void extremeAndLateFaults() {
    const double largest=std::numeric_limits<double>::max();
    for(double amplitude:{1e300,largest}) {
        const auto p=parameters(-60,20,.1,100,24);auto input=signal(97,2,amplitude);for(auto& x:input[1])x=-amplitude*.125;
        const auto actual=render(input,{48000,128,2},p);
        for(size_t n=0;n<actual[0].size();++n) {
            const double envelope=reference::risingEnvelope(amplitude,48000,.1,n+1);
            // Difference-of-logs oracle in dB/output log domain avoids E/T and
            // x*M overflow for the largest finite input. No product instance witness.
            const double logOutput=std::log(amplitude)-.95*(std::log(envelope)-std::log(.001))+24*std::log(10.)/20;
            const double expected=std::exp(logOutput);
            relative(actual[0][n],expected,2e-10,"large finite input falsely failed or attenuated incorrectly");
            relative(actual[1][n],-.125*expected,2e-10,"large stereo linkage");
        }
    }
    for(double value:{1e-280,-1e-280,1e-200,-1e-200})for(double makeup:{-24.,0.,24.}) {
        const auto p=parameters(-60,1,100,2000,makeup);const auto out=render(signal(97,1,value),{192000,128,1},p);
        for(double actual:out[0])relative(actual,value*std::pow(10.,makeup/20),2e-12,"normal tiny value lost to a hidden silence threshold");
    }
    for(double makeup:{-24.,0.}) {
        const auto out=render(signal(17,1,largest),{8000,32,1},parameters(-60,1,100,2000,makeup));
        for(double actual:out[0])relative(actual,largest*std::pow(10.,makeup/20),2e-12,"finite unity-ratio maximum input refused");
    }
    const auto flushed=render(signal(17,1,std::numeric_limits<double>::denorm_min()),{48000,32,1},parameters(0,1,10,100,0));
    for(double x:flushed[0])require(x==0,"engine FTZ/DAZ subnormal convention");
    // Last frame overflows true output under +24 dB, after a valid prefix has
    // already been staged. Check all source/output bytes for every alias shape.
    for(unsigned alias=0;alias<=5;++alias)for(unsigned failingChannel:{0u,1u}) {
        constexpr unsigned frames=97;Buffers source{},destination{};
        for(auto& c:source)c.fill(.01);for(auto& c:destination)c.fill(321.25);
        source[failingChannel][8+frames-1]=largest;
        const double* in[]{source[0].data()+8,source[1].data()+8};double* out[2]{};
        for(unsigned c=0;c<2;++c)out[c]=alias==0?destination[c].data()+8:alias==1?source[c].data()+8:alias==2?source[c].data()+9:alias==3?source[c].data()+7:alias==4?source[1-c].data()+8:source[1-c].data()+(c?7:9);
        const auto savedSource=source,savedDestination=destination;const auto p=parameters(-60,1,10,100,24);auto node=effects::createCompressor({48000,128,2},p);
        require(!process(*node,{in,out,2,frames},p),"true late output overflow accepted");
        require(std::memcmp(&source,&savedSource,sizeof(source))==0&&std::memcmp(&destination,&savedDestination,sizeof(destination))==0,"late arithmetic fault exposed partial output");
        // Deliberately no assertion about restoring internal state after this fault.
    }
}
// Dedicated regressions for exact bounds and target identity under DAZ. Expected
// identities are explicit case data, never calls to either the product's helper
// or the reference's canonicalizer.
struct EncodedCase {uint64_t encoding;bool thresholdAccepted;bool restartsFromZero;};
constexpr uint64_t SignBit=0x8000000000000000ULL;
constexpr EncodedCase EncodedCases[]{
    {0x0000000000000000ULL,true,false}, {0x8000000000000000ULL,true,false},
    {0x0000000000000001ULL,false,true}, {0x8000000000000001ULL,true,true},
    {0x0010000000000000ULL,false,true}, {0x8010000000000000ULL,true,true}
};
void bitParameterDomain() {
    struct Restore {unsigned value=_mm_getcsr();~Restore(){_mm_setcsr(value);}} restore;
    for(unsigned mode:{0u,0x8000u,0x0040u,0x8040u}) {
        _mm_setcsr((restore.value&~0x8040u)|mode);
        for(size_t slot:{size_t(0),size_t(4)})for(const auto& item:EncodedCases) {
            auto p=compressorDefaults();p[slot]=std::bit_cast<double>(item.encoding);
            const auto observed=std::bit_cast<uint64_t>(p[slot]);
            std::printf("{\"bit_domain_candidate\":%llu,\"mxcsr_mode\":%u,\"slot\":%llu,\"requested_bits\":\"%016llx\",\"observed_bits\":\"%016llx\"}\n",bitDomainCases+1,mode,uint64_t(slot),item.encoding,observed);
            require(observed==item.encoding,"injected domain bits changed before validation");
            const bool accepted=slot==4 || item.thresholdAccepted;
            require(validCompressorParameters(p)==accepted,"encoded parameter domain differs");
            bool created=false;
            try{auto node=effects::createCompressor({48000,256,1},p);created=bool(node);}
            catch(const std::invalid_argument&){}
            require(created==accepted,"encoded factory parameter domain differs");
            require(std::bit_cast<uint64_t>(p[slot])==item.encoding,"factory changed encoded parameter");
            ++bitDomainCases;
        }
    }
}
void compareBitWaveform(const Signal& actual,const Signal& expected,double tolerance) {
    require(actual[0].size()==expected[0].size(),"encoded waveform length");
    for(size_t n=0;n<actual[0].size();++n) {
        if(std::abs(actual[0][n]-expected[0][n])>tolerance)
            std::fprintf(stderr,"BIT_WAVEFORM frame=%llu\n",uint64_t(n));
        near(actual[0][n],expected[0][n],tolerance,"encoded target differs from independent affine expectation");
        maximumBitWaveformError=std::max(maximumBitWaveformError,std::abs(actual[0][n]-expected[0][n]));
    }
}
Signal renderBitZeroTarget(const Signal& input,const NodeParameters& initial,
                           const NodeParameters& zero,const NodeParameters& proposed,size_t slot,uint64_t encoding) {
    auto node=effects::createCompressor({48000,97,1},initial);auto output=signal(input[0].size(),1);
    size_t offset=0;
    while(offset<input[0].size()) {
        if(offset==97) {
            require(std::bit_cast<uint64_t>(proposed[slot])==encoding,"zero-frame target bits changed");
            require(process(*node,{nullptr,nullptr,1,0},proposed),"valid encoded zero-frame call refused");
        }
        const unsigned frames=unsigned(std::min<size_t>(97,input[0].size()-offset));
        const double* in[]{input[0].data()+offset};double* out[]{output[0].data()+offset};
        require(process(*node,{in,out,1,frames},zero),"encoded zero-frame continuation refused");
        offset+=frames;
    }
    return output;
}
void bitTargetRamps() {
    constexpr double rate=48000,U=std::numeric_limits<double>::epsilon();
    constexpr size_t N=240,changeAt=97,repeatAt=150,total=changeAt+N+97;
    for(size_t slot:{size_t(0),size_t(4)}) {
        const auto initial=slot==0?parameters(-60,4,.1,100,0):parameters(0,1,10,100,24);
        auto zero=initial;zero[slot]=0.;
        const double x=slot==0?1.:.25,origin=slot==0?.001:std::pow(10.,24./20.);
        const double fraction=double(changeAt)/N,attained=(1-fraction)*origin+fraction;
        const auto affine=[&](size_t n,bool restart) {
            if(restart && n>=changeAt) {
                const double f=std::min(1.,double(n-changeAt+1)/N);
                return (1-f)*attained+f;
            }
            const double f=std::min(1.,double(n+1)/N);
            return (1-f)*origin+f;
        };
        // Fixed numerical allowances and analytic separation are checked before
        // any render, never inferred from an observed product/reference error.
        const double coefficientAllowance=(8*N+256)*U*std::max(1.,origin);
        const double attack=std::exp(-2*std::numbers::pi*1000/(rate*.1));
        const double envelopeAllowance=512*U/(1-attack),firstThreshold=.001+(1-.001)/N;
        const double numericalAllowance=slot==4?x*coefficientAllowance+256*U*x*origin:
            .75/firstThreshold*coefficientAllowance+.75/.7*envelopeAllowance+256*U;
        const double tolerance=slot==4?3e-12:1e-10;
        require(numericalAllowance<tolerance,"fixed encoded waveform reserve is insufficient");
        require(1-attack>=.7 && std::exp(-2*std::numbers::pi*1000*N/(rate*.1))<=.01,"closed envelope separation prerequisites");
        const double cAtOldEnd=affine(N-1,true),separationFloor=slot==4?.8:.1;
        const double analyticSeparation=slot==4?x*std::abs(cAtOldEnd-1):1-std::pow(cAtOldEnd/.99,.75);
        require(analyticSeparation-2*tolerance>separationFloor,"encoded restart has insufficient analytic separation");
        auto input=signal(total,1,x),ordinaryExpected=signal(total,1),restartExpected=signal(total,1);
        for(size_t n=0;n<total;++n) {
            const double envelope=slot==0?reference::risingEnvelope(1,rate,.1,n+1):1;
            for(bool restart:{false,true}) {
                const double c=affine(n,restart);
                const double expected=slot==4?x*c:envelope<=c?1:std::pow(c/envelope,.75);
                (restart?restartExpected:ordinaryExpected)[0][n]=expected;
            }
        }
        const auto baseline=render(input,{rate,256,1},initial,{{0,zero}});
        compareBitWaveform(baseline,ordinaryExpected,tolerance);
        for(const auto& item:EncodedCases) {
            if(slot==0 && !item.thresholdAccepted)continue;
            auto target=zero,repeated=zero;target[slot]=std::bit_cast<double>(item.encoding);
            const uint64_t repeatedBits=item.restartsFromZero?item.encoding:(item.encoding^SignBit);
            repeated[slot]=std::bit_cast<double>(repeatedBits);
            std::printf("{\"bit_ramp_candidate\":%llu,\"slot\":%llu,\"target_bits\":\"%016llx\",\"repeated_bits\":\"%016llx\",\"expected_restart\":%s,\"affine_tolerance\":%.17g,\"analytic_separation\":%.17g,\"separation_floor\":%.17g}\n",bitRampCases+1,uint64_t(slot),item.encoding,repeatedBits,item.restartsFromZero?"true":"false",tolerance,analyticSeparation,separationFloor);
            require(std::bit_cast<uint64_t>(target[slot])==item.encoding && std::bit_cast<uint64_t>(repeated[slot])==repeatedBits,"injected ramp target bits changed");
            require(validCompressorParameters(target)&&validCompressorParameters(repeated),"valid encoded ramp targets rejected");
            require(bits(std::pow(10.,target[slot]/20.),1.),"encoded target must map to coefficient one");
            const std::vector<Event> events{{0,zero},{changeAt,target},{repeatAt,repeated}};
            const auto& expected=item.restartsFromZero?restartExpected:ordinaryExpected;
            const auto oracle=reference::closedSegments(input,rate,1,initial,events);
            compareBitWaveform(oracle.output,expected,tolerance);
            const auto actual=render(input,{rate,256,1},initial,events,{97,160,32});
            compareBitWaveform(actual,expected,tolerance);
            if(item.restartsFromZero)
                require(std::abs(actual[0][N-1]-baseline[0][N-1])>separationFloor,"new encoded target failed observable restart");
            else requireSameSignalBits(actual,baseline,1);
            ++bitRampCases;
            const auto withZero=renderBitZeroTarget(input,initial,zero,target,slot,item.encoding);
            compareBitWaveform(withZero,ordinaryExpected,tolerance);
            requireSameSignalBits(withZero,baseline,1);++bitZeroCases;
        }
    }
}
void bitInvalidThresholdCalls() {
    constexpr unsigned frames=97;
    for(uint64_t encoding:{uint64_t(0x1),uint64_t(0x0010000000000000ULL)})
    for(unsigned rejectedFrames:{0u,frames})for(bool ramping:{false,true}) {
        const auto initial=parameters(0,1,10,100,24),active=parameters(0,1,10,100,0);
        auto rejected=parameters(0,1,10,100,-24);rejected[0]=std::bit_cast<double>(encoding);
        std::printf("{\"bit_invalid_candidate\":%llu,\"threshold_bits\":\"%016llx\",\"rejected_frames\":%u,\"ramping\":%s}\n",bitInvalidCases+1,encoding,rejectedFrames,ramping?"true":"false");
        require(std::bit_cast<uint64_t>(rejected[0])==encoding,"injected invalid threshold bits changed");
        auto node=effects::createCompressor({48000,97,1},initial),witness=effects::createCompressor({48000,97,1},initial);
        std::array<double,frames> source{},out{},referenceOut{};source.fill(.25);
        const double* in[]{source.data()};double* output[]{out.data()};double* witnessOutput[]{referenceOut.data()};
        require(process(*node,{in,output,1,frames},initial)&&process(*witness,{in,witnessOutput,1,frames},initial),"encoded invalid-call initial prelude");
        if(ramping)require(process(*node,{in,output,1,frames},active)&&process(*witness,{in,witnessOutput,1,frames},active),"encoded invalid-call ramp prelude");
        const auto savedSource=source,savedOut=out;
        require(!process(*node,{in,output,1,rejectedFrames},rejected),"positive encoded threshold accepted by process");
        require(std::memcmp(source.data(),savedSource.data(),sizeof(source))==0 && std::memcmp(out.data(),savedOut.data(),sizeof(out))==0,"encoded invalid call changed caller buffers");
        const auto& continuing=ramping?active:initial;
        for(unsigned continuation=0;continuation<2;++continuation) {
            require(process(*node,{in,output,1,frames},continuing)&&process(*witness,{in,witnessOutput,1,frames},continuing),"encoded rejection continuation refused");
            for(unsigned n=0;n<frames;++n)require(bits(out[n],referenceOut[n]),"encoded rejected target changed preserved state");
        }
        ++bitInvalidCases;
    }
}
struct FloatingPointMode {
    unsigned saved=_mm_getcsr();
    FloatingPointMode(){_mm_setcsr((saved|0x8040u)&~0x6000u);}
    ~FloatingPointMode(){_mm_setcsr(saved);}
};
}
int main() {
    std::setvbuf(stdout,nullptr,_IONBF,0); // Preserve completed evidence even on a sanitizer abort.
    FloatingPointMode mode;
    try {
        std::printf("{\"scope\":\"compressor bench: functional reference and memory only; no device or timing\",\"mxcsr\":%u,\"double_digits\":%d,\"long_double_digits\":%d}\n",_mm_getcsr(),std::numeric_limits<double>::digits,std::numeric_limits<long double>::digits);
        require(std::numeric_limits<double>::is_iec559&&std::numeric_limits<double>::digits==53,"binary64 arithmetic required by fixed error protocol");
        stage="bit domain";bitParameterDomain();stage="memory";preparationAndMemory();
        stage="bit target ramps";bitTargetRamps();stage="bit invalid calls";bitInvalidThresholdCalls();
        stage="invalid calls";invalidCallsPreserveState();stage="extremes and late faults";extremeAndLateFaults();
        stage="static law";staticLaw();stage="time laws";timeLaws();stage="linked channels";linkedChannels();stage="ramps and partitions";rampAndPartition();stage="observable state";observableUnityAndPhysicalTargets();
        require(staticCases==972&&timeCases==36&&rampCases==12&&mathCases==146,"planned matrices incomplete");
        require(bitDomainCases==48&&bitRampCases==10&&bitZeroCases==10&&bitInvalidCases==8,"encoded regression matrices incomplete");
        std::printf("{\"status\":\"PASS\",\"checks\":%llu,\"process_calls\":%llu,\"static_cases\":%llu,\"time_cases\":%llu,\"ramp_cases\":%llu,\"math_cases\":%llu,\"bit_domain_cases\":%llu,\"bit_ramp_cases\":%llu,\"bit_zero_cases\":%llu,\"bit_invalid_cases\":%llu,\"maximum_bit_waveform_error\":%.17g,\"maximum_absolute_error\":%.17g,\"maximum_rounding_and_model_allowance\":%.17g,\"maximum_extreme_relative_error\":%.17g,\"concrete_bytes\":%llu}\n",checks,calls,staticCases,timeCases,rampCases,mathCases,bitDomainCases,bitRampCases,bitZeroCases,bitInvalidCases,maximumBitWaveformError,maximumError,maximumAllowedError,maximumExtremeRelativeError,uint64_t(concreteBytes));
        return 0;
    }catch(const std::exception& error){std::fprintf(stderr,"FAIL stage=%s checks=%llu process_calls=%llu static_cases=%llu time_cases=%llu ramp_cases=%llu math_cases=%llu bit_domain_cases=%llu bit_ramp_cases=%llu bit_zero_cases=%llu bit_invalid_cases=%llu reason=%s\n",stage,checks,calls,staticCases,timeCases,rampCases,mathCases,bitDomainCases,bitRampCases,bitZeroCases,bitInvalidCases,error.what());return 1;}
}
