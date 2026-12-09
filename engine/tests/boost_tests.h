// The Boost block: Clean is the plain gain it always was; Treble cuts the lows, Mid raises the
// mids over lows and highs, both with a light saturation that never goes past full scale.
#include "boost_node.h"
namespace boosttest {
constexpr double Rate=48000;
constexpr double Pi=3.14159265358979323846;
Json boost(double gainDb,int type) {
    return {{"id","boost"},{"kind",0},{"processor",1},{"bypassed",false},{"parameters",{{"gain.db",gainDb},{"boost.type",type}}}};
}
std::vector<float> sine(double hertz,double amplitude,double seconds) {
    std::vector<float> signal(static_cast<size_t>(seconds*Rate));
    for(size_t i=0;i<signal.size();++i)signal[i]=static_cast<float>(amplitude*std::sin(2*Pi*hertz*double(i)/Rate));
    return signal;
}
std::vector<float> through(const Json& block,const std::vector<float>& input) {
    Handle e;ok(namplivi_offline(e.h,Rate,128));load(e.h,Json::array({block}),1);ok(namplivi_mute(e.h,0));
    auto output=render(e.h,input);
    check(poll(e.h).faults==0 && poll(e.h).rtAllocations==0,"the boost renders without fault or allocation");
    return output;
}
// The RMS level of the last 0.2 s, a whole number of periods of each tested frequency.
double rms(const std::vector<float>& v) {
    double sum=0;const size_t from=v.size()-static_cast<size_t>(.2*Rate);
    for(size_t i=from;i<v.size();++i)sum+=double(v[i])*double(v[i]);
    return std::sqrt(sum/double(v.size()-from));
}
// The settled level of a sine at `hertz` through the block, in dB against the input, far under
// the saturation.
double response(int type,double hertz) {
    const auto input=sine(hertz,.001,.5);
    return 20*std::log10(rms(through(boost(0,type),input))/rms(input));
}
void cleanIsThePlainGain() {
    std::cout<<"TEST Clean plays exactly what the gain block played\n";
    const namplivi::PrepareSpec spec{Rate,128,2};
    namplivi::NodeParameters values{};values[namplivi::GainDb]=-3;
    namplivi::GainNode gain(spec,-3);namplivi::BoostNode boost(spec,values);
    std::vector<double> left(128),right(128),gainLeft(128),gainRight(128),boostLeft(128),boostRight(128);
    uint32_t noise=12345;
    for(int block=0;block<40;++block) {
        for(size_t i=0;i<128;++i) {
            noise=noise*1664525u+1013904223u;left[i]=double(noise)/4294967296.-.5;
            noise=noise*1664525u+1013904223u;right[i]=double(noise)/4294967296.-.5;
        }
        // A new gain every few blocks, some while the previous ramp is still running.
        if(block%3==1)values[namplivi::GainDb]=block%2 ? 12.5 : -20;
        const double* input[]{left.data(),right.data()};
        double* gained[]{gainLeft.data(),gainRight.data()};double* boosted[]{boostLeft.data(),boostRight.data()};
        check(gain.process({input,gained,2,128},values) && boost.process({input,boosted,2,128},values),"both render");
        for(size_t i=0;i<128;++i)check(gainLeft[i]==boostLeft[i] && gainRight[i]==boostRight[i],"Clean is sample for sample the gain");
    }
}
void frequencyResponses() {
    std::cout<<"TEST Treble cuts the lows; Mid raises the mids over the lows and the highs\n";
    const std::array<double,5> hertz{100,250,720,1600,5000};
    std::array<double,5> clean{},treble{},mid{};
    for(size_t i=0;i<hertz.size();++i) {
        clean[i]=response(0,hertz[i]);treble[i]=response(1,hertz[i]);mid[i]=response(2,hertz[i]);
        std::cout<<"BOOST "<<hertz[i]<<" Hz clean="<<clean[i]<<" treble="<<treble[i]<<" mid="<<mid[i]<<" dB\n";
        check(std::abs(clean[i])<.01,"Clean is flat");
    }
    check(treble[0]<-15 && treble[1]<-9,"Treble cuts 100 Hz by more than 15 dB, 250 Hz by more than 9");
    check(treble[4]>-.5,"Treble keeps 5 kHz");
    for(size_t i=1;i<hertz.size();++i)check(treble[i]>treble[i-1],"Treble rises with the frequency");
    check(std::abs(mid[2])<.5,"Mid keeps 720 Hz");
    check(mid[0]<mid[2]-6 && mid[4]<mid[2]-6,"Mid lowers 100 Hz and 5 kHz by more than 6 dB under 720 Hz");
    check(mid[0]>-12 && mid[4]>-12,"Mid lowers the lows and the highs, never removes them");
}
void saturation() {
    std::cout<<"TEST the saturation is light at a played level and never goes past full scale\n";
    for(int type:{1,2}) {
        // A 720 Hz sine ten times full scale boosted by 24 dB, straight into the block: the engine's
        // own output protection is not what bounds it.
        namplivi::NodeParameters values{};values[namplivi::BoostGainDb]=24;values[namplivi::BoostTypeIndex]=type;
        namplivi::BoostNode node({Rate,128,1},values);
        std::vector<double> in(128),out(128);double driven=0;
        for(size_t start=0;start<Rate/4;start+=128) {
            for(size_t i=0;i<128;++i)in[i]=10*std::sin(2*Pi*720*double(start+i)/Rate);
            const double* input[]{in.data()};double* output[]{out.data()};
            check(node.process({input,output,1,128},values),"the driven boost renders");
            for(double v:out)driven=std::max(driven,std::abs(v));
        }
        // A guitar at -18 dBFS raised by 10 dB at 5 kHz (Treble) or 720 Hz (Mid), where the filter
        // keeps it whole.
        const double hertz=type==1 ? 5000 : 720;
        const auto input=sine(hertz,.125892541179416721,.5);
        const double linear=rms(input)*std::pow(10.,(10+response(type,hertz))/20);
        const double loss=20*std::log10(rms(through(boost(10,type),input))/linear);
        std::cout<<"BOOST type="<<type<<" driven peak="<<driven<<" played saturation="<<loss<<" dB\n";
        check(driven<=1,"the output never exceeds full scale");
        check(driven>.9,"a driven boost comes close to full scale");
        check(loss<0 && loss>-1,"at a played level, the saturation takes off less than 1 dB");
    }
}
void typeChangeGlides() {
    std::cout<<"TEST a change of type glides over 5 ms\n";
    Handle e;ok(namplivi_offline(e.h,Rate,128));load(e.h,Json::array({boost(0,0)}),700);ok(namplivi_mute(e.h,0));
    render(e.h,std::vector<float>(1024,.2f));
    ok(parameters(e.h,Json::array({{{"id","boost"},{"parameters",{{"gain.db",0},{"boost.type",1}}}}}),700));
    // A constant input: Treble removes it entirely, the glide makes the fall gradual.
    const auto after=render(e.h,std::vector<float>(1024,.2f));
    double largest=0;for(size_t i=1;i<after.size();++i)largest=std::max(largest,double(std::abs(after[i]-after[i-1])));
    std::cout<<"BOOST largest step after the change="<<largest<<"\n";
    check(largest<.002,"no jump when the type changes");
    check(std::abs(after.back())<.01,"Treble removes a constant input");
}
void settings() {
    std::cout<<"TEST the boost's type: Clean 0, Treble 1, Mid 2, nothing else, and only on a boost\n";
    Handle e;ok(namplivi_offline(e.h,Rate,128));uint64_t revision=800;
    for(int type:{0,1,2})load(e.h,Json::array({boost(0,type)}),++revision);
    for(double bad:{-1.,.5,3.}) {
        auto block=boost(0,0);block["parameters"]["boost.type"]=bad;ok(namplivi_cancel(e.h,++revision));
        check(submit(e.h,Json::array({block}),revision)==NAMPLIVI_ERROR,"a type other than 0, 1 or 2 is refused");
    }
    Json nam={{"id","nam"},{"kind",0},{"processor",0},{"bypassed",true},{"parameters",{{"boost.type",1}}}};ok(namplivi_cancel(e.h,++revision));
    check(submit(e.h,Json::array({nam}),revision)==NAMPLIVI_ERROR,"a NAM block has no boost type");
}
}
void boostTests() {
    boosttest::cleanIsThePlainGain();boosttest::frequencyResponses();boosttest::saturation();
    boosttest::typeChangeGlides();boosttest::settings();
    std::cout<<"PASS boost: Clean as the gain, Treble and Mid responses, bounded saturation, type changes and settings\n";
}
