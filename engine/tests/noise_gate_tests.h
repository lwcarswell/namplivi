// The noise gate block through the engine: it opens above its threshold and closes below it, closes
// only 5 dB under where it opened, holds before closing, and closes no deeper than its range.
namespace noisegatetest {
constexpr double Rate=48000;
constexpr size_t Period=48; // A 1 kHz tone, inside the detector's band.
Json gate(double thresholdDb,double holdMs=20,double rangeDb=80,double releaseMs=50) {
    return {{"id","gate"},{"kind",0},{"processor",5},{"bypassed",false},{"parameters",{
        {"gate.threshold.db",thresholdDb},{"gate.hold.ms",holdMs},{"gate.range.db",rangeDb},{"gate.release.ms",releaseMs}}}};
}
// A 1 kHz tone whose amplitude is each segment's, for that segment's number of seconds.
std::vector<float> tone(const std::vector<std::pair<double,double>>& segments) {
    std::vector<float> signal;
    for(const auto& [amplitude,seconds]:segments)
        for(size_t i=0,n=static_cast<size_t>(seconds*Rate);i<n;++i)
            signal.push_back(static_cast<float>(amplitude*std::sin(2*3.14159265358979323846*double(signal.size()%Period)/double(Period))));
    return signal;
}
std::vector<float> through(const Json& block,const std::vector<float>& input) {
    Handle e;ok(namplivi_offline(e.h,Rate,128));load(e.h,Json::array({block}),1);ok(namplivi_mute(e.h,0));
    // The engine's block adapter delays by one block: one more block of silence brings the end out.
    auto padded=input;padded.resize(input.size()+128,0);
    auto output=render(e.h,padded);output.erase(output.begin(),output.begin()+128);
    check(poll(e.h).faults==0 && poll(e.h).rtAllocations==0,"the gate renders without fault or allocation");
    return output;
}
double rms(const std::vector<float>& v,double from,double to) {
    double sum=0;const auto a=static_cast<size_t>(from*Rate),b=static_cast<size_t>(to*Rate);
    for(size_t i=a;i<b;++i)sum+=double(v[i])*v[i];return std::sqrt(sum/double(b-a));
}
// The gain, in dB, from `input` to `output` over [from, to) seconds.
double gainDb(const std::vector<float>& input,const std::vector<float>& output,double from,double to) {
    return 20*std::log10(rms(output,from,to)/rms(input,from,to));
}
void opensAndCloses() {
    std::cout<<"TEST the noise gate passes a tone above its threshold and silences one below it\n";
    // Threshold -40 dB: -20 dB is far above it, -60 dB far below.
    const auto input=tone({{.1,1},{.001,1},{.1,1}});
    const auto output=through(gate(-40),input);
    const double open=gainDb(input,output,.5,1),closed=gainDb(input,output,1.5,2),reopened=gainDb(input,output,2.5,3);
    std::cout<<"GATE open="<<open<<" closed="<<closed<<" reopened="<<reopened<<" dB\n";
    check(std::abs(open)<.01 && std::abs(reopened)<.01,"above the threshold the tone passes unchanged");
    check(closed< -50,"below the threshold the tone is silenced");
    // A tone that starts below the threshold is never let through.
    const auto quiet=tone({{.001,1}});
    check(gainDb(quiet,through(gate(-40),quiet),.5,1)< -50,"a gate that never opened stays closed");
}
void hysteresis() {
    std::cout<<"TEST the noise gate closes only 5 dB under the threshold that opened it\n";
    // -42.5 dB sits between the threshold, -40 dB, and the closing level, -45 dB.
    constexpr double between=.0075;
    const auto fromOpen=tone({{.02,1},{between,1}});
    const double kept=gainDb(fromOpen,through(gate(-40),fromOpen),1.5,2);
    const auto fromClosed=tone({{between,2}});
    const double shut=gainDb(fromClosed,through(gate(-40),fromClosed),1.5,2);
    std::cout<<"GATE between thresholds: after an open gate="<<kept<<" dB, after a closed gate="<<shut<<" dB\n";
    check(std::abs(kept)<.01,"between the two levels an open gate stays open");
    check(shut< -3,"between the two levels a closed gate stays closed");
    const auto under=tone({{.02,1},{.004,1}});
    check(gainDb(under,through(gate(-40),under),1.5,2)< -3,"under the closing level the open gate closes");
}
// Seconds from `start` until a period of the output first falls under half its input.
double closingTime(const std::vector<float>& input,const std::vector<float>& output,double start) {
    for(size_t at=static_cast<size_t>(start*Rate);at+Period<=input.size();at+=Period) {
        float in=0,out=0;
        for(size_t i=at;i<at+Period;++i) {in=std::max(in,std::abs(input[i]));out=std::max(out,std::abs(output[i]));}
        if(out<in/2)return double(at)/Rate-start;
    }
    throw std::runtime_error("the gate never closed");
}
void hold() {
    std::cout<<"TEST the noise gate holds open for its hold time before closing\n";
    // A loud note, then a quiet tail under the closing level: the tail is heard for as long as the
    // detector takes to fall, plus the hold. The shortest release makes the closing itself quick.
    const auto input=tone({{.1,.5},{.001,1}});
    const double shortest=closingTime(input,through(gate(-40,0,80,5),input),.5);
    const double longest=closingTime(input,through(gate(-40,200,80,5),input),.5);
    std::cout<<"GATE closing after hold 0 ms="<<shortest*1000<<" ms, after hold 200 ms="<<longest*1000<<" ms\n";
    // Within two periods of the tone, the step of the measure.
    check(std::abs(longest-shortest-.2)<=2*double(Period)/Rate,"the hold delays the closing by the hold time");
}
void range() {
    std::cout<<"TEST the closed noise gate attenuates by its range, no more\n";
    // At -60 dB under a -40 dB threshold, the expander alone would attenuate by about 60 dB.
    const auto input=tone({{.001,1}});
    for(double rangeDb:{20.,40.}) {
        const double closed=gainDb(input,through(gate(-40,20,rangeDb),input),.5,1);
        std::cout<<"GATE range "<<rangeDb<<" dB: closed gain="<<closed<<" dB\n";
        check(std::abs(closed+rangeDb)<.1,"the closed gate attenuates by its range");
    }
}
void settings() {
    std::cout<<"TEST the noise gate's four settings, their defaults and their limits\n";
    const auto input=tone({{.0002,1}});
    // Defaults: -80 dB threshold, so a -74 dB tone passes; the plan may omit every setting.
    Json plain={{"id","gate"},{"kind",0},{"processor",5},{"bypassed",false}};
    check(std::abs(gainDb(input,through(plain,input),.5,1))<.01,"by default the gate opens at -80 dB");
    const std::array<const char*,4> keys{"gate.threshold.db","gate.release.ms","gate.hold.ms","gate.range.db"};
    const std::array<double,4> minimum{-100,5,0,20},maximum{0,500,200,80};
    Handle e;ok(namplivi_offline(e.h,Rate,128));uint64_t revision=10;
    for(size_t i=0;i<keys.size();++i) {
        for(double edge:{minimum[i],maximum[i]}) {
            auto block=plain;block["parameters"]={{keys[i],edge}};load(e.h,Json::array({block}),++revision);
        }
        for(double bad:{minimum[i]-.001,maximum[i]+.001}) {
            auto block=plain;block["parameters"]={{keys[i],bad}};ok(namplivi_cancel(e.h,++revision));
            check(submit(e.h,Json::array({block}),revision)==NAMPLIVI_ERROR,"a setting out of its limits is refused");
        }
    }
    auto unknown=plain;unknown["parameters"]={{"gate.ratio",1}};ok(namplivi_cancel(e.h,++revision));
    check(submit(e.h,Json::array({unknown}),revision)==NAMPLIVI_ERROR,"an unknown setting is refused");
    check((namplivi_features()&NAMPLIVI_FEATURE_NOISE_GATE)!=0,"the engine says it plays the noise gate");
}
}
void noiseGateTests() {
    noisegatetest::opensAndCloses();noisegatetest::hysteresis();noisegatetest::hold();
    noisegatetest::range();noisegatetest::settings();
    std::cout<<"PASS noise gate: opening, closing, hysteresis, hold, range and settings\n";
}
