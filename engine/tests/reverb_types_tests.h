// The four reverb types through the engine: each stays finite and dies away, its decay lengthens
// its tail, the four sound apart, and a change of type while playing neither faults nor allocates.
namespace reverbtypestest {
constexpr double Rate=48000;
constexpr size_t Latency=128;
constexpr const char* Names[]{"digital","room","plate","spring"};
Json reverb(int type,double decay,double damping=50,double mix=100) {
    return {{"id","reverb"},{"kind",0},{"processor",3},{"bypassed",false},{"parameters",{
        {"reverb.type",type},{"reverb.decay.percent",decay},{"reverb.damping.percent",damping},{"reverb.mix.percent",mix}}}};
}
std::vector<float> through(const Json& block,const std::vector<float>& input) {
    Handle e;ok(namplivi_offline(e.h,Rate,128));load(e.h,Json::array({block}),1);ok(namplivi_mute(e.h,0));
    auto output=render(e.h,input);
    check(poll(e.h).faults==0 && poll(e.h).rtAllocations==0,"the reverb renders without fault or allocation");
    for(float value:output)check(std::isfinite(value),"the reverb's output stays finite");
    return output;
}
std::vector<float> impulseResponse(int type,double decay,double seconds) {
    std::vector<float> impulse(static_cast<size_t>(seconds*Rate),0);impulse[0]=.25f;
    auto out=through(reverb(type,decay),impulse);out.erase(out.begin(),out.begin()+Latency);
    return out;
}
// Seconds until the energy still to come falls 20 dB under the response's whole energy (Schroeder).
double decaySeconds(const std::vector<float>& response) {
    double total=0;for(float v:response)total+=double(v)*v;
    check(total>0,"the reverb answers the impulse");
    double remaining=total;
    for(size_t i=0;i<response.size();++i) {
        remaining-=double(response[i])*response[i];
        if(remaining<total*.01)return double(i)/Rate;
    }
    throw std::runtime_error("the tail does not fall 20 dB within the render");
}
void decayLengthensTheTail() {
    std::cout<<"TEST each reverb type's decay lengthens its tail\n";
    for(int type=0;type<4;++type) {
        double previous=0;
        for(double decay:{10.,50.,90.}) {
            const double seconds=decaySeconds(impulseResponse(type,decay,12));
            std::cout<<"DECAY "<<Names[type]<<" decay="<<decay<<"% t20="<<seconds<<" s\n";
            check(seconds>previous*1.2,"a longer decay gives a tail at least a fifth longer");
            previous=seconds;
        }
    }
}
void staysFiniteAndDiesAway() {
    std::cout<<"TEST each reverb type stays finite at full decay and no damping, then dies away\n";
    std::vector<float> burst(static_cast<size_t>(20*Rate),0);uint32_t noise=7;
    for(size_t i=0;i<static_cast<size_t>(Rate);++i) {noise=noise*1664525u+1013904223u;burst[i]=static_cast<float>(.9*(double(noise>>8)/16777216.0-.5));}
    const auto rms=[](const std::vector<float>& v,double from,double to) {
        double sum=0;for(size_t i=size_t(from*Rate);i<size_t(to*Rate);++i)sum+=double(v[i])*v[i];return std::sqrt(sum/((to-from)*Rate));
    };
    for(int type=0;type<4;++type) {
        const auto out=through(reverb(type,100,0),burst);
        float peak=0;for(float v:out)peak=std::max(peak,std::abs(v));
        const double early=rms(out,1,2),late=rms(out,19,20);
        std::cout<<"STABLE "<<Names[type]<<" peak="<<peak<<" after1s="<<early<<" after19s="<<late<<"\n";
        check(peak<4,"the output stays bounded");
        check(late<early*.1,"the tail dies away once the input stops");
    }
}
void typesSoundApart() {
    std::cout<<"TEST the four reverb types answer an impulse differently\n";
    std::vector<std::vector<float>> responses;
    for(int type=0;type<4;++type)responses.push_back(impulseResponse(type,50,2));
    for(int i=0;i<4;++i)for(int j=i+1;j<4;++j) {
        double ab=0,aa=0,bb=0;
        for(size_t n=0;n<responses[i].size();++n) {ab+=double(responses[i][n])*responses[j][n];aa+=double(responses[i][n])*responses[i][n];bb+=double(responses[j][n])*responses[j][n];}
        const double correlation=ab/std::sqrt(aa*bb);
        std::cout<<"APART "<<Names[i]<<"/"<<Names[j]<<" correlation="<<correlation<<"\n";
        check(std::abs(correlation)<.5,"two types do not give the same response");
    }
}
void typeChangesWhilePlaying() {
    std::cout<<"TEST the reverb changes type while playing without fault, allocation or silence\n";
    Handle e;ok(namplivi_offline(e.h,Rate,128));load(e.h,Json::array({reverb(0,50,50,50)}),1);ok(namplivi_mute(e.h,0));
    const auto guitar=mixleveltest::pluckedGuitar(Rate,1);
    for(int round=0;round<8;++round) {
        const int type=(round*3+1)%4;
        const auto update=Json::array({Json{{"id","reverb"},{"parameters",reverb(type,50,50,50)["parameters"]}}});
        ok(::parameters(e.h,update,1));
        const auto out=render(e.h,guitar,{128,77,256});
        double energy=0;for(float v:out) {check(std::isfinite(v),"finite across a change of type");energy+=double(v)*v;}
        check(energy>0,"the chain still sounds after a change of type");
    }
    check(poll(e.h).faults==0 && poll(e.h).rtAllocations==0,"no fault and no allocation across changes of type");
}
void unknownTypeRefused() {
    std::cout<<"TEST a reverb type outside the four is refused\n";
    for(double type:{-1.,1.5,4.}) {
        Handle e;ok(namplivi_offline(e.h,Rate,128));
        auto block=reverb(0,50);block["parameters"]["reverb.type"]=type;
        ok(namplivi_cancel(e.h,1));
        check(submit(e.h,Json::array({block}),1)==NAMPLIVI_ERROR,"the plan with an unknown type is refused");
    }
}
// The processor time of each type, printed for the pull request: ten seconds of guitar, mono, 48 kHz.
void cost() {
    const auto guitar=mixleveltest::pluckedGuitar(Rate,10);
    for(int type=0;type<4;++type) {
        Handle e;ok(namplivi_offline(e.h,Rate,128));load(e.h,Json::array({reverb(type,50,50,50)}),1);ok(namplivi_mute(e.h,0));
        const auto start=std::chrono::steady_clock::now();render(e.h,guitar,{128});
        const double seconds=std::chrono::duration<double>(std::chrono::steady_clock::now()-start).count();
        std::cout<<"COST "<<Names[type]<<" "<<seconds*10<<" % of one core for 10 s of audio\n";
    }
}
// The width of the tail, through the engine's stereo output, from a mono input.
std::array<std::vector<float>,2> stereoThrough(const Json& block,const std::vector<float>& input) {
    Handle e;ok(namplivi_offline(e.h,Rate,128));load(e.h,Json::array({block}),1);ok(namplivi_mute(e.h,0));
    std::array<std::vector<float>,2> out{std::vector<float>(input.size()),std::vector<float>(input.size())};
    for(size_t offset=0;offset<input.size();offset+=8192) {
        const auto frames=static_cast<uint32_t>(std::min<size_t>(8192,input.size()-offset));
        ok(namplivi_process_stereo(e.h,input.data()+offset,out[0].data()+offset,out[1].data()+offset,frames));
    }
    check(poll(e.h).faults==0 && poll(e.h).rtAllocations==0,"the reverb renders without fault or allocation");
    return out;
}
Json widened(int type,double width,double mix) {auto block=reverb(type,50,50,mix);block["parameters"]["reverb.width.percent"]=width;return block;}
// The RMS of the digital type's tail on a mono impulse at its default settings and full mix: a mono
// input feeds one network, at this level.
constexpr double DigitalMonoTailRms=0.00078011667988028344;
void digitalMonoLevelUnchanged() {
    std::cout<<"TEST the digital tail on a mono input keeps its level\n";
    std::vector<float> impulse(static_cast<size_t>(2*Rate),0);impulse[0]=.25f;
    const auto out=through(reverb(0,50,50,100),impulse);
    const double level=mixleveltest::rms(out,0,out.size());
    std::cout<<std::setprecision(17)<<"DIGITAL mono tail rms="<<level<<"\n";
    check(std::abs(level-DigitalMonoTailRms)<=1e-9*DigitalMonoTailRms,"the digital tail on a mono input keeps its reference level");
}
void widthOpensTheTail() {
    std::cout<<"TEST from a mono input, each type's tail is the same on both sides at width 0 and differs at 100\n";
    std::vector<float> impulse(static_cast<size_t>(Rate),0);impulse[0]=.25f;
    for(int type=0;type<4;++type) {
        const auto narrow=stereoThrough(widened(type,0,100),impulse);
        check(narrow[0]==narrow[1],"at width 0 the left output equals the right");
        const auto wide=stereoThrough(widened(type,100,100),impulse);
        double difference=0,energy=0;
        for(size_t i=0;i<impulse.size();++i) {const double d=double(wide[0][i])-wide[1][i];difference+=d*d;energy+=double(wide[0][i])*wide[0][i];}
        std::cout<<"WIDTH "<<Names[type]<<" side/left energy at 100 %="<<difference/energy
            <<" tail rms at 0 %="<<mixleveltest::rms(narrow[0],0,impulse.size())<<" at 100 %="<<mixleveltest::rms(wide[0],0,impulse.size())<<"\n";
        check(energy>0 && difference>.1*energy,"at width 100 the two sides differ");
    }
}
void widthLeavesTheDryAlone() {
    std::cout<<"TEST at mix 0 the width changes nothing: the dry guitar, alike on both sides\n";
    const auto guitar=mixleveltest::pluckedGuitar(Rate,1);
    for(int type=0;type<4;++type) {
        const auto narrow=stereoThrough(widened(type,0,0),guitar),wide=stereoThrough(widened(type,100,0),guitar);
        check(narrow==wide && wide[0]==wide[1],"the dry sound is the same at every width");
        double energy=0;for(float v:wide[0])energy+=double(v)*v;
        check(energy>0,"the dry guitar passes");
    }
}
// A NAM model after the reverb runs on two channels, whatever the width: the plan's channels are
// set when it is built, the width moves while the sound plays.
void monoInputGivesStereo(const Json& manifest) {
    std::cout<<"TEST a reverb on a mono input gives the blocks after it two channels, at any width\n";
    for(double width:{0.,100.}) {
        auto after=node(asset(manifest,"half-scale"));
        Handle e;ok(namplivi_offline(e.h,Rate,128));load(e.h,Json::array({widened(0,width,50),after}),1);
        render(e.h,std::vector<float>(2048,.2f));nammetertest::start(e.h);render(e.h,std::vector<float>(96128,.2f));
        const auto result=nammetertest::poll(e.h);
        check(result["state"]==3 && result["taps"][1]["channels"].size()==2,"the model after the reverb receives two channels");
    }
}
}
void reverbTypesTests(const Json& manifest) {
    reverbtypestest::digitalMonoLevelUnchanged();
    reverbtypestest::widthOpensTheTail();
    reverbtypestest::widthLeavesTheDryAlone();
    reverbtypestest::monoInputGivesStereo(manifest);
    reverbtypestest::unknownTypeRefused();
    reverbtypestest::staysFiniteAndDiesAway();
    reverbtypestest::decayLengthensTheTail();
    reverbtypestest::typesSoundApart();
    reverbtypestest::typeChangesWhilePlaying();
    reverbtypestest::cost();
    std::cout<<"PASS reverb types\n";
}
