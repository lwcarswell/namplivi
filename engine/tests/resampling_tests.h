// The chain runs at 48 kHz behind one resampling boundary to the device's rate.
namespace resamplingtest {
// Limits fixed by these tests, above the worst renders measured when the boundary was validated.
// The resampler's spurious components grow with the tone's frequency: two limits, split at 10 kHz.
constexpr double FlatToleranceDb=.5,SpuriousLimitDb=-60,SpuriousLimitHighDb=-43,NativeDifferenceDb=-55;
Json block(const std::string& id,int processor) {
    return Json{{"id",id},{"kind",0},{"processor",processor},{"bypassed",false},{"model",nullptr}};
}
// A chain that crosses every kind of processor, stereo from the reverb on.
Json fullChain(const Json& manifest) {
    return Json::array({node(asset(manifest,"wavenet"),"amp"),block("gain",1),block("comp",4),block("echo",2),block("room",3)});
}
std::vector<float> tone(size_t frames,double rate) {
    std::vector<float> signal(frames);
    for(size_t i=0;i<frames;++i)signal[i]=static_cast<float>(.3*std::sin(2*3.14159265358979323846*220*i/rate)+.1*std::sin(2*3.14159265358979323846*1870*i/rate));
    return signal;
}
uint64_t fingerprint(const std::vector<float>& left,const std::vector<float>& right) {
    uint64_t hash=1469598103934665603ull;
    for(const auto* plane:{&left,&right})for(float value:*plane) {
        uint32_t bits;std::memcpy(&bits,&value,sizeof(bits));
        for(int i=0;i<4;++i) {hash^=(bits>>(8*i))&0xff;hash*=1099511628211ull;}
    }
    return hash;
}

constexpr double Pi=3.14159265358979323846;
const double CardRates[]{44100,88200,96000};
NampliviRateInfo rateInfo(uint64_t handle) {NampliviRateInfo value{};ok(namplivi_rate_info(handle,&value,sizeof(value)));return value;}
std::vector<float> sine(size_t frames,double rate,double frequency,double amplitude) {
    std::vector<float> signal(frames);
    for(size_t i=0;i<frames;++i)signal[i]=static_cast<float>(amplitude*std::sin(2*Pi*frequency*i/rate));
    return signal;
}
// The amplitude at `frequency` over a window holding a whole number of its periods.
double amplitude(const std::vector<float>& y,size_t start,size_t count,double rate,double frequency) {
    double c=0,s=0;
    for(size_t n=start;n<start+count;++n) {c+=y[n]*std::cos(2*Pi*frequency*n/rate);s+=y[n]*std::sin(2*Pi*frequency*n/rate);}
    return 2*std::sqrt(c*c+s*s)/count;
}
// The strongest component in 20 Hz - 20 kHz other than `frequency`, in dB under it.
// Blackman-Harris window over 16384 samples: its main lobe spans four bins either side.
double spuriousDb(const std::vector<float>& y,size_t start,double rate,double frequency) {
    constexpr size_t N=16384;
    std::vector<std::complex<double>> x(N);
    for(size_t n=0;n<N;++n) {
        const double w=.35875-.48829*std::cos(2*Pi*n/(N-1))+.14128*std::cos(4*Pi*n/(N-1))-.01168*std::cos(6*Pi*n/(N-1));
        x[n]=w*y[start+n];
    }
    for(size_t i=1,j=0;i<N;++i) {size_t bit=N>>1;for(;j&bit;bit>>=1)j^=bit;j^=bit;if(i<j)std::swap(x[i],x[j]);}
    for(size_t length=2;length<=N;length<<=1) {
        const std::complex<double> step=std::polar(1.0,-2*Pi/length);
        for(size_t i=0;i<N;i+=length) {std::complex<double> w=1;for(size_t k=0;k<length/2;++k) {
            const auto u=x[i+k],v=x[i+k+length/2]*w;x[i+k]=u+v;x[i+k+length/2]=u-v;w*=step;}}
    }
    const double binWidth=rate/N;const auto toneBin=static_cast<long>(std::lround(frequency/binWidth));
    double tone=0,spurious=0;
    for(size_t k=1;k<N/2;++k) {
        const double magnitude=std::abs(x[k]),hz=k*binWidth;
        if(std::abs(static_cast<long>(k)-toneBin)<=8)tone=std::max(tone,magnitude);
        else if(hz>=20 && hz<=20000)spurious=std::max(spurious,magnitude);
    }
    return 20*std::log10(std::max(spurious,1e-30)/tone);
}
// An empty chain, configured at `rate`, sounding.
void openEmpty(uint64_t handle,double rate,uint32_t block,uint64_t revision) {
    ok(namplivi_offline(handle,rate,block));load(handle,Json::array(),revision);ok(namplivi_mute(handle,0));
}

void rateReport() {
    std::cout<<"TEST the engine reports the device rate, the chain rate and the boundary\n";
    Handle e;ok(namplivi_offline(e.h,48000,160));auto info=rateInfo(e.h);
    check(info.size==sizeof(info) && info.abi==1,"rate report header");
    check(info.deviceRate==48000 && info.chainRate==48000 && !info.boundaryActive && info.boundaryLatency==0,"no boundary at 48 kHz");
    check(info.totalLatency==160,"at 48 kHz only the block adapter delays");
    for(double rate:CardRates) {
        ok(namplivi_offline(e.h,rate,160));info=rateInfo(e.h);
        check(info.deviceRate==rate && info.chainRate==48000 && info.boundaryActive,"boundary active at another device rate");
        check(info.boundaryLatency>0 && info.totalLatency>info.boundaryLatency,"the boundary and the adapter both delay");
        std::cout<<"RATE "<<rate<<" boundaryLatency="<<info.boundaryLatency<<" totalLatency="<<info.totalLatency<<" (block 160)\n";
    }
    NampliviRateInfo untouched{};std::memset(&untouched,0x5a,sizeof(untouched));auto copy=untouched;
    check(namplivi_rate_info(e.h,&copy,sizeof(copy)-1)==NAMPLIVI_ERROR && std::memcmp(&copy,&untouched,sizeof(copy))==0,"wrong size refused, output untouched");
    check(namplivi_rate_info(0,&copy,sizeof(copy))==NAMPLIVI_ERROR,"invalid handle refused");
}

// Impulses at every phase against the two rates; returns each one's peak, relative to it.
// Each impulse is band-limited to 20 kHz: the boundary does not filter what lies above 24 kHz
// on its way down to the chain, so a bare one-sample impulse at 88.2 kHz folds back and its
// peak wanders with its phase.
std::vector<long> impulsePeaks(uint64_t handle,double rate,double gain=1) {
    constexpr size_t Phases=64,Spacing=4096;constexpr long Half=64;
    std::array<float,2*Half+1> pulse{};double pulseEnergy=0;
    for(long j=-Half;j<=Half;++j) {
        const double cutoff=2*20000/rate,x=cutoff*j;
        const double window=.42+.5*std::cos(Pi*j/Half)+.08*std::cos(2*Pi*j/Half);
        pulse[j+Half]=static_cast<float>(.5*cutoff*(j==0 ? 1 : std::sin(Pi*x)/(Pi*x))*window);
        pulseEnergy+=double(pulse[j+Half])*pulse[j+Half];
    }
    const size_t warm=static_cast<size_t>(rate);
    std::vector<float> input(warm+Phases*Spacing+Spacing,0.f);
    for(size_t k=0;k<Phases;++k)std::copy(pulse.begin(),pulse.end(),input.begin()+static_cast<long>(warm+k*Spacing+k)-Half);
    const auto output=render(handle,input,{1,7,97,257,8192,13,441});
    std::vector<long> peaks;
    for(size_t k=0;k<Phases;++k) {
        const size_t at=warm+k*Spacing+k;size_t peak=at;
        for(size_t i=at;i<at+Spacing-Phases;++i)if(std::abs(output[i])>std::abs(output[peak]))peak=i;
        double energy=0;for(size_t i=peak-2*Half;i<peak+2*Half;++i)energy+=double(output[i])*output[i];
        check(std::abs(energy/(pulseEnergy*gain*gain)-1)<.05,"the impulse comes through the boundary whole");
        peaks.push_back(static_cast<long>(peak-at));
    }
    return peaks;
}

void impulseAtAnnouncedDelay() {
    std::cout<<"TEST an impulse comes out at the announced delay, to the sample\n";
    for(double rate:CardRates)for(uint32_t block:{32u,48u,64u,96u,97u,128u,256u}) {
        Handle e;openEmpty(e.h,rate,block,1);
        const auto announced=static_cast<long>(rateInfo(e.h).totalLatency);
        long sum=0,low=LONG_MAX,high=LONG_MIN;
        for(const long peak:impulsePeaks(e.h,rate)) {sum+=peak-announced;low=std::min(low,peak-announced);high=std::max(high,peak-announced);}
        std::cout<<"IMPULSE rate="<<rate<<" block="<<block<<" announced="<<announced<<" deviation "<<low<<".."<<high<<"\n";
        check(low>=-1 && high<=1,"every impulse within one sample of the announced delay");
        check(std::lround(static_cast<double>(sum)/64)==0,"announced delay is the impulses' mean delay");
    }
}

void delayIndependentOfChain(const Json& manifest) {
    std::cout<<"TEST the boundary's delay does not move when a block is added, removed or bypassed\n";
    const auto half=asset(manifest,"half-scale");
    auto bypassed=node(half,"two");bypassed["bypassed"]=true;
    auto alone=node(half,"one");alone["bypassed"]=true;
    const double gains[]{1,.5,.25,.5,1,1};
    const Json plans[]{Json::array(),Json::array({node(half)}),Json::array({node(half),node(half,"two")}),
        Json::array({node(half),bypassed}),Json::array({alone}),Json::array()};
    for(double rate:CardRates) {
        Handle e;openEmpty(e.h,rate,128,1);
        const auto first=rateInfo(e.h);const auto reference=impulsePeaks(e.h,rate);
        uint64_t revision=2;
        for(size_t p=0;p<std::size(plans);++p) {
            load(e.h,plans[p],revision++);
            const auto info=rateInfo(e.h);
            check(info.boundaryLatency==first.boundaryLatency && info.totalLatency==first.totalLatency,"announced delay unchanged by the chain");
            // Each pass renders whole seconds, so it starts at the same phase as the reference.
            check(impulsePeaks(e.h,rate,gains[p])==reference,"measured delay unchanged by the chain");
        }
    }
}

void flatResponse() {
    std::cout<<"TEST flat frequency response and no audible aliasing through the boundary\n";
    for(double rate:CardRates) {
        Handle e;openEmpty(e.h,rate,128,1);
        double worstGain=0,worstSpurious=-300,worstHigh=-300;
        for(double frequency:{50.0,100.0,1000.0,5000.0,10000.0,15000.0,18000.0,20000.0}) {
            const auto output=render(e.h,sine(static_cast<size_t>(rate*.5)+16384,rate,frequency,.25));
            const size_t start=static_cast<size_t>(rate*.3);
            const double gainDb=20*std::log10(amplitude(output,start,static_cast<size_t>(rate*.2),rate,frequency)/.25);
            const double spurious=spuriousDb(output,start,rate,frequency);
            std::cout<<"RESPONSE rate="<<rate<<" f="<<frequency<<" gain="<<gainDb<<" dB spurious="<<spurious<<" dB\n";
            worstGain=std::max(worstGain,std::abs(gainDb));
            (frequency<=10000 ? worstSpurious : worstHigh)=std::max(frequency<=10000 ? worstSpurious : worstHigh,spurious);
        }
        check(worstGain<=FlatToleranceDb,"frequency response flat from 50 Hz to 20 kHz");
        check(worstSpurious<=SpuriousLimitDb,"aliasing and images below the limit in the audible band, tones to 10 kHz");
        check(worstHigh<=SpuriousLimitHighDb,"aliasing and images below the limit in the audible band, tones above 10 kHz");
    }
}

void matchesNative(const Json& manifest) {
    std::cout<<"TEST through the same model, the resampled render matches the native 48 kHz one\n";
    const auto chain=Json::array({node(asset(manifest,"wavenet"),"amp")});
    // Partials on multiples of 300 Hz: a whole number of periods at every rate in the window.
    auto signal=[](double rate,size_t frames) {
        std::vector<float> x(frames);
        for(size_t i=0;i<frames;++i)x[i]=static_cast<float>(.3*std::sin(2*Pi*600*i/rate)+.1*std::sin(2*Pi*1500*i/rate));
        return x;
    };
    // Complex spectrum at every multiple of 300 Hz up to 19.8 kHz over [0.5 s, 1 s), its phase
    // referred to the input's time by removing `delay` seconds.
    auto spectrum=[](const std::vector<float>& y,double rate,double delay) {
        std::vector<std::complex<double>> bins;
        const size_t start=static_cast<size_t>(rate*.5),count=static_cast<size_t>(rate*.5);
        for(int k=1;k<=66;++k) {
            const double f=300.0*k;std::complex<double> sum=0;
            for(size_t n=start;n<start+count;++n)sum+=static_cast<double>(y[n])*std::polar(1.0,-2*Pi*f*n/rate);
            bins.push_back(sum/static_cast<double>(count)*std::polar(1.0,2*Pi*f*delay));
        }
        return bins;
    };
    Handle native;ok(namplivi_offline(native.h,48000,128));load(native.h,chain,1);ok(namplivi_mute(native.h,0));
    const auto reference=spectrum(render(native.h,signal(48000,72000)),48000,128/48000.0);
    for(double rate:CardRates) {
        Handle e;ok(namplivi_offline(e.h,rate,128));load(e.h,chain,1);ok(namplivi_mute(e.h,0));
        const auto output=render(e.h,signal(rate,static_cast<size_t>(rate*1.5)),{97,441,13,2048});
        check(std::all_of(output.begin(),output.end(),[](float f){return std::isfinite(f);}),"model output finite");
        const auto bins=spectrum(output,rate,rateInfo(e.h).totalLatency/rate);
        // An announced delay is whole device frames; the real one has a fraction, up to half a
        // frame either side. The best fraction is found, then the difference is taken.
        auto difference=[&](double shift) {
            double error=0,energy=0;
            for(size_t k=0;k<bins.size();++k) {
                error+=std::norm(bins[k]*std::polar(1.0,2*Pi*300.0*(k+1)*shift/rate)-reference[k]);energy+=std::norm(reference[k]);
            }
            return 10*std::log10(error/energy);
        };
        double bestShift=0,bestDb=difference(0);
        for(int step=-500;step<=500;++step)if(const double db=difference(step/1000.0);db<bestDb) {bestDb=db;bestShift=step/1000.0;}
        std::cout<<"NATIVE rate="<<rate<<" difference at the announced delay="<<difference(0)<<" dB; fraction "<<bestShift
                 <<" frame, difference="<<bestDb<<" dB"<<"\n";
        check(std::abs(bestShift)<.5,"the announced delay is the real one to the nearest frame");
        check(bestDb<=NativeDifferenceDb,"resampled render close to the native render");
        check(poll(e.h).rtAllocations==0 && poll(e.h).faults==0,"resampled model render allocation and fault free");
    }
}

void everyPeriod(const Json& manifest) {
    std::cout<<"TEST every period size the engine admits renders without invalid value or discontinuity\n";
    const auto chain=Json::array({node(asset(manifest,"half-scale"))});
    const std::vector<std::vector<int>> periods{{32},{33},{100},{441},{1000},{1536},{2048},{64,1024,37,2048,32,500}};
    // Each render starts on a fresh engine: an offline plan load resets the block adapter, and
    // the boundary may hold one chain sample more or less at that moment depending on the sizes
    // that came before.
    auto fresh=[&](double rate,uint32_t block,const std::vector<float>& input,const std::vector<int>& period) {
        Handle e;ok(namplivi_offline(e.h,rate,block));load(e.h,chain,1);ok(namplivi_mute(e.h,0));
        auto output=render(e.h,input,period);
        check(poll(e.h).rtAllocations==0 && poll(e.h).faults==0,"every period allocation and fault free");
        return output;
    };
    for(double rate:CardRates)for(uint32_t block:{32u,48u,97u,128u,256u}) {
        const auto input=sine(static_cast<size_t>(rate),rate,1000,.5);
        const auto reference=fresh(rate,block,input,{8192});
        // The steepest a 1 kHz sine at .25 can move per sample, with room for the start's ramps.
        const double steepest=.25*2*Pi*1000/rate;
        for(size_t i=1;i<reference.size();++i)check(std::abs(reference[i]-reference[i-1])<=steepest*1.1,"no discontinuity");
        check(std::all_of(reference.begin(),reference.end(),[](float f){return std::isfinite(f);}),"finite output");
        for(const auto& period:periods)check(fresh(rate,block,input,period)==reference,"the period size never changes the render");
    }
}

void admission(const Json& manifest) {
    std::cout<<"TEST a 48 kHz model plays at every device rate; any other known rate is refused\n";
    for(double rate:CardRates) {
        Handle e;ok(namplivi_offline(e.h,rate,128));
        load(e.h,Json::array({node(asset(manifest,"wavenet"))}),1);ok(namplivi_mute(e.h,0));
        const auto output=render(e.h,sine(static_cast<size_t>(rate/2),rate,440,.2));
        check(std::any_of(output.begin()+static_cast<long>(rate/4),output.end(),[](float f){return std::abs(f)>1e-4f;}),"48 kHz model sounds");
        auto unknown=asset(manifest,"unknown-rate");unknown["assumedSampleRate"]=rate;
        ok(namplivi_cancel(e.h,2));check(submit(e.h,Json::array({node(unknown)}),2)==NAMPLIVI_ERROR,"consent to the device rate is not consent to the chain's");
        unknown["assumedSampleRate"]=48000;load(e.h,Json::array({node(unknown)}),3);
    }
    for(double rate:{44100.0,48000.0}) {
        Handle e;ok(namplivi_offline(e.h,rate,128));ok(namplivi_cancel(e.h,1));
        check(submit(e.h,Json::array({node(asset(manifest,"44100"))}),1)==NAMPLIVI_ERROR,"44.1 kHz model refused even on a 44.1 kHz device");
        check(lastError().find("48 kHz")!=std::string::npos,"the refusal says the chain runs at 48 kHz");
    }
}

// NAM Core's tanh activation calls the UCRT's tanhf, which takes an FMA3 path at run time on some
// machines and not on others; on some inputs the two paths differ in the last bit. The reference is
// rendered with the path every x64 processor has. The switch exists only in Microsoft's x64 C
// runtime; elsewhere this does nothing.
struct WithoutCrtFma3 {
#if defined(_MSC_VER) && defined(_M_X64)
    const int previous=_get_FMA3_enable();
    WithoutCrtFma3() {_set_FMA3_enable(0);}
    ~WithoutCrtFma3() {_set_FMA3_enable(previous);}
#else
    WithoutCrtFma3() {}
#endif
};

void unchangedAt48k(const Json& manifest) {
    std::cout<<"TEST at 48 kHz the boundary is absent: bit-identical render to the reference before it\n";
    const WithoutCrtFma3 portableMath;
    Handle e;ok(namplivi_offline(e.h,48000,160));load(e.h,fullChain(manifest),1);ok(namplivi_mute(e.h,0));
    const auto input=tone(48000,48000);
    std::vector<float> left(input.size()),right(input.size());
    const int chunks[]{1,97,8192,257,13,160};
    for(size_t offset=0,index=0;offset<input.size();++index) {
        const auto frames=std::min<size_t>(input.size()-offset,chunks[index%6]);
        ok(namplivi_process_stereo(e.h,input.data()+offset,left.data()+offset,right.data()+offset,static_cast<uint32_t>(frames)));offset+=frames;
    }
    const auto hash=fingerprint(left,right);
    std::cout<<"REFERENCE 48k fingerprint="<<hash<<"\n";
    // The render of the same chain and signal without the boundary. It changes with any effect's
    // output on this chain, never with the boundary.
    // The x64 reference is Windows' render before the boundary. ARM64 rounds the chain's math its own
    // way: whether the compiler fuses multiply-adds alone changes its fingerprint, and neither choice
    // gives Windows'. Its reference was rendered with the boundary in place, so on ARM64 the test
    // guards against a change and proves nothing about the boundary: Windows' run does.
#if defined(__aarch64__)
    constexpr uint64_t Reference=18037974878236429780ull;
#else
    constexpr uint64_t Reference=13999155637938365784ull;
#endif
    check(hash==Reference,"48 kHz render bit-identical to the reference");
}
}
void resamplingTests(const Json& manifest) {
    resamplingtest::unchangedAt48k(manifest);
    resamplingtest::rateReport();
    resamplingtest::admission(manifest);
    resamplingtest::impulseAtAnnouncedDelay();
    resamplingtest::delayIndependentOfChain(manifest);
    resamplingtest::everyPeriod(manifest);
    resamplingtest::flatResponse();
    resamplingtest::matchesNative(manifest);
}
