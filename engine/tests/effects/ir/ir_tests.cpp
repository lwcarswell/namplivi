#include "effects/nam_ir.h"
#include "ir_stage.h"
#include "memory_probe.h"
#include <algorithm>
#include <array>
#include <chrono>
#include <cmath>
#include <complex>
#include <cstdio>
#include <cstring>
#include <limits>
#include <numbers>
#include <stdexcept>
#include <string>
#include <vector>
#ifndef _WIN32
#include <cerrno>
// The CRT's fopen_s elsewhere: C11's "x" mode, which macOS's fopen takes.
static int fopen_s(std::FILE** file,const char* name,const char* mode) { *file=std::fopen(name,mode);return *file ? 0 : errno; }
#endif

namespace {
uint64_t checks=0;
double maximumConvolutionError=0,maximumConversionError=0;
void check(bool ok,const char* label){++checks;if(!ok)throw std::runtime_error(label);}
void near(double a,double b,double tolerance,const char* label){
    if(!std::isfinite(a)||std::abs(a-b)>tolerance){std::fprintf(stderr,"actual %.17g expected %.17g tolerance %.17g\n",a,b,tolerance);check(false,label);}++checks;
}
namplivi::ImpulseResponseData source(uint32_t frames,uint32_t rate=48000,uint32_t channels=1){
    namplivi::ImpulseResponseData result;result.frames=frames;result.sampleRate=rate;result.channels=channels;
    for(uint32_t c=0;c<channels;++c)result.samples[c].resize(frames);return result;
}
using Signal=std::array<std::vector<double>,2>;
Signal signal(size_t size){return {std::vector<double>(size),std::vector<double>(size)};}
std::unique_ptr<namplivi::ProcessingNode> prepare(const namplivi::ImpulseResponseData& input,double rate=48000,uint32_t channels=2,uint32_t block=256){
    return namplivi::effects::createNamIr({rate,block,channels},input,[]{});
}
Signal render(namplivi::ProcessingNode& node,const Signal& input,uint32_t channels=2,const std::vector<uint32_t>& partitions={256},bool inplace=false,bool zeroGaps=false){
    Signal result=signal(input[0].size());size_t at=0,part=0;
    while(at<input[0].size()){
        uint32_t count=static_cast<uint32_t>(std::min<size_t>(partitions[part++%partitions.size()],input[0].size()-at));
        std::array<std::array<double,256>,2> local{};
        for(uint32_t c=0;c<channels;++c)std::copy_n(input[c].data()+at,count,local[c].data());
        const double* in[]{local[0].data(),local[1].data()};
        double* out[]{inplace?local[0].data():result[0].data()+at,inplace?local[1].data():result[1].data()+at};
        size_t allocations=irprobe::allocations,frees=irprobe::deallocations;
        bool ok=node.process({in,out,channels,count},namplivi::NodeParameters{});
        if(zeroGaps)ok=ok&&node.process({in,out,channels,0},namplivi::NodeParameters{});
        check(ok,"IR process succeeds");check(irprobe::allocations==allocations&&irprobe::deallocations==frees,"IR process has no new/delete");
        if(inplace)for(uint32_t c=0;c<channels;++c)std::copy_n(local[c].data(),count,result[c].data()+at);
        at+=count;
    }
    return result;
}
void compare(const Signal& a,const Signal& b,uint32_t channels,double tolerance,const char* what){
    for(uint32_t c=0;c<channels;++c)for(size_t i=0;i<a[c].size();++i){maximumConvolutionError=std::max(maximumConvolutionError,std::abs(a[c][i]-b[c][i]));near(a[c][i],b[c][i],tolerance,what);}
}
// Mathematical source-oriented reference: distribute each source coefficient
// over the output grid in long double. Product must not be called here.
std::vector<double> convertedReference(const std::vector<float>& input,double sourceRate,double targetRate){
    if(sourceRate==targetRate)return std::vector<double>(input.begin(),input.end());
    const long double ratio=static_cast<long double>(sourceRate)/targetRate;
    const long double cutoff=std::min(1.L,1/ratio),radius=32/cutoff,pi=std::numbers::pi_v<long double>;
    // The source's duration, and every frame the last source sample's kernel reaches.
    const size_t count=static_cast<size_t>(std::max(std::ceil(input.size()/ratio),std::ceil((input.size()-1+radius)/ratio)));
    std::vector<long double> accumulated(count);
    for(size_t i=0;i<input.size();++i){
        if(input[i]==0)continue;
        const int64_t first=std::max<int64_t>(0,static_cast<int64_t>(std::ceil((i-radius)/ratio)));
        const int64_t last=std::min<int64_t>(count-1,static_cast<int64_t>(std::floor((i+radius)/ratio)));
        for(int64_t m=first;m<=last;++m){
            const long double z=cutoff*(m*ratio-i);
            if(std::abs(z)>=32)continue;
            const long double sinc=z==0?1:std::sin(pi*z)/(pi*z);
            const long double window=.42L+.5L*std::cos(pi*z/32)+.08L*std::cos(2*pi*z/32);
            accumulated[m]+=static_cast<long double>(input[i])*ratio*cutoff*sinc*window;
        }
    }
    return std::vector<double>(accumulated.begin(),accumulated.end());
}
void bounds(){
    auto s=source(16);s.samples[0][0]=1;
    for(auto spec:{namplivi::PrepareSpec{7999,128,1},namplivi::PrepareSpec{192001,128,1},namplivi::PrepareSpec{48000,31,1},namplivi::PrepareSpec{48000,257,1},namplivi::PrepareSpec{48000,128,0},namplivi::PrepareSpec{48000,128,3},namplivi::PrepareSpec{std::numeric_limits<double>::quiet_NaN(),128,1}}){
        bool refused=false;try{auto n=namplivi::effects::createNamIr(spec,s,[]{});}catch(const std::invalid_argument&){refused=true;}check(refused,"invalid prepare rejected");
    }
    for(int bad=0;bad<7;++bad){
        auto invalid=s;
        if(bad==0)invalid.channels=3;if(bad==1)invalid.sampleRate=7999;if(bad==2)invalid.frames=0;
        if(bad==3)invalid.frames=96001;if(bad==4)invalid.samples[0].pop_back();
        if(bad==5)invalid.samples[0][0]=std::numeric_limits<float>::infinity();
        if(bad==6){invalid.channels=2;invalid.samples[1]=invalid.samples[0];}
        bool refused=false;try{auto n=prepare(invalid,48000,1);}catch(const std::invalid_argument&){refused=true;}check(refused,"invalid source rejected");
    }
    auto n=prepare(s);check(n->latencyFrames()==0,"factory zero latency");
    double in[2]{.2,.3},out[2]{123,123};const double* ip[]{&in[0],&in[1]};double* op[]{&out[0],&out[1]};
    check(n->process({ip,op,2,0},{}),"zero frames accepted");check(out[0]==123&&out[1]==123,"zero frames preserve output");
    check(!n->process({nullptr,op,2,1},{}),"null input rejected");check(!n->process({ip,nullptr,2,1},{}),"null output rejected");
    check(!n->process({ip,op,1,1},{}),"wrong channel count rejected");check(!n->process({ip,op,2,257},{}),"oversized block rejected");
    in[1]=std::numeric_limits<double>::infinity();check(!n->process({ip,op,2,1},{}),"nonfinite input rejected");check(out[0]==123&&out[1]==123,"bad block preserves whole output");
    in[1]=.3;namplivi::NodeParameters ignored;ignored.fill(std::numeric_limits<double>::quiet_NaN());
    check(n->process({ip,op,2,1,ip},ignored),"IR ignores parameters and sidechain");near(out[0],.2,0,"direct delta exact, no gain reapplied");near(out[1],.3,0,"direct delta right independent");
    std::puts("PASS prepare/source/process bounds, ignored parameters, zero algorithmic latency");
}
void impulseAndPartitions(){
    for(uint32_t rate:{8000u,44100u,48000u,96000u,192000u})for(uint32_t channels:{1u,2u}){
        const uint32_t length=2*rate;auto s=source(length,rate,channels);
        for(uint32_t c=0;c<channels;++c)for(uint32_t i=0;i<length;++i)s.samples[c][i]=static_cast<float>(.003*std::sin(i*.71+c)*std::exp(-double(i)/length));
        s.samples[0][0]=.25f;if(channels==2)s.samples[1][0]=-.5f;
        auto input=signal(length+257);input[0][0]=input[1][0]=1;
        auto n=prepare(s,rate,channels);auto actual=render(*n,input,channels,{32,64,97,128,160,256});
        double error=0;for(uint32_t c=0;c<channels;++c)for(size_t i=0;i<input[0].size();++i){double expected=i<length?s.samples[c][i]:0;error=std::max(error,std::abs(actual[c][i]-expected));near(actual[c][i],expected,2e-6,"two-second full impulse preserves coefficients and tail length");}
        maximumConvolutionError=std::max(maximumConvolutionError,error);
    }
    auto s=source(24001,48000,2);std::vector<uint32_t> taps{0,1,127,128,255,256,511,1023,1024,2047,2048,4096,8191,8192,16383,16384,23999};
    for(size_t i=0;i<taps.size();++i){s.samples[0][taps[i]]=static_cast<float>((i%2?-.04:.025)/(1+i));s.samples[1][taps[i]]=static_cast<float>((i%2?.03:-.01)/(1+i));}
    auto input=signal(32768),expected=signal(32768);
    for(size_t i=0;i<input[0].size();++i){input[0][i]=i<2400?.1*std::sin(i*.041):0;input[1][i]=i<1700?-.09*std::cos(i*.137):0;}
    for(uint32_t c=0;c<2;++c)for(size_t i=0;i<input[c].size();++i)for(auto tap:taps)if(i>=tap)expected[c][i]+=s.samples[c][tap]*input[c][i-tap];
    auto n=prepare(s),single=prepare(s),alias=prepare(s);auto full=render(*n,input),one=render(*single,input,2,{1},false,true),inplace=render(*alias,input,2,{3,31,7,11,17,29,61,127,223,256},true,true);
    compare(full,expected,2,2e-6,"sparse scalar convolution reference across all tier boundaries");
    compare(full,one,2,0,"one frame and 256 frame calls bit-identical");compare(full,inplace,2,0,"six partitions and in-place bit-identical");
    input[1].assign(input[1].size(),0);auto silentRight=prepare(s);auto isolated=render(*silentRight,input);
    for(double v:isolated[1])near(v,0,0,"silent right has no leakage from left");
    std::printf("PASS full 2s impulses at five rates, mono/stereo, sparse direct convolution, partitions and in-place; max_error %.17g\n",maximumConvolutionError);
}
void conversion(){
    for(uint32_t from:{8000u,44100u,48000u,192000u})for(double to:{8000.,44100.,48000.,192000.}){
        auto s=source(257,from,2);s.samples[0][0]=.5f;s.samples[0][128]=.7f;s.samples[0][256]=-.2f;
        for(size_t i=0;i<257;++i)s.samples[1][i]=static_cast<float>(.05*std::sin(i*.08));
        auto left=convertedReference(s.samples[0],from,to),right=convertedReference(s.samples[1],from,to);
        auto input=signal(left.size()+256);input[0][0]=input[1][0]=1;auto n=prepare(s,to,2);auto output=render(*n,input,2,{32,64,97,128,160,256});
        double error=0;for(uint32_t c=0;c<2;++c)for(size_t i=0;i<output[c].size();++i){const auto& ref=c==0?left:right;double value=i<ref.size()?ref[i]:0;error=std::max(error,std::abs(value-output[c][i]));near(output[c][i],value,2e-6,"independent source-oriented sinc conversion plus convolution");}
        maximumConversionError=std::max(maximumConversionError,error);
        double sum=0,actualSum=0;for(double v:left)sum+=v;for(double v:output[0])actualSum+=v;
        near(actualSum,sum,2e-5,"converted DC equals independent coefficient sum, including boundaries");
        for(double freq:{10.,100.,std::min(double(from),to)*.2}){
            std::complex<double> expected=0,actual=0;
            for(size_t i=0;i<output[0].size();++i){auto phase=std::polar(1.,-2*std::numbers::pi*freq*i/to);actual+=output[0][i]*phase;if(i<left.size())expected+=left[i]*phase;}
            near(std::abs(actual-expected),0,2e-5,"converted frequency response independent reference");
        }
        std::printf("CONVERSION source %u target %.17g frames %zu boundary_dc %.17g max_error %.17g\n",from,to,left.size(),actualSum,error);
    }
    std::printf("PASS conversion 16 rate pairs, exact-length impulse/DC/frequencies; max_error %.17g\n",maximumConversionError);
}
void passbandAndRejection(){
    double passError=0,rejection=0;
    for(auto rates:{std::pair{192000u,8000u},std::pair{192000u,48000u},std::pair{48000u,8000u},std::pair{44100u,48000u},std::pair{8000u,192000u}}){
        const auto [from,to]=rates;const double ratio=double(from)/to,cutoff=std::min(1.,1/ratio);
        const uint32_t sourceFrames=from/8,edge=static_cast<uint32_t>(std::ceil((32/cutoff)/ratio))+8;
        for(int mode=0;mode<(from>to?3:2);++mode){
            const double frequency=mode==0?0:mode==1?.4*std::min(from,to):.7*to;
            auto s=source(sourceFrames,from);for(uint32_t i=0;i<sourceFrames;++i)s.samples[0][i]=static_cast<float>(.001*std::cos(2*std::numbers::pi*frequency*i/from));
            const uint32_t targetFrames=static_cast<uint32_t>(std::ceil(double(sourceFrames)*to/from));
            auto input=signal(targetFrames);input[0][0]=1;auto n=prepare(s,to,1);auto out=render(*n,input,1);
            double normalized=0;
            for(uint32_t i=edge;i<targetFrames-edge;++i){
                const double expected=mode==2?0:.001*ratio*std::cos(2*std::numbers::pi*frequency*i/to);
                normalized=std::max(normalized,std::abs(out[0][i]-expected)/(.001*ratio));
            }
            check(normalized<(mode==2?1e-4:1e-3),mode==2?"above target Nyquist attenuated at least 80dB":"analytic DC/passband gain within 0.1 percent after explicit source/target correction");
            if(mode==2)rejection=std::max(rejection,normalized);else passError=std::max(passError,normalized);
            std::printf("SPECTRAL source %u target %u frequency %.17g mode %s edge_frames %u normalized_error %.17g\n",from,to,frequency,mode==0?"dc":mode==1?"passband":"stopband",edge,normalized);
        }
    }
    std::printf("PASS analytical passband gain and above-Nyquist rejection independent of sinc oracle; max_pass_error %.17g max_stop_ratio %.17g\n",passError,rejection);
}
void causalAndFaults(){
    auto s=source(20000,48000,2);for(uint32_t c=0;c<2;++c)for(auto i:{127u,128u,255u,256u,1023u,1024u,2047u,2048u,8191u,8192u,16383u,16384u})s.samples[c][i]=.1f;
    auto first=signal(24000),second=signal(24000);
    for(uint32_t c=0;c<2;++c)for(uint32_t i=0;i<24000;++i){first[c][i]=.01*std::sin(i*.031+c);second[c][i]=i<17013?first[c][i]:-first[c][i]+.3;}
    auto a=prepare(s),b=prepare(s);auto x=render(*a,first,2,{256}),y=render(*b,second,2,{32,97,256,1});
    for(uint32_t c=0;c<2;++c)for(uint32_t i=0;i<17013;++i)near(x[c][i],y[c][i],0,"future input changes cannot affect already due samples across tier boundaries");
    auto huge=source(4097);huge.samples[0].assign(4097,std::numeric_limits<float>::max());
    size_t baseline=irprobe::live;bool refused=false;try{auto n=prepare(huge);}catch(const std::invalid_argument&){refused=true;}
    check(refused,"finite source producing FFT overflow rejected during preparation");check(irprobe::live==baseline,"overflow preparation releases temporary allocations");
    auto twice=source(1);twice.samples[0][0]=2;auto n=prepare(twice);
    double left=std::numeric_limits<double>::max(),right=.1,outL=123,outR=123;const double* in[]{&left,&right};double* out[]{&outL,&outR};
    check(!n->process({in,out,2,1},{}),"finite input producing direct arithmetic overflow refused");check(outL==123&&outR==123,"numeric fault preserves whole caller output");
    std::puts("PASS causality at tier boundaries and numerical fault containment");
}

void quotaBoundaries(){
    for(uint32_t length:{257u,258u,383u,384u,2047u,2048u,2049u,16383u,16384u,16385u,24577u,384000u})for(uint32_t channels:{1u,2u}){
        auto s=source(length,192000,channels);
        for(uint32_t c=0;c<channels;++c){s.samples[c][0]=c?-.2f:.3f;s.samples[c][length-1]=c?.1f:-.15f;}
        const uint32_t prefix=channels==1?17:31;auto input=signal(length+prefix+257),expected=signal(input[0].size());
        for(uint32_t c=0;c<channels;++c){input[c][prefix]=1;for(uint32_t i=0;i<length;++i)expected[c][prefix+i]=s.samples[c][i];}
        auto first=prepare(s,192000,channels),second=prepare(s,192000,channels);
        s={}; // The caller's decoded coefficients cease to exist before process.
        auto single=render(*first,input,channels,{1},false,true),irregular=render(*second,input,channels,{17,1,31,3,127,64,97,160,256},true,true);
        compare(single,expected,channels,2e-6,"2B deadline at each kernel/tier boundary, nonaligned impulse");
        compare(single,irregular,channels,0,"all one-sample pauses/zero calls and irregular resumptions identical");
    }
    std::puts("PASS 24 tier-length/channel cases, old/new boundaries, nonaligned impulse starts, source released before process and quota resumptions with zero-frame pauses");
}

void preparationAndMemory(){
    auto s=source(16000,8000,2);s.samples[0][0]=1;s.samples[1][15999]=.5;
    size_t baseline=irprobe::live;irprobe::peak=baseline;
    auto n=prepare(s,192000,2);
    const size_t peak=irprobe::peak-baseline,retained=irprobe::live-baseline;
    check(peak<=namplivi::IrDspMemoryBytes,"measured maximum-rate stereo preparation fits 24 MiB including scratch");
    n.reset();check(irprobe::live==baseline,"all DSP requested bytes released on control");
    std::printf("MEMORY source8000 target192000 channels2 frames384000 peak_requested_bytes %zu retained_requested_bytes %zu limit %llu\n",peak,retained,static_cast<unsigned long long>(namplivi::IrDspMemoryBytes));
    auto smaller=source(20001,48000,2);smaller.samples[0][0]=.5;smaller.samples[1][16384]=.2;
    size_t allocationsBefore=irprobe::allocations;{auto prepared=prepare(smaller);}
    const size_t factoryAllocations=irprobe::allocations-allocationsBefore;
    for(size_t failure=0;failure<factoryAllocations;++failure){
        baseline=irprobe::live;irprobe::failAfter=failure;bool failed=false;
        try{auto prepared=prepare(smaller);}catch(const std::bad_alloc&){failed=true;}
        irprobe::failAfter=std::numeric_limits<size_t>::max();
        check(failed,"each factory allocation failure propagated");check(irprobe::live==baseline,"allocation failure destroys partial factory resources");
    }
    struct Cancelled{};size_t totalCalls=0;
    {auto prepared=namplivi::effects::createNamIr({44100,256,2},smaller,[&]{++totalCalls;});}
    check(totalCalls>8,"cancellation checkpoints during conversion and partition preparation");
    for(size_t point:{size_t(1),size_t(2),totalCalls/2,totalCalls-1,totalCalls}){
        baseline=irprobe::live;size_t calls=0;bool cancelled=false;
        try{auto prepared=namplivi::effects::createNamIr({44100,256,2},smaller,[&]{if(++calls==point)throw Cancelled{};});}catch(const Cancelled&){cancelled=true;}
        check(cancelled&&calls==point,"cancellation throws at requested preparation checkpoint");check(irprobe::live==baseline,"cancelled conversion/FFT preparation releases all DSP allocations");
    }
    auto token=std::make_shared<int>(7);std::weak_ptr<int> weak=token;
    {std::function<void()> callback=[token]{};auto prepared=namplivi::effects::createNamIr({48000,256,2},smaller,callback);token.reset();callback={};check(weak.expired(),"factory does not retain cancellation callback");}
    std::printf("PASS memory, %zu injected allocation failures, %zu cancellation checkpoints and no retained callback\n",factoryAllocations,totalCalls);
}
void offHistories(){
    auto s=source(1400,48000,2);s.samples[0][1000]=.8f;s.samples[1][1300]=-.4f;
    namplivi::IrStage stage({48000,256,2},prepare(s),false);
    auto input=signal(2048),actual=signal(2048);input[0][0]=.3;input[1][0]=.2;
    for(size_t start=0;start<2048;start+=256){
        const double* in[]{input[0].data()+start,input[1].data()+start};double* out[]{actual[0].data()+start,actual[1].data()+start};
        namplivi::NodeParameters p{};p[namplivi::IrEnabled]=start>=512?1:0;
        size_t allocations=irprobe::allocations,frees=irprobe::deallocations;
        check(stage.process({in,out,2,256},p),"real A IR stage processes actual convolution");
        check(allocations==irprobe::allocations&&frees==irprobe::deallocations,"real wrapper plus convolution has no allocation/destruction");
    }
    near(actual[0][0],.3,0,"IR off exact dry");near(actual[1][0],.2,0,"IR off right exact dry");
    near(actual[0][1000],.3*.8f,2e-6,"left delayed IR history continues during off");near(actual[1][1300],-.2*.4f,2e-6,"right delayed IR history continues independently during off");
    std::puts("PASS A wrapper with real factory retains both histories during off");
}

void benchmark(const char* newCsv){
    struct Case {uint32_t rate,frames,channels,kernel;};
    std::vector<Case> cases{{48000,128,1,2400},{48000,128,2,2400}};
    for(uint32_t rate:{8000u,44100u,48000u,96000u,192000u})for(uint32_t frames:{32u,64u,97u,128u,160u,256u})cases.push_back({rate,frames,2,2*rate});
    struct Measurement {std::vector<double> times=std::vector<double>(10000);double guard=0;uint32_t warmup=0;};
    std::vector<Measurement> results(cases.size());
    for(size_t ci=0;ci<cases.size();++ci){
        auto c=cases[ci];auto kernel=source(c.kernel,c.rate,c.channels);
        for(uint32_t channel=0;channel<c.channels;++channel)for(uint32_t i=0;i<c.kernel;++i)kernel.samples[channel][i]=static_cast<float>(.1/c.kernel*std::sin(i*.071+channel));
        auto n=prepare(kernel,c.rate,c.channels,c.frames);
        std::array<std::array<double,256>,2> input{},output{};input[0].fill(.03);input[1].fill(-.01);
        const double* in[]{input[0].data(),input[1].data()};double* out[]{output[0].data(),output[1].data()};
        const namplivi::ProcessBlock block{in,out,c.channels,c.frames};const namplivi::NodeParameters params{};
        results[ci].warmup=std::max(2000u,(c.kernel+c.frames-1)/c.frames+64);
        for(uint32_t i=0;i<results[ci].warmup;++i)check(n->process(block,params),"IR benchmark warmup succeeds");
        for(double& duration:results[ci].times){
            auto begin=std::chrono::steady_clock::now();bool ok=n->process(block,params);auto end=std::chrono::steady_clock::now();
            duration=std::chrono::duration<double,std::micro>(end-begin).count();check(ok,"IR benchmark process succeeds");results[ci].guard+=output[0][c.frames-1];
        }
    }
    // Preserve call order and full precision. All file/console I/O follows every
    // measured loop. Percentile convention is the same as the tone stack bench.
    std::FILE* file=nullptr;check(fopen_s(&file,newCsv,"wx")==0&&file,"new benchmark CSV required");
    std::unique_ptr<std::FILE,decltype(&std::fclose)> raw(file,&std::fclose);
    std::fprintf(raw.get(),"case,rate,frames,channels,kernel_frames,tier_8192_active,iteration,stream_frame_start,boundary_128,boundary_1024,boundary_8192,duration_us\n");
    for(size_t ci=0;ci<cases.size();++ci){
        const auto c=cases[ci];const auto& r=results[ci];
        for(size_t i=0;i<r.times.size();++i){
            const uint64_t first=uint64_t(r.warmup+i)*c.frames,last=first+c.frames;
            std::fprintf(raw.get(),"%zu,%u,%u,%u,%u,%u,%zu,%llu,%u,%u,%u,%.17g\n",ci,c.rate,c.frames,c.channels,c.kernel,unsigned(c.kernel>16384),i,
                static_cast<unsigned long long>(first),unsigned(first/128!=last/128),unsigned(first/1024!=last/1024),unsigned(c.kernel>16384&&first/8192!=last/8192),r.times[i]);
        }
        auto sorted=r.times;std::sort(sorted.begin(),sorted.end());
        std::printf("BENCH case %zu rate %u frames %u channels %u kernel_frames %u warmup %u calls 10000 median_us %.8f p99_us %.8f max_us %.8f p99_budget_percent %.8f max_budget_percent %.8f guard %.17g\n",ci,c.rate,c.frames,c.channels,c.kernel,r.warmup,sorted[5000],sorted[9900],sorted.back(),sorted[9900]/(double(c.frames)/c.rate*1e6)*100,sorted.back()/(double(c.frames)/c.rate*1e6)*100,r.guard);
    }
    check(std::ferror(raw.get())==0,"raw duration writes succeeded");check(std::fclose(raw.release())==0,"raw duration file closed");
}

}
int main(int argc,char** argv){
    try{if(argc==3&&std::string(argv[1])=="--benchmark"){benchmark(argv[2]);return 0;}if(argc!=1)throw std::invalid_argument("Usage: ir_tests.exe [--benchmark NEW_CSV]");bounds();impulseAndPartitions();conversion();passbandAndRejection();causalAndFaults();quotaBoundaries();preparationAndMemory();offHistories();std::printf("PASS IR %llu checks; no UI or devices\n",static_cast<unsigned long long>(checks));return 0;}
    catch(const std::exception& e){std::fprintf(stderr,"FAIL after %llu checks: %s\n",static_cast<unsigned long long>(checks),e.what());return 1;}
}
