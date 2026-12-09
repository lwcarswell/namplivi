#include <numbers>
// The level of the reverb and the delay through the engine as their mix rises: the output's RMS
// over the dry guitar's, at the default settings of each effect.
namespace mixleveltest {
// Plucked strings (Karplus-Strong), one note every half second, damped after a quarter second:
// attacks, decays and silences, as a guitar played note by note.
std::vector<float> pluckedGuitar(double rate,double seconds) {
    constexpr double pitches[]{82.41,110,146.83,196,246.94,329.63};
    std::vector<float> signal(static_cast<size_t>(rate*seconds));uint32_t noise=2024;
    const size_t period=static_cast<size_t>(rate/2),held=period/2;
    for(size_t start=0,note=0;start<signal.size();start+=period,++note) {
        std::vector<double> string(static_cast<size_t>(std::lround(rate/pitches[note%6])));double smooth=0;
        for(auto& value:string) {
            noise=noise*1664525u+1013904223u;
            smooth=.5*smooth+.5*(double(noise>>8)/16777216.0-.5);value=.5*smooth;
        }
        for(size_t i=0;i<held && start+i<signal.size();++i) {
            const size_t at=i%string.size(),next=(at+1)%string.size();
            signal[start+i]=static_cast<float>(string[at]);string[at]=.996*.5*(string[at]+string[next]);
        }
    }
    return signal;
}
double rms(const std::vector<float>& v,size_t from,size_t to) {
    double sum=0;for(size_t i=from;i<to;++i)sum+=double(v[i])*v[i];return std::sqrt(sum/double(to-from));
}
std::vector<float> through(const Json& block,const std::vector<float>& input) {
    Handle e;ok(namplivi_offline(e.h,48000,128));load(e.h,Json::array({block}),1);ok(namplivi_mute(e.h,0));
    return render(e.h,input);
}
// The output's RMS over both sides, from `from` to `to`: a reverb on a mono input gives two.
double stereoRms(const Json& block,const std::vector<float>& input,size_t from,size_t to) {
    Handle e;ok(namplivi_offline(e.h,48000,128));load(e.h,Json::array({block}),1);ok(namplivi_mute(e.h,0));
    std::vector<float> left(input.size()),right(input.size());
    for(size_t offset=0;offset<input.size();offset+=8192) {
        const auto frames=static_cast<uint32_t>(std::min<size_t>(8192,input.size()-offset));
        ok(namplivi_process_stereo(e.h,input.data()+offset,left.data()+offset,right.data()+offset,frames));
    }
    const double l=rms(left,from,to),r=rms(right,from,to);
    return std::sqrt(.5*(l*l+r*r));
}
Json reverb(double mix,int type=0) {
    return {{"id","reverb"},{"kind",0},{"processor",3},{"bypassed",false},{"parameters",{{"reverb.mix.percent",mix},{"reverb.type",type}}}};
}
Json delay(double mix) {
    return {{"id","delay"},{"kind",0},{"processor",2},{"bypassed",false},{"parameters",{{"delay.mix.percent",mix}}}};
}
void levels() {
    std::cout<<"TEST reverb and delay keep the guitar's level as their mix rises, and leave the effect alone at 100 %\n";
    constexpr size_t latency=128,rate=48000;
    const auto guitar=pluckedGuitar(rate,8);
    const double dry=rms(guitar,rate,guitar.size()-latency);
    check(dry>.01 && *std::max_element(guitar.begin(),guitar.end())<.5f,"the guitar stays far under the output ceiling");
    const std::vector<std::pair<std::string,std::function<Json(double)>>> effects{
        {"reverb digital",[](double m){return reverb(m,0);}},{"reverb room",[](double m){return reverb(m,1);}},
        {"reverb plate",[](double m){return reverb(m,2);}},{"reverb spring",[](double m){return reverb(m,3);}},
        {"delay",[](double m){return delay(m);}}};
    for(const auto& [name,block]:effects) {
        for(double mix:{0.,25.,50.,75.,100.}) {
            // The first second lets the reverb's tail and the delay's echoes build up.
            const double level=20*std::log10(stereoRms(block(mix),guitar,rate+latency,guitar.size())/dry);
            std::cout<<"LEVEL "<<name<<" mix="<<mix<<" dB="<<level<<"\n";
            check(level>=-1,"the output does not drop below the dry guitar as the mix rises");
            check(level<=4,"the output does not jump above the dry guitar as the mix rises");
            if(mix==0)check(std::abs(level)<1e-4,"mix 0 is the dry guitar");
        }
    }
    // An impulse at 100 %: nothing comes out before the effect's first reflection or echo.
    std::vector<float> impulse(48000,0);impulse[0]=.25f;
    const auto wet=[&](const Json& block,size_t first) {
        const auto out=through(block,impulse);
        for(size_t i=0;i<latency+first;++i)check(out[i]==0,"at 100 % no direct sound passes");
        return rms(out,latency+first,out.size());
    };
    // The reverb's shortest comb is 1116 frames at 44.1 kHz, 1214 at 48 kHz; the delay's echo 400 ms.
    check(wet(reverb(100),1214)>0 && wet(delay(100),19200)>0,"at 100 % the effect remains");
    // Room, plate and spring: their first sound comes at least a sample after the impulse.
    for(int type=1;type<4;++type)check(wet(reverb(100,type),1)>0,"at 100 % the other reverb types remain");
    std::cout<<"PASS reverb (four types) and delay mix levels on a plucked guitar, 0 to 100 %\n";
}
// The compressor's mix through the engine, against the compressor's own law written out here at
// threshold -40 dBFS and ratio 10, its other settings at their defaults (attack 10 ms, release
// 100 ms, no output gain): at
// 100 % the compressed guitar alone, the sound the compressor had before it had a mix; at 0 % the
// dry guitar; at 50 % both whole, so the level never dips below the dry guitar.
void compressorMix() {
    std::cout<<"TEST compressor mix at 0, 50 and 100 %: dry, dry plus compressed, compressed alone"<<std::endl;
    constexpr size_t latency=128;constexpr double rate=48000;
    const auto guitar=pluckedGuitar(rate,3);
    std::vector<double> compressed(guitar.size());
    const double threshold=std::pow(10.,-40./20),slope=1-1./10;
    const double attack=std::exp(-2*std::numbers::pi*1000/(rate*10)),release=std::exp(-2*std::numbers::pi*1000/(rate*100));
    double envelope=0,deepest=1;
    for(size_t n=0;n<guitar.size();++n) {
        const double x=guitar[n],d=std::abs(x);
        envelope=d+(d>envelope?attack:release)*(envelope-d);
        const double gain=envelope<=threshold?1.:std::exp(-slope*(std::log(envelope)-std::log(threshold)));
        deepest=std::min(deepest,gain);compressed[n]=x*gain;
    }
    check(deepest<.5,"the guitar is loud enough for the compressor to act");
    const auto block=[](double mix) {
        return Json{{"id","compressor"},{"kind",0},{"processor",4},{"bypassed",false},{"parameters",{{"compressor.threshold.db",-40},{"compressor.ratio",10},{"compressor.mix.percent",mix}}}};
    };
    for(double mix:{0.,50.,100.}) {
        const auto out=through(block(mix),guitar);
        double worst=0;
        // The engine fades a new plan in over its first 5 ms.
        for(size_t n=480;n+latency<out.size();++n) {
            const double dry=guitar[n],expected=mix==0?dry:mix==100?compressed[n]:dry+compressed[n];
            worst=std::max(worst,std::abs(double(out[n+latency])-expected));
        }
        std::cout<<"COMPRESSOR mix="<<mix<<" largest difference="<<worst<<std::endl;
        check(worst<1e-6,"the compressor's mix follows the balanced law");
    }
    std::cout<<"PASS compressor mix 0, 50 and 100 %"<<std::endl;
}
}
void mixLevelTests() {mixleveltest::levels();mixleveltest::compressorMix();}
