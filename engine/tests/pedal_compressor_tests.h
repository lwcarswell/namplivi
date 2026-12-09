// The pedal compressor block through the engine: Sustain holds a fading note longer without raising
// its level, Slow attack lets the start of a note through before the compression, and its settings.
namespace pedalcompressortest {
constexpr double Rate=48000;
constexpr size_t Period=48; // A 1 kHz tone.
constexpr double ReferencePeak=.125892541179416721; // -18 dBFS, a guitar played at the usual level.
Json pedal(double sustain,int attack=0,double mix=100,double level=0) {
    return {{"id","pedal"},{"kind",0},{"processor",6},{"bypassed",false},{"parameters",{
        {"pedal.compressor.sustain",sustain},{"pedal.compressor.attack",attack},
        {"pedal.compressor.mix.percent",mix},{"pedal.compressor.level.db",level}}}};
}
double sample(size_t i,double amplitude) {
    return amplitude*std::sin(2*3.14159265358979323846*double(i%Period)/double(Period));
}
// A plucked note: it starts at the reference peak and fades by 20 dB a second.
std::vector<float> fadingNote(double seconds) {
    std::vector<float> signal(static_cast<size_t>(seconds*Rate));
    for(size_t i=0;i<signal.size();++i)signal[i]=static_cast<float>(sample(i,ReferencePeak*std::pow(10.,-double(i)/Rate)));
    return signal;
}
// `silence` seconds of nothing, then a steady tone at the reference peak for `seconds`.
std::vector<float> burst(double silence,double seconds) {
    std::vector<float> signal(static_cast<size_t>((silence+seconds)*Rate),0.f);
    for(size_t i=static_cast<size_t>(silence*Rate),n=0;i<signal.size();++i,++n)signal[i]=static_cast<float>(sample(n,ReferencePeak));
    return signal;
}
std::vector<float> through(const Json& block,const std::vector<float>& input) {
    Handle e;ok(namplivi_offline(e.h,Rate,128));load(e.h,Json::array({block}),1);ok(namplivi_mute(e.h,0));
    // The engine's block adapter delays by one block: one more block of silence brings the end out.
    auto padded=input;padded.resize(input.size()+128,0);
    auto output=render(e.h,padded);output.erase(output.begin(),output.begin()+128);
    check(poll(e.h).faults==0 && poll(e.h).rtAllocations==0,"the pedal renders without fault or allocation");
    return output;
}
double peakDb(const std::vector<float>& v,double from,double to) {
    float peak=0;
    for(size_t i=static_cast<size_t>(from*Rate);i<static_cast<size_t>(to*Rate);++i)peak=std::max(peak,std::abs(v[i]));
    return 20*std::log10(double(peak));
}
// Seconds after `start` until a period of the output peaks 20 dB under its peak at `start`.
double holdingTime(const std::vector<float>& output,double start) {
    const double first=peakDb(output,start,start+double(Period)/Rate);
    for(size_t at=static_cast<size_t>(start*Rate);at+Period<=output.size();at+=Period)
        if(peakDb(output,double(at)/Rate,double(at+Period)/Rate)<first-20)return double(at)/Rate-start;
    throw std::runtime_error("the note never faded");
}
void sustain() {
    std::cout<<"TEST raising Sustain holds a fading note longer without raising its level\n";
    const auto note=fadingNote(4);
    double previous=0;
    for(double sustain:{0.,5.,10.}) {
        const auto output=through(pedal(sustain),note);
        // The note's start once the detector has settled, against the input's start.
        const double level=peakDb(output,.05,.1)-peakDb(note,.05,.1);
        const double held=holdingTime(output,.05);
        std::cout<<"PEDAL sustain="<<sustain<<" level="<<level<<" dB held="<<held<<" s\n";
        check(std::abs(level)<2,"Sustain keeps the level of the note's start within 2 dB");
        check(held>previous+.2,"each step of Sustain holds the note longer");
        previous=held;
    }
    // Without compression the note fades by 20 dB in one second; Sustain 10 at least doubles it.
    check(previous>2,"Sustain 10 holds the note more than twice as long as the bare note");
}
// The peak from 2 to 10 ms after the tone starts, over the settled peak, in dB.
double attackOvershoot(int attack) {
    const auto input=burst(.1,.5);
    const auto output=through(pedal(5,attack),input);
    return peakDb(output,.102,.11)-peakDb(output,.5,.6);
}
void attack() {
    std::cout<<"TEST Slow attack lets the start of a note through, Fast attack does not\n";
    const double fast=attackOvershoot(0),slow=attackOvershoot(1);
    std::cout<<"PEDAL attack overshoot fast="<<fast<<" dB slow="<<slow<<" dB\n";
    check(fast<1,"with Fast attack, the note's start is no louder than the held note");
    check(slow>3,"with Slow attack, the note's start comes out louder than the held note");
}
void mixAndLevel() {
    std::cout<<"TEST the pedal's mix and level\n";
    const auto input=burst(0,.5);
    const auto dry=through(pedal(10,0,0),input);
    double difference=0;
    // The engine fades a new plan in over its first 5 ms.
    for(size_t i=480;i<input.size();++i)difference=std::max(difference,double(std::abs(dry[i]-input[i])));
    std::cout<<"PEDAL mix 0: largest difference from the dry signal="<<difference<<"\n";
    check(difference<1e-6,"mix 0 is the dry signal");
    const double plain=peakDb(through(pedal(5),input),.3,.4),louder=peakDb(through(pedal(5,0,100,6),input),.3,.4);
    std::cout<<"PEDAL level 0 dB="<<plain<<" level 6 dB="<<louder<<"\n";
    check(std::abs(louder-plain-6)<.01,"the level raises the output by its decibels");
}
void settings() {
    std::cout<<"TEST the pedal's four settings, their defaults and their limits\n";
    Json plain={{"id","pedal"},{"kind",0},{"processor",6},{"bypassed",false}};
    const std::array<const char*,4> keys{"pedal.compressor.sustain","pedal.compressor.attack","pedal.compressor.mix.percent","pedal.compressor.level.db"};
    const std::array<double,4> minimum{0,0,0,-24},maximum{10,1,100,24};
    Handle e;ok(namplivi_offline(e.h,Rate,128));uint64_t revision=10;
    load(e.h,Json::array({plain}),++revision);
    for(size_t i=0;i<keys.size();++i) {
        for(double edge:{minimum[i],maximum[i]}) {
            auto block=plain;block["parameters"]={{keys[i],edge}};load(e.h,Json::array({block}),++revision);
        }
        for(double bad:{minimum[i]-.001,maximum[i]+.001}) {
            auto block=plain;block["parameters"]={{keys[i],bad}};ok(namplivi_cancel(e.h,++revision));
            check(submit(e.h,Json::array({block}),revision)==NAMPLIVI_ERROR,"a setting out of its limits is refused");
        }
    }
    auto between=plain;between["parameters"]={{"pedal.compressor.attack",.5}};ok(namplivi_cancel(e.h,++revision));
    check(submit(e.h,Json::array({between}),revision)==NAMPLIVI_ERROR,"an attack other than Fast or Slow is refused");
    auto unknown=plain;unknown["parameters"]={{"compressor.ratio",4}};ok(namplivi_cancel(e.h,++revision));
    check(submit(e.h,Json::array({unknown}),revision)==NAMPLIVI_ERROR,"an unknown setting is refused");
    check((namplivi_features()&NAMPLIVI_FEATURE_PEDAL_COMPRESSOR)!=0,"the engine says it plays the pedal compressor");
}
}
void pedalCompressorTests() {
    pedalcompressortest::sustain();pedalcompressortest::attack();
    pedalcompressortest::mixAndLevel();pedalcompressortest::settings();
    std::cout<<"PASS pedal compressor: sustain, attack, mix, level and settings\n";
}
