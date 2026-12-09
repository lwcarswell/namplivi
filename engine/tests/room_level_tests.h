// A long realistic response, a room's or a reverb's, comes out of a convolution behind an amplifier
// at the Reverb block's level, whatever its peak and its spectrum; an extreme one stops at the gain
// ceiling; a cabinet keeps its fixed -18 dB, and so does a room silent in the guitar's band.
#include <numbers>
namespace roomleveltest {
constexpr size_t Rate=48000;
constexpr double Pi=std::numbers::pi;
// The plucked notes of the level measurement: four notes, fundamentals 110 to 247 Hz with
// harmonics falling as 1/h, one every half second, each 2 s long, then silence; 8 s in all.
std::vector<float> plucks() {
    std::vector<float> signal(8*Rate,0);
    const double fundamentals[]{110,146.8,196,246.9};
    for(size_t note=0;note<4;++note)for(size_t i=0;i<2*Rate;++i) {
        const double t=double(i)/Rate;double value=0;
        for(int h=1;h<8;++h)value+=std::sin(2*Pi*fundamentals[note]*h*t)/h;
        signal[note*Rate/2+i]+=static_cast<float>(.15*value*std::exp(-3*t));
    }
    return signal;
}
double energy(const convolutiontest::Stereo& sound) {
    double sum=0;for(size_t i=0;i<sound.left.size();++i)sum+=double(sound.left[i])*sound.left[i]+double(sound.right[i])*sound.right[i];
    return sum;
}
enum class Shape {Dark,Bright,Middle};
const char* name(Shape shape) {return shape==Shape::Dark ? "dark" : shape==Shape::Bright ? "bright" : "middle";}
// Noise falling 60 dB over the response, then shaped by first-order filters: dark under a 1 kHz
// low-pass, bright over a 250 Hz high-pass, middle, like a spring, between a 150 Hz high-pass and a
// 2.5 kHz low-pass. Its peak, over both channels, is peakDb below full scale.
std::vector<std::vector<float>> room(double seconds,Shape shape,double peakDb,uint32_t channels,uint32_t seed) {
    const auto frames=static_cast<size_t>(seconds*Rate);
    std::vector<std::vector<float>> taps(channels,std::vector<float>(frames));
    const auto pole=[](double hertz) {return std::exp(-2*Pi*hertz/double(Rate));};
    const double first=pole(shape==Shape::Dark ? 1000 : shape==Shape::Bright ? 250 : 150),second=pole(2500);
    double peak=0;
    for(auto& channel:taps) {
        double low=0,top=0;
        for(size_t i=0;i<frames;++i) {
            seed=seed*1664525u+1013904223u;
            const double x=(double(seed>>8)/16777216.0-.5)*std::exp(-6.907755*double(i)/double(frames));
            low=(1-first)*x+first*low;
            double y=shape==Shape::Dark ? low : x-low;
            if(shape==Shape::Middle) {top=(1-second)*y+second*top;y=top;}
            channel[i]=static_cast<float>(y);peak=std::max(peak,std::abs(y));
        }
    }
    const double scale=std::pow(10.0,peakDb/20)/peak;
    for(auto& channel:taps)for(auto& tap:channel)tap=static_cast<float>(tap*scale);
    return taps;
}
double decibels(float gain) {return 20*std::log10(double(gain));}
// The gain the engine gives `taps` as a room's response.
float roomGain(const std::vector<std::vector<float>>& taps) {
    namplivi::ImpulseResponseData data;data.sampleRate=Rate;data.channels=static_cast<uint32_t>(taps.size());
    data.frames=static_cast<uint32_t>(taps[0].size());
    for(size_t c=0;c<taps.size();++c)data.samples[c]=taps[c];
    return namplivi::impulseResponseGain(data,false);
}
Json reverb() {
    return {{"id","reverb"},{"kind",0},{"processor",3},{"bypassed",false},{"parameters",{{"reverb.mix.percent",100}}}};
}
// A trained amplifier among NAM Core's example models; a missing one fails the test.
Json amplifier(const char* file) {
    const auto path=std::filesystem::path(NAMPLIVI_CORE_MODELS)/file;
    std::ifstream source(path,std::ios::binary);
    if(!source)throw std::runtime_error("NAM Core's example model missing: "+utf8(path));
    const std::vector<uint8_t> bytes((std::istreambuf_iterator<char>(source)),{});
    return node(Json{{"path",utf8(path)},{"sha256",irtest::sha256(bytes)}},"amp");
}
Json fullMix() {return {{"convolution.level.db",0},{"convolution.mix.percent",100}};}
// A noise-like tail has a random fine frequency response, and a guitar's harmonics sample it at a
// few frequencies: one draw of a spectrum lands a few decibels from another. A spectrum is judged by
// the mean of its draws, seeded 1 to 8, from 1 to 5 s long, peaking at 0 or -30 dBFS, mono or stereo.
void roomsComeOutAtTheReverbBlocksLevelBehindTwoAmps(const std::filesystem::path& folder) {
    std::cout<<"TEST realistic long responses, each spectrum over 8 draws, come out at the Reverb block's level behind two amplifiers\n";
    const auto input=plucks();
    constexpr uint32_t Draws=8;
    for(const char* model:{"wavenet.nam","A2.nam"}) {
        const auto amp=amplifier(model);
        const double reference=energy(convolutiontest::through(Json::array({amp,reverb()}),input));
        for(Shape shape:{Shape::Dark,Shape::Bright,Shape::Middle}) {
            double sum=0;
            for(uint32_t draw=1;draw<=Draws;++draw) {
                const double seconds=1+4.0*(draw-1)/(Draws-1),peakDb=draw%2 ? 0 : -30;
                const uint32_t channels=draw%4<2 ? 1 : 2;
                const auto taps=room(seconds,shape,peakDb,channels,draw);
                const auto ir=convolutiontest::response(folder,"room.wav",taps,false);
                const auto out=convolutiontest::through(Json::array({amp,convolutiontest::convolution(ir,fullMix())}),input);
                const double gap=10*std::log10(energy(out)/reference);sum+=gap;
                std::cout<<"ROOM "<<model<<", "<<name(shape)<<" draw "<<draw<<" ("<<seconds<<" s, peak "<<peakDb<<" dBFS, "<<channels
                    <<" channel(s)): gain "<<decibels(roomGain(taps))<<" dB, "<<gap<<" dB against the Reverb block\n";
            }
            const double mean=sum/Draws;
            std::cout<<"ROOM "<<model<<", "<<name(shape)<<": mean "<<mean<<" dB against the Reverb block\n";
            check(std::abs(mean)<=3,"a spectrum comes out within 3 dB of the Reverb block");
        }
    }
}
void cabinetsKeepTheirLaw(const std::filesystem::path& folder) {
    std::cout<<"TEST a response decided a cabinet, of 500 ms or of 100 ms, plays 18 dB below its file, to the sample\n";
    const auto input=convolutiontest::guitar(48000);
    // Past the ramp in at unmuting: the steady part only. The engine's output comes one block late.
    constexpr size_t From=4096,Latency=128;
    for(size_t frames:{Rate/2,Rate/10}) {
        std::vector<float> taps(frames,0);taps[0]=.5f;taps[frames-1]=.25f;
        const auto ir=convolutiontest::response(folder,"cabinet.wav",{taps},true);
        const auto out=convolutiontest::through(Json::array({convolutiontest::convolution(ir,fullMix())}),input);
        double gap=0;
        for(size_t i=From;i<input.size();++i) {
            const size_t at=i-Latency;
            const double expected=namplivi::CabinetIrGain*(.5*input[at]+(at>=frames-1 ? .25*input[at-(frames-1)] : 0));
            gap=std::max(gap,std::abs(out.left[i]-expected));
        }
        std::cout<<"CABINET "<<frames<<" frames: largest gap to the file 18 dB down "<<gap<<"\n";
        check(gap<1e-6,"a cabinet plays its file 18 dB down");
        const auto asRoom=convolutiontest::through(Json::array({convolutiontest::convolution(
            convolutiontest::response(folder,"cabinet.wav",{taps},false),fullMix())}),input);
        double cabinetEnergy=0,roomEnergy=0;
        for(size_t i=From;i<input.size();++i) {cabinetEnergy+=double(out.left[i])*out.left[i];roomEnergy+=double(asRoom.left[i])*asRoom.left[i];}
        check(std::abs(10*std::log10(roomEnergy/cabinetEnergy))>1,"the same file played as a room takes the room's level");
    }
}
// A response far quieter than any room, and a quiet one sounding only above the guitar's band, hold
// next to no energy in the band: both stop at the ceiling.
void nearlySilentOrHighRoomStopsAtTheCeiling(const std::filesystem::path& folder) {
    std::cout<<"TEST a nearly silent room and a room above the guitar's band stop at the gain ceiling\n";
    const auto input=plucks();
    const double reference=energy(convolutiontest::through(Json::array({reverb()}),input));
    auto faint=room(2,Shape::Middle,-120,2,40);
    std::vector<float> high(2*Rate);
    for(size_t i=0;i<high.size();++i)high[i]=static_cast<float>(.0316*std::sin(2*Pi*12000*double(i)/Rate)*std::exp(-3.*double(i)/Rate));
    const std::pair<const char*,std::vector<std::vector<float>>> cases[]{{"nearly silent",faint},{"above the band",{high}}};
    for(const auto& [label,taps]:cases) {
        const float gain=roomGain(taps);
        const auto ir=convolutiontest::response(folder,"room.wav",taps,false);
        const double gap=10*std::log10(energy(convolutiontest::through(Json::array({convolutiontest::convolution(ir,fullMix())}),input))/reference);
        std::cout<<"CEILING "<<label<<": gain "<<decibels(gain)<<" dB, "<<gap<<" dB against the Reverb block\n";
        check(gain==namplivi::RoomIrMaximumGain,"the room's gain stops at the ceiling");
    }
}
void silentRoomKeepsTheCabinetLaw(const std::filesystem::path& folder) {
    std::cout<<"TEST a long silent response loads, plays silence and keeps the cabinet's gain\n";
    namplivi::ImpulseResponseData silent;silent.sampleRate=48000;silent.channels=2;silent.frames=2*Rate;
    for(uint32_t c=0;c<2;++c)silent.samples[c].assign(silent.frames,0);
    check(namplivi::impulseResponseGain(silent,false)==namplivi::CabinetIrGain,"a silent room keeps the cabinet's gain");
    const auto ir=convolutiontest::response(folder,"silent.wav",{silent.samples[0],silent.samples[1]},false);
    const auto out=convolutiontest::through(Json::array({convolutiontest::convolution(ir,fullMix())}),convolutiontest::guitar(24000));
    check(energy(out)==0,"a silent room plays silence");
}
}
void roomLevelTests() {
    if(!(namplivi_features()&NAMPLIVI_FEATURE_CONVOLUTION))return;
    const auto folder=std::filesystem::temp_directory_path()/"namplivi-room-level-tests";std::filesystem::create_directories(folder);
    roomleveltest::roomsComeOutAtTheReverbBlocksLevelBehindTwoAmps(folder);
    roomleveltest::cabinetsKeepTheirLaw(folder);
    roomleveltest::nearlySilentOrHighRoomStopsAtTheCeiling(folder);
    roomleveltest::silentRoomKeepsTheCabinetLaw(folder);
    std::filesystem::remove_all(folder);
    std::cout<<"PASS a long response at the Reverb block's level\n";
}
