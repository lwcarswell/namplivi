#include "effects/nam_tone_stack.h"
#include "allocation.h"
#include "reference/NeuralAmpModeler/ToneStack.h"
#include <algorithm>
#include <array>
#include <chrono>
#include <cmath>
#include <complex>
#include <cstdio>
#include <limits>
#include <memory>
#include <numbers>
#include <stdexcept>
#include <string>
#include <vector>

namespace {
uint64_t checks=0;
void check(bool ok,const char* what) {++checks;if(!ok)throw std::runtime_error(what);}
void near(double actual,double expected,double tolerance,const char* what) {
    if(!std::isfinite(actual)||std::abs(actual-expected)>tolerance) {
        std::fprintf(stderr,"actual=%.17g expected=%.17g tolerance=%.17g\n",actual,expected,tolerance);
        check(false,what);
    }++checks;
}
namplivi::NodeParameters params(double bass=5,double middle=5,double treble=5,double enabled=1) {
    namplivi::NodeParameters p{};p[namplivi::ToneEnabled]=enabled;p[namplivi::ToneBass]=bass;p[namplivi::ToneMiddle]=middle;p[namplivi::ToneTreble]=treble;return p;
}
struct Buffers {
    std::array<std::array<double,256>,2> in{},out{};
    const double* ip[2]{in[0].data(),in[1].data()};double* op[2]{out[0].data(),out[1].data()};
    namplivi::ProcessBlock block(uint32_t frames=256,uint32_t channels=2) {return {ip,op,channels,frames};}
};
void process(namplivi::ProcessingNode& node,const namplivi::ProcessBlock& block,const namplivi::NodeParameters& p) {
    bool ok;uint64_t alloc,freed;
    {namplivi::AllocationScope scope;ok=node.process(block,p);alloc=namplivi::allocations;freed=namplivi::deallocations;}
    check(ok,"tone process accepted");check(alloc==0&&freed==0,"no new/delete in tone process");
}
using Coeff=std::array<double,5>;
template<class Original> struct Inspect : Original {
    Coeff get() const {return {this->mInputCoefficients[0],this->mInputCoefficients[1],this->mInputCoefficients[2],this->mOutputCoefficients[1],this->mOutputCoefficients[2]};}
};
Coeff referenceCoefficients(int band,double value,double rate) {
    // All coefficient formulas are executed by the preserved upstream source.
    if(band==0) {Inspect<recursive_linear_filter::LowShelf> f;f.SetParams({rate,150,.707,4*(value-5)});return f.get();}
    if(band==1) {Inspect<recursive_linear_filter::Peaking> f;f.SetParams({rate,425,value<5?1.5:.7,3*(value-5)});return f.get();}
    Inspect<recursive_linear_filter::HighShelf> f;f.SetParams({rate,1800,.707,2*(value-5)});return f.get();
}
void setup(dsp::tone_stack::BasicNamToneStack& reference,const namplivi::NodeParameters& p,double rate) {
    reference.Reset(rate,256);reference.SetParam("bass",p[namplivi::ToneBass]);reference.SetParam("middle",p[namplivi::ToneMiddle]);reference.SetParam("treble",p[namplivi::ToneTreble]);
}
void bounds() {
    for(auto spec:{namplivi::PrepareSpec{7999,32,1},namplivi::PrepareSpec{192001,32,1},namplivi::PrepareSpec{48000,31,1},namplivi::PrepareSpec{48000,257,1},namplivi::PrepareSpec{48000,32,0},namplivi::PrepareSpec{48000,32,3},namplivi::PrepareSpec{std::numeric_limits<double>::quiet_NaN(),32,1}}) {
        bool refused=false;try {auto n=namplivi::effects::createNamToneStack(spec,params());}catch(const std::invalid_argument&){refused=true;}check(refused,"invalid prepare refused");
    }
    Buffers b;auto p=params();auto n=namplivi::effects::createNamToneStack({48000,256,2},p);check(n->latencyFrames()==0,"zero latency");process(*n,b.block(0),p);
    for(auto bad:{params(-.1),params(5,10.1),params(5,5,std::numeric_limits<double>::quiet_NaN()),params(5,5,5,.5)})check(!n->process(b.block(),bad),"invalid parameter refused");
    auto bad=b.block();bad.frames=257;check(!n->process(bad,p),"oversized block refused");bad=b.block();bad.channels=1;check(!n->process(bad,p),"wrong channels refused");
    bad=b.block();bad.input=nullptr;check(!n->process(bad,p),"missing input refused");bad=b.block();bad.output=nullptr;check(!n->process(bad,p),"missing output refused");
    b.out[0].fill(123);b.out[1].fill(123);b.in[1][255]=std::numeric_limits<double>::infinity();check(!n->process(b.block(),p),"nonfinite input refused");
    for(auto& c:b.out)for(double sample:c)near(sample,123,0,"invalid block preserves all output");
    b.in[1].fill(0);b.in[0].fill(.1);p= params(5,5,5,0);p[namplivi::GainDb]=24;
    process(*n,b.block(),p);for(double sample:b.out[0])near(sample,.1,1e-12,"no preceding gain reapplied");
    std::puts("PASS bounds, invalid input, no sidechain, preceding slots ignored");
}
void stationary() {
    double maximum=0;int cases=0;
    for(double rate:{8000.,44100.,48000.,192000.})for(double bass:{0.,5.,10.})for(double mid:{0.,5.,10.})for(double treble:{0.,5.,10.})for(uint32_t frames:{32u,97u,256u}) {
        ++cases;auto p=params(bass,mid,treble);auto n=namplivi::effects::createNamToneStack({rate,256,2},p);dsp::tone_stack::BasicNamToneStack ref;setup(ref,p,rate);Buffers b;
        for(uint32_t offset=0;offset<8192;offset+=frames) {
            uint32_t count=std::min(frames,8192-offset);
            for(uint32_t i=0;i<count;++i) {double t=(offset+i)/rate;b.in[0][i]=offset+i==0 ? .1 : .02*(std::sin(2*std::numbers::pi*71*t)+std::sin(2*std::numbers::pi*425*t));b.in[1][i]=offset+i==199 ? -.17 : .01*std::cos(2*std::numbers::pi*2100*t);}
            double* input[]{b.in[0].data(),b.in[1].data()};auto expected=ref.Process(input,2,static_cast<int>(count));process(*n,b.block(count),p);
            for(uint32_t c=0;c<2;++c)for(uint32_t i=0;i<count;++i) {maximum=std::max(maximum,std::abs(expected[c][i]-b.out[c][i]));near(b.out[c][i],expected[c][i],2e-10,"stationary upstream sample agreement");}
        }
    }
    std::printf("PASS stationary original reference %d conditions, max_abs_error %.17g\n",cases,maximum);
}
void response() {
    double maximum=0;
    for(double rate:{8000.,48000.,192000.})for(auto p:{params(0,0,0),params(10,10,10),params(10,0,10),params(0,10,0),params()}) {
        auto n=namplivi::effects::createNamToneStack({rate,256,1},p);Buffers b;b.in[0][0]=1;
        std::vector<double> impulse(32768);
        for(uint32_t offset=0;offset<impulse.size();offset+=256) {process(*n,b.block(256,1),p);std::copy(b.out[0].begin(),b.out[0].end(),impulse.begin()+offset);b.in[0].fill(0);}
        check(std::abs(impulse[0])>0,"impulse begins at first sample, no inserted delay");
        for(double frequency:{10.,150.,425.,1800.,rate*.45}) {
            std::complex<double> z=std::polar(1.,-2*std::numbers::pi*frequency/rate),power=1,actual=0,expected=1;
            for(double sample:impulse) {actual+=sample*power;power*=z;}
            for(int band=0;band<3;++band) {auto c=referenceCoefficients(band,p[namplivi::ToneBass+band],rate);expected*=(c[0]+c[1]*z+c[2]*z*z)/(1.-c[3]*z-c[4]*z*z);}
            double error=std::abs(actual-expected);maximum=std::max(maximum,error);check(error<2e-7,"impulse frequency response agrees with upstream transfer function");
        }
    }
    std::printf("PASS impulse/analytic reference response 75 points; max_complex_error %.17g\n",maximum);
}
// Independently scheduled interpolation of coefficients extracted from upstream,
// using its original ring-buffer recursion. No product formulas copied here.
struct Adjustable : recursive_linear_filter::Base {
    Adjustable():Base(3,3){}
    void assign(Coeff c) {for(int i=0;i<3;++i)mInputCoefficients[i]=c[i];mOutputCoefficients[1]=c[3];mOutputCoefficients[2]=c[4];}
};
void transitions() {
    double maximum=0;
    for(double rate:{8000.,44100.,48000.,192000.}) {
        const int duration=static_cast<int>(std::ceil(rate*.005));auto p=params();auto n=namplivi::effects::createNamToneStack({rate,256,2},p);Buffers b;
        std::array<Adjustable,3> ref;std::array<Coeff,3> from,to,at;std::array<double,3> value{5,5,5};std::array<int,3> position{};
        for(int band=0;band<3;++band)from[band]=to[band]=at[band]=referenceCoefficients(band,5,rate);
        double wet=1,fromWet=1,toWet=1;int mixPosition=duration;
        for(int sample=0;sample<duration*14;++sample) {
            if(sample==duration || sample==duration+duration/3 || sample==duration*4 || sample==duration*7) {
                p=params(sample==duration ? 0 : 10,sample==duration*4 ? 0 : 8,sample==duration*7 ? 0 : 10);
                for(int band=0;band<3;++band)if(p[namplivi::ToneBass+band]!=value[band]) {value[band]=p[namplivi::ToneBass+band];from[band]=at[band];to[band]=referenceCoefficients(band,value[band],rate);position[band]=0;}
            }
            if(sample==duration*8 || sample==duration*8+duration/4 || sample==duration*10) {
                p[namplivi::ToneEnabled]=sample==duration*8+duration/4 ? 1 : 0;fromWet=wet;toWet=p[namplivi::ToneEnabled];mixPosition=0;
            }
            for(int band=0;band<3;++band) {
                if(position[band]<duration)++position[band];
                const double fraction=static_cast<double>(position[band])/duration;
                for(int j=0;j<5;++j)at[band][j]=from[band][j]*(1-fraction)+to[band][j]*fraction;
                ref[band].assign(at[band]);
            }
            if(mixPosition<duration)++mixPosition;
            double fraction=static_cast<double>(mixPosition)/duration;wet=fromWet*(1-fraction)+toWet*fraction;
            b.in[0][0]=.03*std::sin(sample*.07);b.in[1][0]=sample==duration*6 ? .05 : -.013;
            double* in[]{b.in[0].data(),b.in[1].data()};auto expected=in;
            for(auto& filter:ref)expected=filter.Process(expected,2,1);
            process(*n,b.block(1),p);
            for(int channel=0;channel<2;++channel) {
                double valueExpected=wet==0 ? in[channel][0] : (1-wet)*in[channel][0]+wet*expected[channel][0];
                maximum=std::max(maximum,std::abs(valueExpected-b.out[channel][0]));near(b.out[channel][0],valueExpected,2e-9,"5ms coefficient/mix oracle with retained history and interrupted ramp");
            }
            if(sample>=duration*11)for(int c=0;c<2;++c)near(b.out[c][0],b.in[c][0],0,"off exactly dry after ramp");
        }
    }
    std::printf("PASS independent 5ms interpolation oracle and interrupted ramps; max_abs_error %.17g\n",maximum);
}
void partitionsAndStress() {
    double peak=0,maxDelta=0;
    for(double rate:{8000.,44100.,48000.,192000.}) {
        auto p=params();auto full=namplivi::effects::createNamToneStack({rate,256,2},p);auto single=namplivi::effects::createNamToneStack({rate,256,2},p);Buffers b;double previous=0;
        for(int pass=0;pass<2048;++pass) {
            if(pass%3==0)p[namplivi::ToneBass]=pass%2 ? 0 : 10;
            if(pass%5==0)p[namplivi::ToneMiddle]=pass%2 ? 10 : 0;
            if(pass%7==0)p[namplivi::ToneTreble]=pass%2 ? 0 : 10;
            if(pass%11==0)p[namplivi::ToneEnabled]=1-p[namplivi::ToneEnabled];
            for(int i=0;i<256;++i) {b.in[0][i]=.02*std::sin((pass*256+i)*.079);b.in[1][i]=0;}
            process(*full,b.block(),p);
            for(int i=0;i<256;++i) {
                double result[2];const double* in[]{&b.in[0][i],&b.in[1][i]};double* out[]{&result[0],&result[1]};
                check(single->process({in,out,2,1},p),"one-frame partition accepted");
                near(result[0],b.out[0][i],0,"256/1 partitions bit identical");near(result[1],0,0,"no crosstalk from left to silent right");
                peak=std::max(peak,std::abs(result[0]));maxDelta=std::max(maxDelta,std::abs(result[0]-previous));previous=result[0];
                check(std::abs(result[0])<10,"bounded stress output");
            }
        }
        // Continued histories in off: after identical input/parameters, re-enable
        // returns to the continuously enabled processor without a reset transient.
        auto on=params(10,0,8),off=on;off[namplivi::ToneEnabled]=0;
        auto active=namplivi::effects::createNamToneStack({rate,256,2},on);auto bypass=namplivi::effects::createNamToneStack({rate,256,2},off);Buffers other;
        for(int pass=0;pass<32;++pass) {
            for(int i=0;i<256;++i)b.in[0][i]=.01*std::sin((pass*256+i)*.03);other.in=b.in;
            process(*active,b.block(),on);process(*bypass,other.block(),off);
            check(other.in==other.out,"disabled processing exactly dry");
        }
        for(int pass=0;pass<8;++pass) {other.in=b.in;process(*active,b.block(),on);process(*bypass,other.block(),on);}
        check(b.out==other.out,"off histories advanced, reenabled output bit identical");
        // In-place operation, including tails in a previously silent input block.
        auto inplace=namplivi::effects::createNamToneStack({rate,256,2},on);auto separate=namplivi::effects::createNamToneStack({rate,256,2},on);
        other.in=b.in;process(*separate,b.block(),on);double* out[]{other.in[0].data(),other.in[1].data()};auto block=other.block();block.output=out;
        process(*inplace,block,on);check(b.out==other.in,"in-place result bit identical");
    }
    std::printf("PASS 2097152 stereo frames across four rates, rapid settings, histories/off/in-place, partitions exact; peak %.17g max_adjacent %.17g\n",peak,maxDelta);
}
void edgeDynamics() {
    double peak=0,tail=0;
    for(double rate:{8000.,11025.,16000.,22050.,44100.,48000.,88200.,96000.,192000.}) {
        auto p=params();auto n=namplivi::effects::createNamToneStack({rate,256,2},p);Buffers b;
        process(*n,b.block(),p);for(auto& channel:b.out)for(double value:channel)near(value,0,0,"fresh silence exactly zero");
        for(int i=0;i<32768;++i) {
            // Targets change every sample, including either side of the mid-Q
            // branch. These updates are intentionally faster than a UI gesture.
            p=params(i%2?0:10,i%3==0?4.999999999:i%3==1?5.000000001:10,i%5?0:10,i%11?1:0);
            b.in[0][0]=.01*std::sin(i*.119);b.in[1][0]=-.017*std::cos(i*.057);
            process(*n,b.block(1),p);
            for(auto& channel:b.out){peak=std::max(peak,std::abs(channel[0]));check(std::abs(channel[0])<10,"per-sample extreme targets bounded");}
        }
        p=params(10,0,10);b.in[0].fill(0);b.in[1].fill(0);
        for(int i=0;i<static_cast<int>(rate*2);i+=256)process(*n,b.block(),p);
        for(auto& channel:b.out)for(double value:channel){tail=std::max(tail,std::abs(value));check(std::abs(value)<1e-12,"retained filter tail decays after two seconds");}
        b.in[0].fill(std::numeric_limits<double>::max());b.out[0].fill(123);b.out[1].fill(123);
        auto extreme=namplivi::effects::createNamToneStack({rate,256,2},params(10,10,10));
        check(!extreme->process(b.block(),params(10,10,10)),"finite input producing overflow is rejected");
        for(auto& channel:b.out)for(double value:channel)near(value,123,0,"numerical fault preserves entire caller output");
    }
    std::printf("PASS 294912 stereo frames with per-sample targets, nine rates, mid-Q boundary, silence/tails and numerical-fault containment; peak %.17g tail_after_2s %.17g\n",peak,tail);
}
void benchmark(const char* rawPath) {
    constexpr const char* modes[]{"neutral","extreme-steady","off","rapid-targets"};
    struct Measurement {std::vector<double> times=std::vector<double>(20000);double guard=0;};
    std::array<Measurement,8> measurements;
    for(uint32_t channels:{1u,2u})for(int mode=0;mode<4;++mode) {
        auto p=mode==0 ? params() : params(10,0,10,mode==2?0:1);auto n=namplivi::effects::createNamToneStack({48000,128,channels},p);Buffers b;b.in[0].fill(.03);b.in[1].fill(-.01);
        for(int i=0;i<2000;++i)n->process(b.block(128,channels),p);
        auto& result=measurements[(channels-1)*4+mode];uint32_t iteration=0;
        for(auto& time:result.times) {
            if(mode==3) {p[namplivi::ToneBass]=iteration%2 ? 0 : 10;p[namplivi::ToneMiddle]=iteration%2 ? 10 : 0;p[namplivi::ToneTreble]=iteration%3 ? 2 : 9;++iteration;}
            auto start=std::chrono::steady_clock::now();bool ok=n->process(b.block(128,channels),p);auto end=std::chrono::steady_clock::now();
            check(ok,"benchmark finite");time=std::chrono::duration<double,std::micro>(end-start).count();result.guard+=b.out[0][127];
        }
    }
    // All timing is finished before file/console I/O. Keep the original call
    // order and full double precision; sort a copy only for the summaries.
    std::unique_ptr<std::FILE,decltype(&std::fclose)> raw(std::fopen(rawPath,"wx"),&std::fclose);
    check(raw!=nullptr,"new raw benchmark file opened (existing output refused)");
    std::fprintf(raw.get(),"channels,mode,iteration,duration_us\n");
    for(uint32_t channels:{1u,2u})for(int mode=0;mode<4;++mode) {
        const auto& result=measurements[(channels-1)*4+mode];
        for(size_t i=0;i<result.times.size();++i)std::fprintf(raw.get(),"%u,%s,%zu,%.17g\n",channels,modes[mode],i,result.times[i]);
        auto sorted=result.times;std::sort(sorted.begin(),sorted.end());
        std::printf("BENCH channels %u mode %s rate48000 frames128 calls20000 median_us %.8f p99_us %.8f max_us %.8f p99_budget_percent %.8f guard %.8f\n",channels,modes[mode],sorted[10000],sorted[19800],sorted.back(),sorted[19800]/(128.0/48000*1e6)*100,result.guard);
    }
    check(std::ferror(raw.get())==0,"raw benchmark write succeeded");
    check(std::fclose(raw.release())==0,"raw benchmark file closed successfully");
}
}
int main(int argc,char** argv) {
    try {
        if(argc==3&&std::string(argv[1])=="--benchmark"){benchmark(argv[2]);return 0;}
        if(argc!=1){std::fprintf(stderr,"Usage: tone_tests.exe [--benchmark NEW_DURATIONS_CSV]\n");return 2;}
        bounds();stationary();response();transitions();partitionsAndStress();edgeDynamics();
        std::printf("PASS tone stack %llu checks; no UI or device\n",static_cast<unsigned long long>(checks));return 0;
    }catch(const std::exception& error){std::fprintf(stderr,"FAIL after %llu checks: %s\n",static_cast<unsigned long long>(checks),error.what());return 1;}
}
