// A convolution block through the engine: at full mix and 0 dB it plays its response as a NAM
// block's IR does, at no mix it gives its input back exactly, its level scales the response alone,
// a stereo response widens a mono input, and its IR counts in the plan's IR budget.
namespace convolutiontest {
constexpr double Rate=48000;
struct Stereo { std::vector<float> left,right; };
// A test IR written in a folder of the test's own: one channel per list of taps; the core's
// decision whether it is a cabinet's comes with it, and its frames are those left after the cut.
Json response(const std::filesystem::path& folder,const char* name,const std::vector<std::vector<float>>& taps,bool cabinet=true) {
    const auto channels=static_cast<uint32_t>(taps.size()),frames=static_cast<uint32_t>(taps[0].size());
    auto bytes=irtest::wave(32,channels,48000,frames,true);
    for(uint32_t i=0;i<frames;++i)for(uint32_t c=0;c<channels;++c)std::memcpy(bytes.data()+44+(size_t(i)*channels+c)*4,&taps[c][i],4);
    const auto path=folder/name;
    std::ofstream(path,std::ios::binary).write(reinterpret_cast<const char*>(bytes.data()),static_cast<std::streamsize>(bytes.size()));
    return Json{{"path",utf8(path)},{"sha256",irtest::sha256(bytes)},{"sampleRate",48000},{"channels",channels},
        {"frames",namplivi::decodeImpulseResponse(bytes,[]{}).frames},{"cabinet",cabinet}};
}
Json convolution(const Json& ir,Json parameters,const std::string& id="room") {
    return {{"id",id},{"kind",0},{"processor",7},{"bypassed",false},{"impulseResponse",ir},{"parameters",std::move(parameters)}};
}
Stereo through(const Json& plan,const std::vector<float>& input) {
    Handle e;ok(namplivi_offline(e.h,Rate,128));load(e.h,plan,1);ok(namplivi_mute(e.h,0));
    Stereo out{std::vector<float>(input.size()),std::vector<float>(input.size())};
    for(size_t offset=0;offset<input.size();) {
        const auto frames=std::min<size_t>(input.size()-offset,8192);
        ok(namplivi_process_stereo(e.h,input.data()+offset,out.left.data()+offset,out.right.data()+offset,static_cast<uint32_t>(frames)));
        offset+=frames;
    }
    check(poll(e.h).faults==0 && poll(e.h).rtAllocations==0,"the convolution renders without fault or allocation");
    return out;
}
std::vector<float> guitar(size_t frames) {
    std::vector<float> signal(frames);
    for(size_t i=0;i<frames;++i)signal[i]=static_cast<float>(.3*std::sin(.0288*double(i))*std::exp(-4.*double(i%12000)/12000));
    return signal;
}
// A short decaying response, its taps not all of one sign.
std::vector<float> room() {
    std::vector<float> taps(64);
    for(size_t i=0;i<taps.size();++i)taps[i]=static_cast<float>(.8*std::exp(-.08*double(i))*(i%3==1 ? -1 : 1));
    return taps;
}
double largestGap(const std::vector<float>& a,const std::vector<float>& b,size_t from=0) {
    double gap=0;for(size_t i=from;i<a.size();++i)gap=std::max(gap,double(std::abs(a[i]-b[i])));return gap;
}
void playsAsANamBlocksIr(const Json& manifest,const std::filesystem::path& folder) {
    std::cout<<"TEST a convolution at full mix and 0 dB sounds as the same file on a NAM block\n";
    const auto ir=response(folder,"room.wav",{room()});const auto input=guitar(24000);
    auto amp=node(asset(manifest,"half-scale"),"amp");
    auto cabinet=amp;cabinet["impulseResponse"]=ir;cabinet["parameters"]={{"nam.ir.enabled",1}};
    const auto onNam=through(Json::array({cabinet}),input);
    const auto onConvolution=through(Json::array({amp,convolution(ir,{{"convolution.level.db",0},{"convolution.mix.percent",100}})}),input);
    const double gap=largestGap(onNam.left,onConvolution.left);
    double energy=0;for(float v:onNam.left)energy+=double(v)*v;
    std::cout<<"CONVOLUTION against the NAM block's IR: largest gap "<<gap<<"\n";
    check(energy>0 && gap<1e-6,"the convolution plays the response as the NAM block's IR");
    check(onConvolution.left==onConvolution.right,"a mono response keeps a mono sound mono");
}
void noMixIsTheDrySound(const std::filesystem::path& folder) {
    std::cout<<"TEST a convolution at no mix gives its input back exactly\n";
    const auto ir=response(folder,"room.wav",{room()});const auto input=guitar(24000);
    const auto dry=through(Json::array(),input);
    const auto unmixed=through(Json::array({convolution(ir,{{"convolution.mix.percent",0},{"convolution.level.db",12}})}),input);
    check(unmixed.left==dry.left && unmixed.right==dry.right,"mix 0 renders the dry sound to the bit");
}
void levelScalesTheResponseAlone(const std::filesystem::path& folder) {
    std::cout<<"TEST the level scales the response alone: +6 dB doubles it, the dry part stays\n";
    const auto ir=response(folder,"room.wav",{room()});const auto input=guitar(24000);
    const auto at=[&](double level,double mix) {
        return through(Json::array({convolution(ir,{{"convolution.level.db",level},{"convolution.mix.percent",mix}})}),input).left;
    };
    // Past the ramp in: the steady part only.
    constexpr size_t From=4096;
    const auto plain=at(0,100),raised=at(6,100);
    double worst=0;
    for(size_t i=From;i<plain.size();++i)if(std::abs(plain[i])>1e-3)worst=std::max(worst,std::abs(raised[i]/plain[i]-std::pow(10.0,6.0/20)));
    std::cout<<"CONVOLUTION +6 dB: largest error of the ratio "<<worst<<"\n";
    check(worst<1e-4,"+6 dB multiplies the response by 10^(6/20)");
    // At half mix both the dry sound and the response are whole: the level moves the response only.
    const auto dry=through(Json::array(),input).left;
    const auto halfPlain=at(0,50),halfRaised=at(6,50);
    double gap=0;
    for(size_t i=From;i<dry.size();++i) {
        const double wet=double(halfPlain[i])-dry[i],raisedWet=double(halfRaised[i])-dry[i];
        gap=std::max(gap,std::abs(raisedWet-std::pow(10.0,6.0/20)*wet));
    }
    std::cout<<"CONVOLUTION half mix, +6 dB: largest gap to the raised response over the whole dry sound "<<gap<<"\n";
    check(gap<1e-5,"at half mix the dry sound stays whole and the level raises the response alone");
}
void stereoResponseWidens(const std::filesystem::path& folder) {
    std::cout<<"TEST a stereo response gives a mono input two different sides\n";
    std::vector<float> left(64,0),right(64,0);left[0]=1;right[10]=.5f;
    const auto ir=response(folder,"wide.wav",{left,right});const auto input=guitar(24000);
    const auto out=through(Json::array({convolution(ir,Json::object())}),input);
    double leftEnergy=0,rightEnergy=0;
    for(size_t i=0;i<out.left.size();++i) {leftEnergy+=double(out.left[i])*out.left[i];rightEnergy+=double(out.right[i])*out.right[i];}
    check(leftEnergy>0 && rightEnergy>0 && largestGap(out.left,out.right)>1e-3,"the two sides differ and both sound");
}
void countsInTheIrBudget(const std::filesystem::path& folder) {
    std::cout<<"TEST a convolution's IR counts in the plan's IR budget, with the NAM blocks'\n";
    const auto ir=response(folder,"room.wav",{room()});
    Json plan=Json::array();
    for(uint64_t i=0;i<namplivi::IrMaximumPlanCount;++i)plan.push_back(convolution(ir,Json::object(),"room"+std::to_string(i)));
    Handle e;ok(namplivi_offline(e.h,Rate,128));load(e.h,plan,1);
    plan.push_back(convolution(ir,Json::object(),"one more"));ok(namplivi_cancel(e.h,2));
    check(submit(e.h,plan,2)==NAMPLIVI_ERROR,"one IR more than the budget refused");
    const auto reason=lastError();
    check(reason.find("("+std::to_string(namplivi::IrMaximumPlanCount)+" IRs)")!=std::string::npos,"the refusal names the budget in IRs");
    Json bare=convolution(ir,Json::object());bare.erase("impulseResponse");ok(namplivi_cancel(e.h,3));
    check(submit(e.h,Json::array({bare}),3)==NAMPLIVI_ERROR,"a convolution without its IR refused");
}
}
void convolutionTests(const Json& manifest) {
    if(!(namplivi_features()&NAMPLIVI_FEATURE_CONVOLUTION))return;
    const auto folder=std::filesystem::temp_directory_path()/"namplivi-convolution-tests";std::filesystem::create_directories(folder);
    convolutiontest::playsAsANamBlocksIr(manifest,folder);
    convolutiontest::noMixIsTheDrySound(folder);
    convolutiontest::levelScalesTheResponseAlone(folder);
    convolutiontest::stereoResponseWidens(folder);
    convolutiontest::countsInTheIrBudget(folder);
    std::filesystem::remove_all(folder);
    std::cout<<"PASS convolution block\n";
}
