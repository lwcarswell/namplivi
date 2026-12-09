// The delay's stereo modes through the engine: Ping-pong alternates its echoes from the chosen
// side, Offset delays one side by the spread, Width at 0 brings the echoes to the middle, Normal
// renders its reference fingerprint, and a delay fed mono hands the next block one channel in
// Normal, two in Ping-pong and Offset.
namespace delaystereotest {
constexpr double Rate=48000;
constexpr size_t Latency=128; // The offline adapter's, at a block of 128.
constexpr size_t Echo=480;    // 10 ms.
constexpr uint64_t NormalReference=13377052147560396719ull;
Json delay(Json parameters) {
    return {{"id","echo"},{"kind",0},{"processor",2},{"bypassed",false},{"parameters",std::move(parameters)}};
}
struct Stereo { std::vector<float> left,right; };
Stereo through(const Json& plan,const std::vector<float>& input) {
    Handle e;ok(namplivi_offline(e.h,Rate,128));load(e.h,plan,1);ok(namplivi_mute(e.h,0));
    Stereo out{std::vector<float>(input.size()),std::vector<float>(input.size())};
    for(size_t offset=0;offset<input.size();) {
        const auto frames=std::min<size_t>(input.size()-offset,8192);
        ok(namplivi_process_stereo(e.h,input.data()+offset,out.left.data()+offset,out.right.data()+offset,static_cast<uint32_t>(frames)));
        offset+=frames;
    }
    check(poll(e.h).faults==0 && poll(e.h).rtAllocations==0,"the delay renders without fault or allocation");
    return out;
}
std::vector<float> impulse(size_t frames) {std::vector<float> signal(frames,0);signal[0]=.5f;return signal;}
// The frames where a channel is not silent.
std::vector<size_t> heard(const std::vector<float>& channel) {
    std::vector<size_t> frames;
    for(size_t i=0;i<channel.size();++i)if(std::abs(channel[i])>1e-6f)frames.push_back(i);
    return frames;
}
void expectEchoes(const std::vector<float>& channel,const std::vector<std::pair<size_t,float>>& echoes,const char* what) {
    std::vector<size_t> frames;
    for(const auto& [at,level]:echoes) {frames.push_back(Latency+at);near(channel[Latency+at],level,what);}
    if(heard(channel)!=frames) {
        for(size_t at:heard(channel))std::cout<<"HEARD "<<what<<" at "<<at<<" = "<<channel[at]<<"\n";
        throw std::runtime_error(std::string(what)+": echoes heard elsewhere than expected");
    }
}
uint64_t fingerprint(const Stereo& out) {
    uint64_t hash=1469598103934665603ull;
    for(const auto* plane:{&out.left,&out.right})for(float value:*plane) {
        uint32_t bits;std::memcpy(&bits,&value,sizeof(bits));
        for(int i=0;i<4;++i) {hash^=(bits>>(8*i))&0xff;hash*=1099511628211ull;}
    }
    return hash;
}
void normalMatchesReference() {
    std::cout<<"TEST Normal renders its reference fingerprint\n";
    const auto guitar=mixleveltest::pluckedGuitar(Rate,4);
    const auto out=through(Json::array({delay({{"delay.time.ms",300},{"delay.feedback.percent",40},{"delay.mix.percent",50}})}),guitar);
    check(out.left==out.right,"Normal fed mono stays mono");
    const auto hash=fingerprint(out);
    std::cout<<"NORMAL fingerprint="<<hash<<"\n";
    check(hash==NormalReference,"Normal matches its reference fingerprint");
}
void pingPongAlternates() {
    std::cout<<"TEST Ping-pong: the first echo on the chosen side, then each side in turn\n";
    for(bool rightFirst:{false,true}) {
        const auto out=through(Json::array({delay({{"delay.mode",1},{"delay.time.ms",10},{"delay.feedback.percent",50},
            {"delay.mix.percent",100},{"delay.right.first",rightFirst ? 1 : 0}})}),impulse(Latency+4*Echo+100));
        const auto& first=rightFirst ? out.right : out.left;const auto& second=rightFirst ? out.left : out.right;
        expectEchoes(first,{{Echo,.5f},{3*Echo,.125f}},"first side");
        expectEchoes(second,{{2*Echo,.25f},{4*Echo,.0625f}},"second side");
        std::cout<<"PINGPONG first="<<(rightFirst ? "right" : "left")<<"\n";
    }
}
void offsetShiftsOneSide() {
    std::cout<<"TEST Offset: one side later by the spread, the right unless the right is ahead\n";
    constexpr size_t Spread=240; // 5 ms.
    for(bool rightAhead:{false,true}) {
        const auto out=through(Json::array({delay({{"delay.mode",2},{"delay.time.ms",10},{"delay.feedback.percent",0},
            {"delay.mix.percent",100},{"delay.spread.ms",5},{"delay.right.ahead",rightAhead ? 1 : 0}})}),impulse(Latency+2*Echo+Spread));
        expectEchoes(rightAhead ? out.right : out.left,{{Echo,.5f}},"side ahead");
        expectEchoes(rightAhead ? out.left : out.right,{{Echo+Spread,.5f}},"side behind");
        std::cout<<"OFFSET ahead="<<(rightAhead ? "right" : "left")<<" behind by "<<Spread<<" frames\n";
    }
}
void widthZeroCentres() {
    std::cout<<"TEST Width at 0 %: left equals right in Ping-pong and in Offset\n";
    const auto guitar=mixleveltest::pluckedGuitar(Rate,2);
    for(int mode:{1,2}) {
        const auto out=through(Json::array({delay({{"delay.mode",mode},{"delay.time.ms",120},{"delay.feedback.percent",60},
            {"delay.mix.percent",60},{"delay.spread.ms",30},{"delay.width.percent",0}})}),guitar);
        check(heard(out.left).size()>guitar.size()/4,"the delay sounds");
        check(out.left==out.right,"at width 0 the echoes sit in the middle");
        const auto wide=through(Json::array({delay({{"delay.mode",mode},{"delay.time.ms",120},{"delay.feedback.percent",60},
            {"delay.mix.percent",60},{"delay.spread.ms",30},{"delay.width.percent",100}})}),guitar);
        check(wide.left!=wide.right,"at full width the sides differ");
    }
}
void longestFits() {
    std::cout<<"TEST Time 2000 ms and spread 1000 ms fit in the delay's memory\n";
    const auto out=through(Json::array({delay({{"delay.mode",2},{"delay.time.ms",2000},{"delay.feedback.percent",0},
        {"delay.mix.percent",100},{"delay.spread.ms",1000}})}),impulse(Latency+144000+100));
    expectEchoes(out.left,{{96000,.5f}},"left at 2 s");
    expectEchoes(out.right,{{144000,.5f}},"right at 3 s");
}
void monoInNormalOnly(const Json& manifest) {
    std::cout<<"TEST a delay fed mono hands one channel on in Normal, two in Ping-pong and Offset\n";
    for(int mode:{0,1,2}) {
        Handle e;ok(namplivi_offline(e.h,Rate,128));
        load(e.h,Json::array({delay({{"delay.mode",mode}}),node(asset(manifest,"half-scale"))}),1);ok(namplivi_mute(e.h,0));
        render(e.h,std::vector<float>(2048,.2f));nammetertest::start(e.h);render(e.h,std::vector<float>(96128,.2f));
        const auto result=nammetertest::poll(e.h);
        const size_t channels=result["taps"][1]["channels"].size();
        std::cout<<"PLAN mode="<<mode<<" channels after the delay="<<channels<<"\n";
        check(result["state"]==3 && channels==(mode==0 ? 1u : 2u),"the block after the delay receives the delay's channels");
        // Another mode with other channels needs a new plan: a parameter update does not bring it.
        const auto other=Json::array({Json{{"id","echo"},{"parameters",{{"delay.mode",mode==0 ? 1 : 0}}}},Json{{"id","one"},{"parameters",Json::object()}}});
        check(::parameters(e.h,other,1)==NAMPLIVI_ERROR,"a mode with other channels is refused without a new plan");
    }
}
}
void delayStereoTests(const Json& manifest) {
    delaystereotest::normalMatchesReference();
    delaystereotest::pingPongAlternates();
    delaystereotest::offsetShiftsOneSide();
    delaystereotest::widthZeroCentres();
    delaystereotest::longestFits();
    delaystereotest::monoInNormalOnly(manifest);
}
