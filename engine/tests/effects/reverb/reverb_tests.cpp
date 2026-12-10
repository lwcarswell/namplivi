#include "effects/reverb.h"
#include "reference.h"
#include "memory_probe.h"
#include <algorithm>
#include <bit>
#include <cfenv>
#include <cmath>
#include <complex>
#include <cstdio>
#include <limits>
#include <numbers>
#include <stdexcept>
#include "tests/float_csr.h"

reference::Signal juceReference(const reference::Signal&,double,unsigned,const namplivi::NodeParameters&);
namespace {
using namespace namplivi;
using reference::Signal;
using reference::Event;
uint64_t checks=0,calls=0;
double maximumReferenceError=0;
void require(bool value,const char* message) {++checks;if(!value)throw std::runtime_error(message);}
NodeParameters parameters(double decay=50,double damping=50,double mix=100) {
    // The digital type at full width: each side keeps its own tail, as the references do.
    NodeParameters p{};p[ReverbDecayPercent]=decay;p[ReverbDampingPercent]=damping;p[ReverbMixPercent]=mix;
    p[ReverbTypeIndex]=ReverbDigital;p[ReverbWidthPercent]=100;return p;
}
Signal empty(size_t count,unsigned channels) {
    Signal s;for(unsigned c=0;c<channels;++c)s[c].resize(count);return s;
}
Signal fixture(size_t count,unsigned channels) {
    auto s=empty(count,channels);
    for(unsigned c=0;c<channels;++c)for(size_t n=0;n<count;++n)
        s[c][n]=.003*std::sin(.027*double(n)+.7*c)+.002*std::cos(.103*double(n)+c)+((n%317)==0?.001:0);
    return s;
}
bool process(ProcessingNode& node,const ProcessBlock& block,const NodeParameters& p) {
    const auto alloc=reverbprobe::allocations,free=reverbprobe::deallocations;
    const bool ok=node.process(block,p);++calls;
    require(alloc==reverbprobe::allocations && free==reverbprobe::deallocations,"process allocated or freed memory");
    return ok;
}
// Alias modes: separate, same channels, exchanged channels, exchanged + unequal overlaps.
Signal render(const Signal& in,const PrepareSpec& spec,const NodeParameters& initial,
              const std::vector<Event>& events={},const std::vector<unsigned>& partition={256},unsigned alias=0,bool zero=false) {
    auto node=effects::createReverb(spec,initial);require(node && node->latencyFrames()==0,"factory/latency");
    const size_t total=in[0].size();auto result=empty(total,spec.channels);auto p=initial;
    std::array<std::array<double,MaxBlockFrames+32>,2> source{},destination{};
    size_t offset=0,event=0,part=0;
    while(offset<total) {
        while(event<events.size() && events[event].frame==offset)p=events[event++].values;
        unsigned frames=unsigned(std::min<size_t>({partition[part++%partition.size()],spec.maxBlockFrames,total-offset}));
        if(event<events.size())frames=unsigned(std::min<size_t>(frames,events[event].frame-offset));
        require(frames>0,"bad partition/event order");
        const double* input[2]{};double* output[2]{};
        for(unsigned c=0;c<spec.channels;++c) {
            std::copy_n(in[c].data()+offset,frames,source[c].data()+8);input[c]=source[c].data()+8;
            const unsigned other=spec.channels==2?1-c:c;
            output[c]=alias==0?destination[c].data()+8:(alias==1?source[c].data()+8:
                      (alias==2?source[other].data()+8:source[other].data()+(c?7:9)));
        }
        // A reverb always gives two sides; on a mono input its left side is the one the references render.
        if(spec.channels==1)output[1]=destination[1].data()+8;
        if(zero) {
            auto ignored=parameters(91,7,3);
            require(process(*node,{nullptr,nullptr,spec.channels,0},ignored),"empty block");
        }
        require(process(*node,{input,output,spec.channels,frames},p),"render rejected valid block");
        for(unsigned c=0;c<spec.channels;++c)std::copy_n(output[c],frames,result[c].data()+offset);
        offset+=frames;
    }
    return result;
}
double compare(const Signal& actual,const Signal& expected,unsigned channels,double tolerance,bool bitwise=false) {
    double error=0;
    for(unsigned c=0;c<channels;++c) {
        require(actual[c].size()==expected[c].size(),"comparison dimensions");
        for(size_t n=0;n<actual[c].size();++n) {
            require(std::isfinite(actual[c][n]) && std::isfinite(expected[c][n]),"nonfinite comparison");
            const double difference=std::abs(actual[c][n]-expected[c][n]);require(std::isfinite(difference),"comparison difference finite");
            error=std::max(error,difference);
            require(bitwise?std::bit_cast<uint64_t>(actual[c][n])==std::bit_cast<uint64_t>(expected[c][n]):
                    std::abs(actual[c][n]-expected[c][n])<=tolerance,"waveform mismatch");
        }
    }
    return error;
}
constexpr double rates[]{8000,44100,48000,192000,48000.25};
void transientTests() {
    for(double fs:rates)for(unsigned channels:{1u,2u}) {
        const size_t ramp=size_t(std::ceil(.01*fs)),warm=size_t(std::ceil(.2*fs));
        auto in=fixture(warm+4*ramp+1000,channels);const auto initial=parameters(25,70,13);
        std::vector<Event> events{{warm,parameters(100,0,100)},{warm+ramp/3,parameters(0,100,0)},
            {warm+ramp/2,parameters(0,100,0)},{warm+2*ramp/3,parameters(70,100,0)},
            {warm+2*ramp,parameters(80,20,73)}};
        const auto oracle=reference::recurrence(in,fs,channels,initial,events);
        const auto canonical=render(in,{fs,256,channels},initial,events);
        maximumReferenceError=std::max(maximumReferenceError,compare(canonical,oracle,channels,2e-10));
        for(unsigned prepared:{32u,64u,97u,128u,160u,256u}) {
            auto partitioned=render(in,{fs,prepared,channels},initial,events,{1,97,160,32,256},0,true);
            compare(partitioned,canonical,channels,0,true);
        }
        for(unsigned alias:{1u,2u,3u})compare(render(in,{fs,256,channels},initial,events,{1,97,160},alias,true),canonical,channels,0,true);
    }
    // Independent infinite-series coefficients, truncated by support only.
    for(double fs:rates)for(unsigned channel:{0u,1u})for(double a:{0.0,100.0}) {
        size_t frames=5*reference::lengths(fs,channel)[7]+31;
        auto in=empty(frames,2);in[0][0]=.001;
        auto p=parameters(50,a);auto actual=render(in,{fs,256,2},p);
        auto recur=reference::recurrence(in,fs,2,p,{});
        auto series=reference::impulse(frames,fs,channel,50,a);
        for(size_t n=0;n<frames;++n) {
            const double expected=.001*series[n];
            const double err=std::abs(actual[channel][n]-expected);
            require(std::isfinite(expected) && std::isfinite(recur[channel][n]) && std::isfinite(actual[channel][n]) && std::isfinite(err),"impulse oracle finite");
            maximumReferenceError=std::max(maximumReferenceError,err);
            require(err<=2e-10 && std::abs(recur[channel][n]-expected)<=2e-10,"impulse series oracle");
        }
        const auto first=reference::lengths(fs,channel)[0];
        const double onset=3*(.015*.001);
#ifdef _WIN32
        for(size_t n=0;n<first;++n)require(actual[channel][n]==0,"premature wet onset");
#else
        // Silent before the first comb, but for the other side's onset leaking through mid and side
        // at full width: macOS's libm rounds cos(pi/4) and sin(pi/4) one ulp apart, so they do not
        // cancel. The leak is at most that gap times the onset.
        const double quarter=std::numbers::pi/4;
        const double leak=std::abs(std::cos(quarter)-std::sin(quarter))*onset;
        for(size_t n=0;n<first;++n)require(std::abs(actual[channel][n])<=leak,"premature wet onset");
#endif
        // The width, even full, passes the tail through mid and side, whose rounding moves it by one ulp.
        require(std::abs(actual[channel][first]-onset)<=std::nextafter(onset,1.)-onset,"first comb onset after four diffusion inversions");
    }
    std::printf("transients max_reference_error=%.17g\n",maximumReferenceError);
}
void phaseAndLevelTests() {
    const size_t count=24000;auto mono=fixture(count,1);auto stereo=empty(count,2);
    stereo[0]=mono[0];auto p=parameters();
    auto left=render(stereo,{48000,256,2},p);
    std::swap(stereo[0],stereo[1]);auto right=render(stereo,{48000,256,2},p);compare(left,right,2,0,true);
    bool different=false;for(size_t n=0;n<count;++n)different|=left[0][n]!=left[1][n];require(different,"stereo tuning difference absent");
    stereo[0]=stereo[1]=mono[0];auto coherent=render(stereo,{48000,256,2},p);auto one=render(mono,{48000,256,1},p);
    for(size_t n=0;n<count;++n)require(coherent[0][n]==2*one[0][n],"coherent stereo excitation must double mono");
    for(size_t n=0;n<count;++n)stereo[1][n]=-stereo[0][n];
    auto opposed=render(stereo,{48000,256,2},p);
    for(const auto& c:opposed)for(double v:c)require(v==0,"opposed stereo from empty state");
    auto queueInput=fixture(count,2),silence=queueInput;const size_t cut=8000;
    for(size_t n=cut;n<count;++n) {queueInput[1][n]=-queueInput[0][n];silence[0][n]=silence[1][n]=0;}
    auto tail=render(queueInput,{48000,256,2},p),tailWitness=render(silence,{48000,256,2},p);compare(tail,tailWitness,2,0,true);
    require(std::any_of(tail[0].begin()+cut,tail[0].end(),[](double v){return v!=0;}),"opposed input erased existing tail");
    // Dry endpoints: signed zero, huge but bounded finite values, and tiny normal doubles.
    auto dry=empty(count,2);
    const double values[]{-0.0,0.0,-.5,.5,1e-200,-1e-200,std::numeric_limits<double>::max()/4096,-std::numeric_limits<double>::max()/4096};
    for(unsigned c=0;c<2;++c)for(size_t n=0;n<count;++n)dry[c][n]=values[(n+c)%8];
    compare(render(dry,{48000,256,2},parameters(100,100,0),{},{1,97,160},3),dry,2,0,true);
    // Muting only wet mix must preserve exactly the same internal network history.
    auto signal=fixture(count,2);const size_t change=10000,ramp=480;
    auto hidden=render(signal,{48000,256,2},parameters(50,50,0),{{change,p}});
    auto audible=render(signal,{48000,256,2},p);
    for(unsigned c=0;c<2;++c)for(size_t n=change+ramp;n<count;++n)require(hidden[c][n]==audible[c][n],"mix-zero lost network state");
    auto impulse=empty(count,2);impulse[0][0]=.001;impulse[1][0]=-.0003;
    const auto regularTail=render(impulse,{48000,256,2},p);
    auto small=impulse;for(auto& c:small)for(auto& v:c)v*=1e-120;
    auto verySmall=render(small,{48000,256,2},p);double norm=0,error=0;
    for(unsigned c=0;c<2;++c)for(size_t n=0;n<count;++n) {
        const double normalized=verySmall[c][n]/1e-120,err=std::abs(normalized-regularTail[c][n]);
        require(std::isfinite(normalized) && std::isfinite(regularTail[c][n]) && std::isfinite(err),"tiny oracle finite");
        norm=std::max(norm,std::abs(regularTail[c][n]));error=std::max(error,err);
    }
    require(norm>0 && error/norm<=1e-12,"tiny-signal homogeneity/hidden denormal suppression");
    require(std::any_of(verySmall[0].begin()+10000,verySmall[0].end(),[](double x){return x!=0;}),"tiny tail incorrectly zero");
    std::printf("phase/levels tiny_relative_error=%.17g\n",error/norm);
}
void invalidAndMemoryTests() {
    const PrepareSpec spec{192000,256,2};auto p=parameters();
    const auto baseline=reverbprobe::live,allocated=reverbprobe::allocations,freed=reverbprobe::deallocations;
    reverbprobe::peak=baseline;
    auto node=effects::createReverb(spec,p);
    const auto retained=reverbprobe::live-baseline,peak=reverbprobe::peak-baseline;
    require(reverbprobe::allocations-allocated==2 && reverbprobe::deallocations==freed,"factory must have two allocations");
    require(retained==peak && retained+ReverbPreparationReserveBytes<=ReverbInstanceMemoryBytes,"actual factory memory budget");
    require(reverbDigitalBytes(spec)==886320,"maximum digital line byte count");
    node.reset();require(reverbprobe::live==baseline,"factory cleanup");
    for(size_t fail:{0u,1u}) {
        bool caught=false;reverbprobe::failAfter=fail;
        try {auto failed=effects::createReverb(spec,p);}
        catch(const std::bad_alloc&) {caught=true;}
        reverbprobe::failAfter=std::numeric_limits<size_t>::max();
        require(caught && reverbprobe::live==baseline,"injected factory failure leaked");
    }
    auto budget=std::make_shared<ReverbMemoryBudget>();
    {auto owned=prepareReverb(spec,p,budget,effects::createReverb);require(budget->used==ReverbInstanceMemoryBytes && owned.processor,"real factory admission");}
    require(budget->used==0,"real factory lease release");
    for(size_t fail:{0u,1u,2u}) {
        const auto before=reverbprobe::live;bool caught=false;reverbprobe::failAfter=fail;
        try {auto failed=prepareReverb(spec,p,budget,effects::createReverb);}
        catch(const std::bad_alloc&) {caught=true;}
        reverbprobe::failAfter=std::numeric_limits<size_t>::max();
        require(caught && budget->used==0 && reverbprobe::live==before,"real admission failure cleanup");
    }
    for(const auto bad:std::vector<PrepareSpec>{{7999,32,1},{192001,32,1},{NAN,32,1},{INFINITY,32,1},{48000,31,1},{48000,257,1},{48000,32,0},{48000,32,3}}) {
        bool caught=false;try {auto invalid=effects::createReverb(bad,p);}catch(const std::invalid_argument&) {caught=true;}
        require(caught,"invalid spec accepted");
    }
    for(unsigned slot=0;slot<3;++slot)for(double value:{-1.0,101.0,double(NAN),double(INFINITY)}) {
        auto bad=p;bad[slot]=value;bool caught=false;
        try {auto invalid=effects::createReverb({8000,256,2},bad);}catch(const std::invalid_argument&) {caught=true;}
        require(caught,"invalid initial parameters accepted");
    }
    // Invalid blocks after a populated tail must neither adopt targets nor mutate state/output.
    for(unsigned which=0;which<10;++which) {
        auto tested=effects::createReverb({8000,256,2},p),witness=effects::createReverb({8000,256,2},p);
        std::array<double,256> x{},y{},outL{},outR{},wL{},wR{};x.fill(.003);y.fill(-.001);
        const double* input[]{x.data(),y.data()};double* output[]{outL.data(),outR.data()},*wo[]{wL.data(),wR.data()};
        for(unsigned k=0;k<20;++k) {require(process(*tested,{input,output,2,256},p),"warm tested");require(process(*witness,{input,wo,2,256},p),"warm witness");}
        outL.fill(123);outR.fill(-456);auto bad=parameters(100,0,0);ProcessBlock block{input,output,2,256};
        switch(which) {
            case 0:block.channels=1;break;case 1:block.frames=257;break;
            case 2:block.input=nullptr;break;case 3:block.output=nullptr;break;
            case 4:input[1]=nullptr;break;case 5:output[1]=nullptr;break;
            case 6:y[255]=NAN;break;case 7:y[255]=INFINITY;break;
            case 8:bad[0]=NAN;break;case 9:bad[2]=101;break;
        }
        require(!process(*tested,block,bad),"invalid process accepted");
        for(unsigned n=0;n<256;++n)require(outL[n]==123 && outR[n]==-456,"invalid block changed output");
        input[1]=y.data();output[1]=outR.data();y[255]=-.001;
        for(unsigned k=0;k<10;++k) {
            require(process(*tested,{input,output,2,256},p) && process(*witness,{input,wo,2,256},p),"post-invalid processing");
            for(unsigned n=0;n<256;++n)require(outL[n]==wL[n] && outR[n]==wR[n],"invalid block changed DSP state/target");
        }
    }
    // Sidechain is completely ignored, as are slots outside the reverb's controls.
    auto tested=effects::createReverb({8000,256,2},p),witness=effects::createReverb({8000,256,2},p);
    std::array<double,256> x{},outL{},outR{},wL{},wR{},side{};x.fill(.001);side.fill(NAN);
    const double* input[]{x.data(),x.data()},*sc[]{side.data(),side.data()};double* output[]{outL.data(),outR.data()},*wo[]{wL.data(),wR.data()};
    auto extra=p;for(unsigned k=ReverbWidthPercent+1;k<MaxNodeParameters;++k)extra[k]=NAN;
    for(unsigned k=0;k<32;++k) {
        require(process(*tested,{input,output,2,256,sc},extra) && process(*witness,{input,wo,2,256},p),"ignored data accepted");
        require(outL==wL && outR==wR,"ignored sidechain/slots affected processing");
    }
    // Finite extreme excitation eventually exceeds double: first failed entire block stays untouched.
    auto extreme=effects::createReverb({8000,256,2},parameters(100,0,100));x.fill(std::numeric_limits<double>::max());bool fault=false;
    for(unsigned k=0;k<125;++k) {
        outL.fill(123);outR.fill(-456);
        if(!process(*extreme,{input,output,2,256},parameters(100,0,100))) {
            fault=true;for(unsigned n=0;n<256;++n)require(outL[n]==123 && outR[n]==-456,"arithmetic failure wrote partial block");break;
        }
        for(unsigned n=0;n<256;++n)require(std::isfinite(outL[n]) && std::isfinite(outR[n]),"successful block nonfinite");
    }
    require(fault,"finite extreme fault not reached within fixed 4 seconds");
    std::printf("memory retained=%zu peak=%zu reserve=%llu limit=%llu\n",retained,peak,ReverbPreparationReserveBytes,ReverbInstanceMemoryBytes);
}
void dcTests() {
    unsigned cases=0;double maximumError=0,maximumSeconds=0;
    for(double fs:rates)for(double decay:{0.0,50.0,100.0})for(double damping:{0.0,50.0,100.0}) {
        const double g=.7+.28*decay/100,a=.4*damping/100,q=.012000000000001;
        const double r=std::nextafter(g+a*(1-g),std::numeric_limits<double>::infinity());
        const size_t k=size_t(std::ceil(std::log((1e-8/4)/(81*q))/std::log(r)))+2;
        const auto right=reference::lengths(fs,1);size_t sum=0;for(unsigned i=8;i<12;++i)sum+=right[i];
        const size_t settle=k*(right[7]+1)+32*sum,warm=(settle+255)/256*256,observe=size_t(std::ceil(.05*fs));
        const double seconds=double(warm+observe)/fs,bound=q*(81*std::pow(r,double(k))+432*std::pow(2.,-32))+2e-9;
        require(std::isfinite(seconds) && std::isfinite(bound) && seconds<=64 && bound<1e-8,"predeclared DC duration/bound exceeded before processing");
        maximumSeconds=std::max(maximumSeconds,seconds);
        for(unsigned channels:{1u,2u}) {
            auto p=parameters(decay,damping);auto node=effects::createReverb({fs,256,channels},p);
            std::array<double,256> in{},l{},rr{};in.fill(.001);const double* inputs[]{in.data(),in.data()};double* outputs[]{l.data(),rr.data()};
            const double expected=channels*(decay==0?.0004:(decay==50?.00075:.006));double error=0;
            for(size_t offset=0;offset<warm+observe;) {
                const unsigned frames=unsigned(std::min<size_t>(256,warm+observe-offset));
                require(process(*node,{inputs,outputs,channels,frames},p),"DC process");
                if(offset>=warm)for(unsigned c=0;c<channels;++c)for(unsigned n=0;n<frames;++n) {
                    // The bound is on the network's output, a third of the wet signal.
                    const double e=std::abs(outputs[c][n]/3-expected);
                    require(std::isfinite(outputs[c][n]) && std::isfinite(expected) && std::isfinite(e),"DC oracle finite");error=std::max(error,e);
                    require(e<=1e-8,"DC failed fixed convergence tolerance");
                }
                offset+=frames;
            }
            maximumError=std::max(maximumError,error);++cases;
            std::printf("DC case=%u fs=%.17g channels=%u decay=%.0f damping=%.0f k=%zu warm=%zu observe=%zu seconds=%.17g bound=%.17g expected=%.17g max_error=%.17g\n",cases,fs,channels,decay,damping,k,warm,observe,seconds,bound,expected,error);std::fflush(stdout);
        }
    }
    require(cases==90,"DC matrix count");std::printf("DC summary cases=%u max_seconds=%.17g max_error=%.17g\n",cases,maximumSeconds,maximumError);
}
void decayAndSpectrumTests() {
    constexpr size_t count=65536;constexpr double fs=8000,amplitude=.001;
    auto input=empty(count,1);input[0][0]=amplitude;double previousLate=-1;
    for(double decay:{0.0,50.0,100.0}) {
        auto p=parameters(decay,50);auto actual=render(input,{fs,256,1},p);
        auto oracle=reference::recurrence(input,fs,1,p,{});
        const double err=compare(actual,oracle,1,2e-10);maximumReferenceError=std::max(maximumReferenceError,err);
        double early=0,late=0;
        for(size_t n=16000;n<32000;++n)early+=actual[0][n]*actual[0][n];
        for(size_t n=48000;n<64000;++n)late+=actual[0][n]*actual[0][n];
        require(std::isfinite(early) && std::isfinite(late) && late>0 && late<early && late>previousLate,"windowed decay persistence ordering");previousLate=late;
        std::printf("decay value=%.0f energy_2_4=%.17g energy_6_8=%.17g reference_error=%.17g\n",decay,early,late,err);
    }
    double previousRatio=std::numeric_limits<double>::infinity();
    for(double damping:{0.0,50.0,100.0}) {
        auto actual=render(input,{fs,256,1},parameters(0,damping));
        // Weighted absolute impulse norm bounds the omitted infinite response.
        const auto ls=reference::lengths(fs,0);const double rho=std::exp(1./1024),a=.4*damping/100;
        double norm=0,minComb=1,minDiffusion=1;
        for(unsigned i=0;i<8;++i) {
            const double rl=std::pow(rho,ls[i]),loop=.7*(1-a)*rl/(1-a*rho);
            require(loop<1 && a*rho<1,"comb weighted norm pole");norm+=rl/(1-loop);minComb=std::min(minComb,1-loop);
        }
        norm*=.015;
        for(unsigned i=8;i<12;++i) {const double ru=std::pow(rho,ls[i]);require(.5*ru<1,"diffusion weighted norm pole");norm*=1+ru/(1-.5*ru);minDiffusion=std::min(minDiffusion,1-.5*ru);}
        const double omitted=norm*std::pow(rho,-double(count));require(std::isfinite(norm) && std::isfinite(omitted) && omitted<1e-12,"spectral truncation bound");
        double energies[2]{},analyticEnergies[2]{},maximum=0;
        for(unsigned band=0;band<2;++band)for(unsigned j=0;j<64;++j) {
            const double frequency=(band?2000:40)+(j+.5)*(band?1500:360)/64;
            const auto z=std::polar(1.0,-2*std::numbers::pi*frequency/fs);std::complex<double> sum=0,power=1;
            for(size_t n=0;n<count;++n) {sum+=actual[0][n]*power;power*=z;}
            sum/=amplitude;
            const auto expected=reference::transfer(fs,0,0,damping,frequency);
            const double err=std::abs(sum-expected);
            require(std::isfinite(sum.real()) && std::isfinite(sum.imag()) && std::isfinite(expected.real()) && std::isfinite(expected.imag()) && std::isfinite(err),"spectral oracle finite");
            maximum=std::max(maximum,err);require(err<=2e-8,"complex spectrum vs analytic transfer");
            energies[band]+=std::norm(sum)/64;analyticEnergies[band]+=std::norm(expected)/64;
        }
        const double ratio=energies[1]/energies[0];require(std::isfinite(ratio) && std::isfinite(analyticEnergies[1]/analyticEnergies[0]) && ratio<previousRatio,"spectral damping band ratio ordering");previousRatio=ratio;
        std::printf("spectrum damping=%.0f low_mean=%.17g high_mean=%.17g sampled_mean_ratio=%.17g analytic_mean_ratio=%.17g max_complex_error=%.17g truncation_bound=%.17g min_comb_denominator=%.17g min_diffusion_denominator=%.17g filter_denominator=%.17g\n",damping,energies[0],energies[1],ratio,analyticEnergies[1]/analyticEnergies[0],maximum,omitted,minComb,minDiffusion,1-a*rho);
    }
}
void juceComparisons() {
    for(double fs:rates)for(unsigned channels:{1u,2u})for(double damping:{0.0,50.0,100.0}) {
        auto in=fixture(size_t(std::ceil(.5*fs)),channels);const auto p=parameters(50,damping);
        auto actual=render(in,{fs,256,channels},p),juce=juceReference(in,fs,channels,p);double error=0,peak=0;
        for(unsigned c=0;c<channels;++c)for(size_t n=0;n<in[c].size();++n) {
            const double err=std::abs(actual[c][n]-juce[c][n]);
            require(std::isfinite(juce[c][n]) && std::isfinite(actual[c][n]) && std::isfinite(err),"JUCE secondary finite");peak=std::max(peak,std::abs(juce[c][n]));error=std::max(error,err);
        }
        require(peak>0,"JUCE secondary nonzero");
        std::printf("JUCE_secondary fs=%.17g channels=%u damping=%.0f max_error=%.17g float_peak=%.17g\n",fs,channels,damping,error,peak);
    }
}
}
int main() {
    const unsigned initialMxcsr=_mm_getcsr();const int initialRounding=std::fegetround();
    // Isolated offline harness uses gradual underflow; no hardware or engine policy changes.
    std::fesetround(FE_TONEAREST);_mm_setcsr(initialMxcsr & ~unsigned(0xe040));
    std::printf("reverb bench mxcsr_before=%u mxcsr_test=%u\n",initialMxcsr,_mm_getcsr());std::fflush(stdout);
    try {
        invalidAndMemoryTests();transientTests();phaseAndLevelTests();decayAndSpectrumTests();juceComparisons();dcTests();
        std::printf("PASS checks=%llu calls=%llu max_reference_error=%.17g\n",checks,calls,maximumReferenceError);
        std::fesetround(initialRounding);_mm_setcsr(initialMxcsr);return 0;
    } catch(const std::exception& error) {
        reverbprobe::failAfter=std::numeric_limits<size_t>::max();std::fesetround(initialRounding);_mm_setcsr(initialMxcsr);
        std::fprintf(stderr,"FIRST FAILURE checks=%llu calls=%llu reason=%s\n",checks,calls,error.what());return 1;
    }
}
