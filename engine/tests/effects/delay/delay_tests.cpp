#include "effects/delay.h"
#include "memory_probe.h"
#include <algorithm>
#include <array>
#include <cmath>
#include <cstdio>
#include <limits>
#include <stdexcept>
#include <vector>

namespace {
uint64_t checks=0;
double impulseError=0,transitionError=0;
void check(bool good,const char* label){++checks;if(!good)throw std::runtime_error(label);}
void near(double actual,double expected,double tolerance,const char* label){
    ++checks;
    if(!std::isfinite(actual)||!std::isfinite(expected)||std::abs(actual-expected)>tolerance){
        std::fprintf(stderr,"actual %.17g expected %.17g tolerance %.17g\n",actual,expected,tolerance);
        throw std::runtime_error(label);
    }
}
using Signal=std::array<std::vector<double>,2>;
Signal signal(size_t n){return {std::vector<double>(n),std::vector<double>(n)};}
namplivi::NodeParameters parameters(double time,double feedback,double mix){
    auto p=namplivi::delayDefaults();p[namplivi::DelayTimeMs]=time;p[namplivi::DelayFeedbackPercent]=feedback;p[namplivi::DelayMixPercent]=mix;return p;
}
struct Event {size_t at;namplivi::NodeParameters values;};
Signal render(namplivi::ProcessingNode& node,const Signal& input,uint32_t channels,namplivi::NodeParameters values,
    const std::vector<Event>& events={},const std::vector<uint32_t>& parts={256},int alias=0,bool zeroGaps=false){
    auto output=signal(input[0].size());size_t at=0,event=0,part=0;
    while(at<input[0].size()){
        while(event<events.size()&&events[event].at==at)values=events[event++].values;
        size_t end=std::min(at+parts[part++%parts.size()],input[0].size());
        if(event<events.size())end=std::min(end,events[event].at);
        const auto count=static_cast<uint32_t>(end-at);check(count>0,"positive render partition");
        std::array<std::array<double,256>,2> local{};
        for(uint32_t c=0;c<channels;++c)std::copy_n(input[c].data()+at,count,local[c].data());
        const double* in[]{local[0].data(),local[1].data()};
        double* out[]{alias==0?output[0].data()+at:local[alias==2?1:0].data(),alias==0?output[1].data()+at:local[alias==2?0:1].data()};
        const size_t allocations=delayprobe::allocations,deallocations=delayprobe::deallocations;
        check(node.process({in,out,channels,count},values),"real delay process succeeds");
        if(zeroGaps){
            auto unused=parameters(values[namplivi::DelayTimeMs]<1000?2000:1,95-values[namplivi::DelayFeedbackPercent],100-values[namplivi::DelayMixPercent]);
            check(node.process({in,out,channels,0},unused),"zero frame call with different targets succeeds");
        }
        check(allocations==delayprobe::allocations&&deallocations==delayprobe::deallocations,"no allocation or destruction in delay process");
        if(alias)for(uint32_t c=0;c<channels;++c)std::copy_n(out[c],count,output[c].data()+at);
        at=end;
    }
    return output;
}
double compare(const Signal& actual,const Signal& expected,uint32_t channels,double tolerance,const char* what){
    double error=0;
    for(uint32_t c=0;c<channels;++c)for(size_t i=0;i<actual[c].size();++i){
        error=std::max(error,std::abs(actual[c][i]-expected[c][i]));
        if(std::abs(actual[c][i]-expected[c][i])>tolerance)std::fprintf(stderr,"channel %u frame %zu\n",c,i);
        near(actual[c][i],expected[c][i],tolerance,what);
    }
    return error;
}

void boundsAndFaults(){
    const auto initial=parameters(1,25,25);
    for(auto spec:{namplivi::PrepareSpec{7999,128,1},namplivi::PrepareSpec{192001,128,1},namplivi::PrepareSpec{48000,31,1},namplivi::PrepareSpec{48000,257,1},namplivi::PrepareSpec{48000,128,0},namplivi::PrepareSpec{48000,128,3},namplivi::PrepareSpec{std::numeric_limits<double>::quiet_NaN(),128,1},namplivi::PrepareSpec{std::numeric_limits<double>::infinity(),128,1}}){
        bool refused=false;try{auto n=namplivi::effects::createDelay(spec,initial);}catch(const std::invalid_argument&){refused=true;}
        check(refused,"invalid preparation rejected by real factory");
    }
    for(uint32_t slot=0;slot<3;++slot)for(double value:{-1.,2001.,std::numeric_limits<double>::quiet_NaN(),std::numeric_limits<double>::infinity()}){
        auto p=initial;p[slot]=value;bool refused=false;
        try{auto n=namplivi::effects::createDelay({48000,256,2},p);}catch(const std::invalid_argument&){refused=true;}
        check(refused,"invalid physical parameter rejected by real factory");
    }
    for(auto p:{parameters(0,25,25),parameters(1,95.0001,25),parameters(1,25,100.0001)}){
        bool refused=false;try{auto n=namplivi::effects::createDelay({48000,256,2},p);}catch(const std::invalid_argument&){refused=true;}
        check(refused,"exact inclusive parameter limits enforced");
    }
    auto node=namplivi::effects::createDelay({8000,32,2},initial);
    check(node->latencyFrames()==0,"creative echo is zero algorithmic latency");
    std::array<double,64> l{},r{},ol{},orr{};ol.fill(123);orr.fill(456);
    const double* in[]{l.data(),r.data()};double* out[]{ol.data(),orr.data()};
    check(!node->process({nullptr,out,2,1},initial),"null input rejected");
    check(!node->process({in,nullptr,2,1},initial),"null output rejected");
    // One channel into two lines widens: three is a count no delay takes.
    const double* in3[]{l.data(),r.data(),l.data()};double* out3[]{ol.data(),orr.data(),ol.data()};
    check(!node->process({in3,out3,3,1},initial),"wrong channels rejected");
    check(!node->process({in,out,2,33},initial),"prepared block maximum enforced");
    const double* badInput[]{l.data(),nullptr};double* badOutput[]{ol.data(),nullptr};
    check(!node->process({badInput,out,2,1},initial),"null input channel rejected");
    check(!node->process({in,badOutput,2,1},initial),"null output channel rejected");
    l[17]=std::numeric_limits<double>::quiet_NaN();check(!node->process({in,out,2,32},initial),"late nonfinite input rejected before any state advance");l[17]=0;
    auto invalid=initial;invalid[1]=96;check(!node->process({in,out,2,32},invalid),"invalid live parameters refused");
    check(node->process({in,out,2,0},parameters(2000,95,100)),"zero frames accepts valid new targets without state changes");
    for(auto v:ol)near(v,123,0,"failed or zero block preserves left caller output");
    for(auto v:orr)near(v,456,0,"failed or zero block preserves right caller output");
    auto ignored=initial;for(size_t i=namplivi::DelayModelOutputDb+1;i<ignored.size();++i)ignored[i]=std::numeric_limits<double>::quiet_NaN();
    const double* side[]{nullptr,nullptr};l[0]=.3;r[0]=-.2;
    check(node->process({in,out,2,32,side},ignored),"sidechain and unrelated slots ignored");
    auto clean=namplivi::effects::createDelay({8000,32,2},initial);double* cleanOut[]{l.data(),r.data()};
    check(clean->process({in,cleanOut,2,32},initial),"clean initial comparison");
    for(uint32_t i=0;i<32;++i){near(ol[i],l[i],0,"invalid/zero calls did not change left state");near(orr[i],r[i],0,"invalid/zero calls did not change right state");}
    auto overflow=namplivi::effects::createDelay({8000,32,2},parameters(1,95,0));l.fill(0);r.fill(0);ol.fill(123);orr.fill(456);
    l[0]=l[8]=std::numeric_limits<double>::max();
    check(!overflow->process({in,out,2,32},parameters(1,95,0)),"feedback overflow faults instead of clipping or poisoning caller output");
    for(auto v:ol)near(v,123,0,"numeric fault preserves whole left output");
    for(auto v:orr)near(v,456,0,"numeric fault preserves whole right output");
    std::puts("PASS real factory/process bounds, zero state advance, ignored sidechain, faults and whole caller output preservation");
}

void analyticalImpulses(){
    uint32_t cases=0;
    // An interpolated delay has H(z)=(1-a)z^-k+a*z^-(k+1).
    // Echo q is m*f^(q-1)*H(z)^q: binomial positions/amplitudes, no ring oracle.
    for(double rate:{8000.,44100.,48000.,96000.,192000.})for(double ms:{1.,17.25,2000.})
    for(double feedback:{0.,25.,95.})for(double mix:{0.,25.,100.}){
        const uint32_t channels=1+(cases++%2);const auto p=parameters(ms,feedback,mix);
        const double d=rate*ms/1000.,fraction=d-std::floor(d),f=feedback/100.,m=mix/100.;
        const auto whole=static_cast<uint32_t>(std::floor(d));const size_t size=4*whole+64;
        auto input=signal(size),expected=signal(size);
        for(uint32_t c=0;c<channels;++c){
            const size_t prefix=11*c;const double amplitude=c?-.4:.3;input[c][prefix]=amplitude;expected[c][prefix]=std::min(1.,2-2*m)*amplitude;
            for(size_t q=1;prefix+q*whole<size;++q){
                double binomial=1;
                for(size_t j=0;j<=q;++j){
                    const size_t at=prefix+q*whole+j;
                    if(at<size)expected[c][at]+=amplitude*std::min(1.,2*m)*std::pow(f,double(q-1))*binomial*std::pow(1-fraction,double(q-j))*std::pow(fraction,double(j));
                    binomial*=double(q-j)/double(j+1);
                }
            }
        }
        auto node=namplivi::effects::createDelay({rate,256,channels},p);
        auto actual=render(*node,input,channels,p,{}, {32,64,97,128,160,256},cases%2?1:0,true);
        impulseError=std::max(impulseError,compare(actual,expected,channels,4e-12,"analytical fractional echo positions and amplitudes"));
    }
    std::printf("PASS analytical integer/fractional echo oracle, %u cases at five rates, 1/17.25/2000ms, feedback0/25/95 and mix0/25/100, ring wrap and mono/stereo; max_error %.17g\n",cases,impulseError);
}

struct ReferenceRamp {
    double start,target;uint32_t elapsed=0,duration=0;
    explicit ReferenceRamp(double value):start(value),target(value) {}
    double value()const{return duration==0||elapsed>=duration?target:start+(target-start)*double(elapsed)/duration;}
    void set(double next,uint32_t frames){if(next==target)return;start=value();target=next;elapsed=0;duration=frames;}
    void advance(){if(elapsed<duration)++elapsed;}
};
Signal reference(const Signal& input,double rate,uint32_t channels,namplivi::NodeParameters values,const std::vector<Event>& events){
    auto output=signal(input[0].size()),history=signal(input[0].size());size_t event=0;
    ReferenceRamp time(rate*values[0]/1000.),feedback(values[1]/100.),mix(values[2]/100.);
    const auto duration=static_cast<uint32_t>(std::ceil(.005*rate));
    for(size_t n=0;n<input[0].size();++n){
        while(event<events.size()&&events[event].at==n)values=events[event++].values;
        time.set(rate*values[0]/1000.,duration);feedback.set(values[1]/100.,duration);mix.set(values[2]/100.,duration);
        time.advance();feedback.advance();mix.advance();
        const double read=double(n)-time.value();const auto lower=static_cast<int64_t>(std::floor(read));const double fraction=read-lower;
        for(uint32_t c=0;c<channels;++c){
            auto past=[&](int64_t index){return index<0?0.:history[c][size_t(index)];};
            check(lower+1<static_cast<int64_t>(n),"reference never reads current/future input");
            const double delayed=(1-fraction)*past(lower)+fraction*past(lower+1);
            history[c][n]=input[c][n]+feedback.value()*delayed;
            output[c][n]=std::min(1.,2-2*mix.value())*input[c][n]+std::min(1.,2*mix.value())*delayed;
        }
    }
    return output;
}
void transitionsAndPartitions(){
    for(double rate:{8000.,44100.,48000.,96000.,192000.,8000.5,48000.25,191999.75}){
        const auto initial=parameters(3.75,75,50);const size_t ramp=static_cast<size_t>(std::ceil(.005*rate)),size=std::max<size_t>(10000,15*ramp);
        const std::vector<Event> events{{17,parameters(7.25,95,100)},{19,parameters(1,10,75)},
            {31,parameters(2.125,25,0)},{47,parameters(4.75,0,100)},
            {2*ramp+51,parameters(2000,95,0)},{2*ramp+53,parameters(1,95,100)},
            {4*ramp+71,parameters(17.25,25,25)},{7*ramp+91,initial}};
        auto input=signal(size);
        for(size_t n=0;n<size;++n){input[0][n]=n<5*ramp?.15*std::sin(n*.023):0;input[1][n]=n<3*ramp?-.11*std::cos(n*.039):0;}
        const auto expected=reference(input,rate,2,initial,events);
        auto a=namplivi::effects::createDelay({rate,256,2},initial),b=namplivi::effects::createDelay({rate,256,2},initial),c=namplivi::effects::createDelay({rate,256,2},initial);
        const auto blocks=render(*a,input,2,initial,events),ones=render(*b,input,2,initial,events,{1},1,true),cross=render(*c,input,2,initial,events,{3,31,7,97,128,160,256},2,true);
        transitionError=std::max(transitionError,compare(blocks,expected,2,5e-9,"closed-form ramps and linear-history independent oracle"));
        compare(blocks,ones,2,0,"one-frame/in-place/zero targets equal 256-frame stream");
        compare(blocks,cross,2,0,"irregular blocks and cross-channel aliases preserve exact stream");
        input[1].assign(size,0);auto separate=namplivi::effects::createDelay({rate,256,2},initial);const auto isolated=render(*separate,input,2,initial,events);
        for(double value:isolated[1])near(value,0,0,"left never leaks into silent right");
    }
    // A silent delayed path makes each mix-ramp sample analytically visible.
    for(double rate:{8000.,44100.,48000.,192000.}){
        const size_t ramp=static_cast<size_t>(std::ceil(.005*rate));auto input=signal(3*ramp+17);input[0].assign(input[0].size(),.5);
        const auto initial=parameters(2000,0,0);const std::vector<Event> events{{0,parameters(2000,0,100)},{ramp/2,initial}};
        auto node=namplivi::effects::createDelay({rate,256,1},initial);auto actual=render(*node,input,1,initial,events,{1},1,true);
        const auto expected=reference(input,rate,1,initial,events);compare(actual,expected,1,2e-14,"5ms first step, reached-value retarget and exact endpoint");
        near(actual[0][ramp/2+ramp-1],.5,0,"retarget reaches exact dry value on ceil(5ms Fs)th sample");
    }
    std::printf("PASS eight-rate closed-form parameter retarget oracle, preserved tails, independent channels, zero-frame pauses and partitions; max_error %.17g\n",transitionError);
}

void silenceAndExtremes(){
    double maximum=0;
    for(double rate:{8000.,44100.,48000.,96000.,192000.}){
        const size_t size=static_cast<size_t>(3*rate);auto input=signal(size);std::fill_n(input[0].begin(),static_cast<size_t>(rate/4),.1);
        auto p=parameters(1,95,100);auto n=namplivi::effects::createDelay({rate,256,2},p);auto out=render(*n,input,2,p,{}, {32,97,128,160,256},1,true);
        double peak=0;
        for(size_t i=0;i<size;++i){check(std::isfinite(out[0][i])&&out[0][i]>=0&&out[0][i]<=2.0000000001,"maximum-feedback sustained input remains bounded");peak=std::max(peak,out[0][i]);near(out[1][i],0,0,"prolonged right silence remains exactly silent");}
        check(peak>1,"delay does not silently clip or normalize a sustained input");near(out[0].back(),0,1e-12,"tail decays after prolonged silence");maximum=std::max(maximum,peak);
    }
    // Mix=0 must still fill the line; feedback=0 must not erase past input.
    const auto dry=parameters(10,0,0);auto input=signal(512);input[0][0]=.3;
    const std::vector<Event> events{{1,parameters(10,0,100)}};auto n=namplivi::effects::createDelay({8000,256,1},dry);auto out=render(*n,input,1,dry,events);
    near(out[0][0],.3,0,"initial dry is immediate and exact");near(out[0][80],.3,0,"dry-period history appears after mix ramp without clearing at zero feedback");
    std::printf("PASS prolonged silence and maximum-feedback bound at five rates, no hidden level reduction, mix0/feedback0 history; peak %.17g\n",maximum);
}

void memoryAndAdmission(){
    auto values=parameters(1,95,100);const namplivi::PrepareSpec spec{192000,256,2};
    const size_t baseline=delayprobe::live;delayprobe::peak=baseline;const size_t before=delayprobe::allocations;
    auto n=namplivi::effects::createDelay(spec,values);const size_t allocations=delayprobe::allocations-before,retained=delayprobe::live-baseline,peak=delayprobe::peak-baseline;
    check(retained>=namplivi::delayLineBytes(spec),"actual ring payload covers maximum duration even for initial 1ms");
    check(peak<=namplivi::DelayInstanceMemoryBytes,"actual complete factory payload fits the instance budget");
    n.reset();check(delayprobe::live==baseline,"factory resources released on control");
    for(size_t failure=0;failure<allocations;++failure){
        delayprobe::failAfter=failure;bool failed=false;try{auto x=namplivi::effects::createDelay(spec,values);}catch(const std::bad_alloc&){failed=true;}
        delayprobe::failAfter=std::numeric_limits<size_t>::max();check(failed,"each real factory allocation failure propagated");check(delayprobe::live==baseline,"partial factory allocation cleaned up");
    }
    auto budget=std::make_shared<namplivi::DelayMemoryBudget>();
    {auto prepared=namplivi::prepareDelay(spec,values,budget,[](const auto& s,const auto& v){return namplivi::effects::createDelay(s,v);});check(budget->used==namplivi::DelayInstanceMemoryBytes,"real factory through budget admission has one reservation");check(prepared.processor->latencyFrames()==0,"real admitted delay has zero algorithmic latency");}
    check(budget->used==0,"budget admission releases reservation after real processor destruction");
    for(double rate:{8000.5,44100.25,191999.75}){
        auto changed=spec;changed.sampleRate=rate;auto prepared=namplivi::effects::createDelay(changed,values);check(prepared->latencyFrames()==0,"fractional sample rate preparation accepted");
    }
    std::printf("MEMORY source192000 channels2 initial1ms maximum2000ms peak_requested_bytes %zu retained_requested_bytes %zu ring_bytes %llu limit %llu factory_allocations %zu\n",peak,retained,static_cast<unsigned long long>(namplivi::delayLineBytes(spec)),static_cast<unsigned long long>(namplivi::DelayInstanceMemoryBytes),allocations);
    std::puts("PASS real memory payload, all allocation failures and real factory through budget admission");
}

// The first sample at which the right side's output moves: an echo's arrival.
size_t arrival(const Signal& out,size_t from=1){
    for(size_t i=from;i<out[0].size();++i)if(std::abs(out[0][i])>1e-9)return i;
    return out[0].size();
}
Signal impulse(size_t n){auto s=signal(n);s[0][0]=s[1][0]=1;return s;}
// A sine's level in `out` over [from, from+length), against its own amplitude 1.
double level(const Signal& out,size_t from,size_t length){
    double sum=0;for(size_t i=from;i<from+length;++i)sum+=out[0][i]*out[0][i];
    return std::sqrt(2*sum/length);
}
Signal sine(size_t n,double hz,double rate,size_t length){
    auto s=signal(n);for(size_t i=0;i<length;++i)s[0][i]=s[1][i]=std::sin(2*3.14159265358979323846*hz*i/rate);
    return s;
}
// The level of a sine's first repeat (time 500 ms, feedback 0), with `eq` applied.
double repeatGain(double hz,const std::vector<std::pair<uint32_t,double>>& eq){
    const double rate=48000;auto p=parameters(500,0,100);for(auto [slot,value]:eq)p[slot]=value;
    auto node=namplivi::effects::createDelay({rate,256,2},p);
    // At -20 dBFS, so that no boost reaches the line's saturation.
    auto in=sine(48000,hz,rate,24000);for(auto& side:in)for(auto& v:side)v*=.1;
    auto out=render(*node,in,2,p);
    return level(out,24000+4800,14400)/.1;
}
void tempoSync(){
    const double rate=48000;
    auto p=parameters(400,0,100);p[namplivi::DelaySync]=1;
    auto at=[&](double division,double tempo,double host){
        auto q=p;q[namplivi::DelayDivision]=division;q[namplivi::DelayTempoBpm]=tempo;
        auto node=namplivi::effects::createDelay({rate,256,2},q);
        // The host's tempo arrives with each block.
        auto input=impulse(120000);auto out=signal(input[0].size());
        for(size_t at=0;at<input[0].size();at+=256){
            const double* in[]{input[0].data()+at,input[1].data()+at};double* o[]{out[0].data()+at,out[1].data()+at};
            namplivi::ProcessBlock block{in,o,2,256};block.tempoBpm=host;
            check(node->process(block,q),"synced delay processes");
        }
        return arrival(out);
    };
    check(at(8,120,0)==12000,"an eighth at 120 BPM: 250 ms");
    check(at(7,120,0)==18000,"a dotted eighth at 120 BPM: 375 ms");
    check(at(9,120,0)==8000,"an eighth triplet at 120 BPM: 166.7 ms");
    check(at(5,100,0)==28800,"a quarter at the block's own 100 BPM: 600 ms");
    check(at(5,120,90)==32000,"the host's 90 BPM wins over the block's own: 666.7 ms");
    check(at(0,20,0)==96000,"a whole note at 20 BPM is held to 2000 ms");
    auto unsynced=p;unsynced[namplivi::DelaySync]=0;
    auto node=namplivi::effects::createDelay({rate,256,2},unsynced);
    check(arrival(render(*node,impulse(48000),2,unsynced))==19200,"unsynced, the time is the delay's own");
    auto bad=p;bad[namplivi::DelayDivision]=14;check(!namplivi::validDelayParameters(bad),"an unknown note value is refused");
    bad=p;bad[namplivi::DelayTempoBpm]=301;check(!namplivi::validDelayParameters(bad),"a tempo over 300 BPM is refused");
}
void repeatsEq(){
    using namespace namplivi;
    near(repeatGain(1000,{}),1,.01,"flat, a repeat is the note");
    check(repeatGain(6000,{{DelayHighCutHz,1500}})<.12,"high cut at 1.5 kHz: 6 kHz down over 18 dB");
    near(repeatGain(150,{{DelayHighCutHz,1500}}),1,.02,"high cut at 1.5 kHz: 150 Hz kept");
    check(repeatGain(60,{{DelayLowCutHz,400}})<.04,"low cut at 400 Hz: 60 Hz down over 28 dB");
    near(repeatGain(3000,{{DelayLowCutHz,400}}),1,.02,"low cut at 400 Hz: 3 kHz kept");
    near(20*std::log10(repeatGain(1000,{{DelayMidHz,1000},{DelayMidDb,9},{DelayMidQ,1}})),9,.3,"mid +9 dB at 1 kHz");
    near(20*std::log10(repeatGain(40,{{DelayLowShelfHz,200},{DelayLowShelfDb,-6}})),-6,.4,"low shelf -6 dB under its frequency");
    near(20*std::log10(repeatGain(15000,{{DelayHighShelfHz,3000},{DelayHighShelfDb,6}})),6,.4,"high shelf +6 dB over its frequency");
    // Each repeat passes the EQ again: the second is cut twice.
    const double rate=48000;auto p=parameters(250,100*0.9,100);p[DelayHighCutHz]=2000;
    auto node=effects::createDelay({rate,256,2},p);
    auto out=render(*node,sine(48000,5000,rate,4800),2,p);
    const double first=level(out,12000+1200,2400),second=level(out,24000+1200,2400);
    check(second<first*.25,"the second repeat is darker than the first");
    // A boost with a lot of feedback saturates instead of running away.
    auto hot=parameters(100,95,100);hot[DelayMidDb]=12;hot[DelayMidHz]=1000;hot[DelayMidQ]=.5;
    auto loud=effects::createDelay({rate,256,2},hot);
    auto held=render(*loud,sine(480000,1000,rate,4800),2,hot);
    double peak=0;for(double v:held[0])peak=std::max(peak,std::abs(v));
    check(peak<=2.0001 && peak>1,"boosted feedback saturates under twice full scale");
}
// A loop model double: a gain, or a soft clip, which counts the frames it is given.
struct LoopDouble final : namplivi::ProcessingNode {
    double gain;bool clip;uint32_t* frames;bool fail=false;
    LoopDouble(double g,bool c,uint32_t* seen):gain(g),clip(c),frames(seen) {}
    bool process(const namplivi::ProcessBlock& block,const namplivi::NodeParameters&) noexcept override {
        if(fail)return false;
        *frames=block.frames;
        for(uint32_t c=0;c<block.channels;++c)for(uint32_t i=0;i<block.frames;++i){
            const double x=block.input[c][i]*gain;block.output[c][i]=clip?std::tanh(x):x;
        }
        return true;
    }
};
void loopModel(){
    using namespace namplivi;
    const double rate=48000;uint32_t seen=0;
    // First repeat: once through the model; second: twice, with the feedback between.
    auto p=parameters(250,50,100);
    auto node=effects::createDelay({rate,256,2},p,std::make_unique<LoopDouble>(.5,false,&seen));
    auto out=render(*node,impulse(48000),2,p);
    near(out[0][12000],.5,1e-12,"the first repeat passes the model once");
    near(out[0][24000],.5*.5*.5,1e-12,"the second passes it again, after the feedback");
    // 48000 frames in blocks of 256 end on one of 128: the model was given it whole.
    check(seen==128,"the model plays the caller's whole blocks");
    // Its drive and level: +6 dB in, -6 dB out, on a model of unity gain, leave the repeat as is.
    auto trims=p;trims[DelayModelInputDb]=6;trims[DelayModelOutputDb]=-6;
    auto unity=effects::createDelay({rate,256,2},trims,std::make_unique<LoopDouble>(1,false,&seen));
    out=render(*unity,impulse(48000),2,trims);
    near(out[0][12000],1,1e-9,"drive and level cancel on a linear model");
    // Driven into a saturating model, a loud note comes back bent.
    auto driven=parameters(250,0,100);driven[DelayModelInputDb]=12;
    auto clipping=effects::createDelay({rate,256,2},driven,std::make_unique<LoopDouble>(1,true,&seen));
    auto loud=signal(48000);for(size_t i=0;i<4800;++i)loud[0][i]=loud[1][i]=.8;
    out=render(*clipping,loud,2,driven);
    near(out[0][12000+100],std::tanh(.8*std::pow(10,.6)),1e-9,"the model's saturation is in the repeat");
    // With a model, the time is at least the prepared block.
    auto shortest=parameters(1,0,100);
    auto quick=effects::createDelay({rate,256,2},shortest,std::make_unique<LoopDouble>(1,false,&seen));
    check(arrival(render(*quick,impulse(4800),2,shortest))==256,"with a model, 1 ms plays as one block");
    // Mono preparation: one side, one model.
    auto mono=effects::createDelay({rate,256,1},p,std::make_unique<LoopDouble>(.5,false,&seen));
    auto monoIn=impulse(48000);monoIn[1].assign(48000,0);
    out=render(*mono,monoIn,1,p);near(out[0][12000],.5,1e-12,"a mono delay's model");
    // A model that fails fails the block.
    auto failing=std::make_unique<LoopDouble>(1,false,&seen);auto* handle=failing.get();
    auto faulty=effects::createDelay({rate,256,2},p,std::move(failing));handle->fail=true;
    std::array<double,256> l{},r{};const double* in[]{l.data(),r.data()};double* o[]{l.data(),r.data()};
    check(!faulty->process({in,o,2,256},p),"a failing model fails the block");
}
}
int main(){
    try{boundsAndFaults();analyticalImpulses();transitionsAndPartitions();silenceAndExtremes();memoryAndAdmission();tempoSync();repeatsEq();loopModel();std::printf("PASS delay %llu elementary checks; no performance timing, UI or devices\n",static_cast<unsigned long long>(checks));return 0;}
    catch(const std::exception& error){std::fprintf(stderr,"FAIL after %llu checks: %s\n",static_cast<unsigned long long>(checks),error.what());return 1;}
}
