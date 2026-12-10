// The guitar's round trip on a real ASIO driver: a pulse played on one output comes back on the
// input that a loopback cable joins to it. The engine opens the driver as the application does and
// stays muted with no chain, so that its passthrough, gain 1 through an empty chain, never feeds the
// cable; the test hook plays the pulses over the engine's silent output and records the input.
//
// Environment: NAMPLIVI_LOOPBACK_DRIVER, the ASIO driver's name; NAMPLIVI_LOOPBACK_OUTPUT and
// NAMPLIVI_LOOPBACK_INPUT, the channels the cable joins, from 0; NAMPLIVI_LOOPBACK_RATE and
// NAMPLIVI_LOOPBACK_FRAMES, absent or 0 for the driver's own. Without a driver or channels, or with
// a driver that is not installed, the test is skipped with its reason.
#include "api.h"
#include "block_size.h"
#include <json.hpp>
#include <algorithm>
#include <array>
#include <atomic>
#include <chrono>
#include <cmath>
#include <cstdlib>
#include <iomanip>
#include <iostream>
#include <sstream>
#include <stdexcept>
#include <string>
#include <thread>
#include <vector>
using Json=nlohmann::json;
namespace {
void check(bool ok,const std::string& message) { if(!ok) throw std::runtime_error(message); }
std::string lastError() { uint32_t n=0;namplivi_error(nullptr,0,&n);std::string s(n,'\0');namplivi_error(s.data(),n,&n);if(!s.empty())s.pop_back();return s; }
void ok(int status) { if(status!=NAMPLIVI_OK) throw std::runtime_error(lastError()); }
struct Handle { uint64_t h=0;Handle(){ok(namplivi_create(&h));}~Handle(){namplivi_stop(h);namplivi_test_device_tap(h,nullptr,nullptr);namplivi_destroy(h);} };
std::string variable(const char* name) { const char* value=std::getenv(name);return value ? value : ""; }
int number(const char* name) {
    const auto text=variable(name);if(text.empty())return 0;
    size_t used=0;int value=-1;
    try { value=std::stoi(text,&used); } catch(...) {}
    check(used==text.size() && value>=0,std::string(name)+" is not a number: "+text);
    return value;
}

constexpr double Pi=3.14159265358979323846;
// Samples counted from the device's first callback. The pulses start once the driver has settled,
// and their spacing leaves room for a round trip far longer than any driver's, then for an echo.
constexpr int64_t Warm=24000,Spacing=24000,Pulses=8,Total=Warm+(Pulses+1)*Spacing;
constexpr int Half=32;
// The window in which a pulse's return is looked for, after it was played.
constexpr int64_t Window=Spacing*3/4;

// A pulse band-limited below 0.8 of the Nyquist frequency, so that a driver or a system mixer that
// filters near Nyquist returns it whole.
std::array<float,2*Half+1> makePulse() {
    std::array<float,2*Half+1> pulse{};
    for(int j=-Half;j<=Half;++j) {
        const double cutoff=.8,x=cutoff*j;
        const double window=.42+.5*std::cos(Pi*j/Half)+.08*std::cos(2*Pi*j/Half);
        pulse[j+Half]=static_cast<float>(.5*(j==0 ? 1 : std::sin(Pi*x)/(Pi*x))*window);
    }
    return pulse;
}

struct Recorder {
    std::array<float,2*Half+1> pulse=makePulse();
    std::vector<float> recorded=std::vector<float>(Total,0.f);
    std::atomic<int64_t> position{0};
    bool inputSeen=false;
    float played(int64_t t) const {
        const int64_t k=(t-Warm+Half)/Spacing;
        if(t<Warm-Half || k>=Pulses)return 0;
        const int64_t j=t-Warm-k*Spacing;
        return j>=-Half && j<=Half ? pulse[j+Half] : 0.f;
    }
};
// The audio thread: no lock, no allocation.
void tap(void* context,const float* input,float* left,float* right,int frames) {
    auto& r=*static_cast<Recorder*>(context);
    const int64_t at=r.position.load(std::memory_order_relaxed);
    if(input)r.inputSeen=true;
    for(int i=0;i<frames;++i) {
        const int64_t t=at+i;
        if(t<Total)r.recorded[static_cast<size_t>(t)]=input ? input[i] : 0.f;
        left[i]=r.played(t);
        if(right)right[i]=0;
    }
    r.position.store(at+frames,std::memory_order_release);
}

std::string ms(double samples,double rate) {
    std::ostringstream text;text<<std::fixed<<std::setprecision(2)<<samples*1000/rate<<" ms";return text.str();
}

int run() {
    const auto driver=variable("NAMPLIVI_LOOPBACK_DRIVER");
    if(driver.empty()) { std::cout<<"SKIP round trip: NAMPLIVI_LOOPBACK_DRIVER names no ASIO driver\n";return 0; }
    if(variable("NAMPLIVI_LOOPBACK_OUTPUT").empty() || variable("NAMPLIVI_LOOPBACK_INPUT").empty()) {
        std::cout<<"SKIP round trip: NAMPLIVI_LOOPBACK_OUTPUT and NAMPLIVI_LOOPBACK_INPUT name no loopback channels\n";return 0;
    }
    const int output=number("NAMPLIVI_LOOPBACK_OUTPUT"),input=number("NAMPLIVI_LOOPBACK_INPUT");
    const int requestedRate=number("NAMPLIVI_LOOPBACK_RATE"),requestedFrames=number("NAMPLIVI_LOOPBACK_FRAMES");
#if defined(__APPLE__)
    check((namplivi_features() & NAMPLIVI_FEATURE_COREAUDIO)!=0,"this engine compiles no Core Audio");
#else
    check((namplivi_features() & NAMPLIVI_FEATURE_ASIO)!=0,"this engine compiles no ASIO");
#endif
    Handle e;
    uint32_t needed=0;check(namplivi_asio_drivers(e.h,nullptr,0,&needed)==NAMPLIVI_BUFFER,lastError());
    std::string listed(needed,'\0');ok(namplivi_asio_drivers(e.h,listed.data(),needed,&needed));listed.resize(needed-1);
    const auto drivers=Json::parse(listed).at("drivers");
    const auto found=std::find_if(drivers.begin(),drivers.end(),[&](const Json& d){return d.at("name")==driver;});
    if(found==drivers.end()) {
        std::string names;for(const auto& d:drivers)names+=(names.empty() ? "" : ", ")+d.at("name").get<std::string>();
        std::cout<<"SKIP round trip: no ASIO driver named "<<driver<<" is installed (installed: "<<(names.empty() ? "none" : names)<<")\n";return 0;
    }
    check(found->at("error").get<std::string>().empty(),"the driver did not load: "+found->at("error").get<std::string>());

    Recorder recorder;ok(namplivi_test_device_tap(e.h,tap,&recorder));
    const Json configuration{{"driver",driver},{"sampleRate",requestedRate},
        {"requestedFrames",requestedFrames},{"inputChannel",input},{"outputLeft",output},{"outputRight",output}};
    const auto text=configuration.dump();ok(namplivi_open(e.h,text.data(),static_cast<uint32_t>(text.size())));
    NampliviTelemetry opened{};ok(namplivi_poll(e.h,&opened,sizeof(opened)));
    NampliviRateInfo rate{};ok(namplivi_rate_info(e.h,&rate,sizeof(rate)));
    const double deviceRate=opened.sampleRate;
    // A driver may open at another buffer than the one asked for: the figures are the opened ones.
    std::cout<<"LOOPBACK driver="<<driver<<" output="<<output<<" input="<<input<<" rate="<<deviceRate<<" (asked "<<requestedRate
             <<") period="<<opened.effectiveFrames<<" (asked "<<requestedFrames<<") block="<<opened.blockFrames<<"\n";
    check(static_cast<int>(opened.blockFrames)==namplivi::blockFrames(static_cast<int>(opened.effectiveFrames)),"the block follows the rule on the real driver");
    check(rate.deviceRate==deviceRate,"the rate report is the open device's");

    // The engine's own output stays silent throughout: muted, no chain. Only the pulses play.
    const auto deadline=std::chrono::steady_clock::now()+std::chrono::milliseconds(static_cast<int64_t>(Total*1000/deviceRate)+10000);
    // The snapshot taken at the open predates the first callback, which publishes the driver's
    // latencies: they are read from the last one taken during the measure.
    NampliviTelemetry last{};unsigned polls=0;
    while(recorder.position.load(std::memory_order_acquire)<Total) {
        check(std::chrono::steady_clock::now()<deadline,"the driver's callbacks stopped before the end of the pulses");
        NampliviTelemetry now{};const auto status=namplivi_poll(e.h,&now,sizeof(now));
        if(status!=NAMPLIVI_BUSY) {
            ok(status);++polls;last=now;
            check(now.running,"the device stopped during the measure");
            check(now.muted && now.outputPeak==0,"the engine's passthrough stays out of the loop: muted, its output silent");
        }
        std::this_thread::sleep_for(std::chrono::milliseconds(20));
    }
    ok(namplivi_stop(e.h));ok(namplivi_test_device_tap(e.h,nullptr,nullptr));
    check(polls>0 && last.callbacks>0,"the engine was read during the measure");
    check(recorder.inputSeen,"the driver gave the input channel");

    // Each pulse's return is the strongest match of the pulse in its window; past it, the window
    // holds no second return, which a passthrough in the loop would make.
    double pulseEnergy=0;for(float v:recorder.pulse)pulseEnergy+=double(v)*v;
    const auto correlation=[&](int64_t at) {
        double sum=0;for(int j=-Half;j<=Half;++j)sum+=double(recorder.pulse[j+Half])*recorder.recorded[static_cast<size_t>(at+j)];
        return sum/pulseEnergy;
    };
    std::vector<int64_t> delays;double weakest=1e9,strongestEcho=0;
    for(int64_t k=0;k<Pulses;++k) {
        const int64_t played=Warm+k*Spacing;int64_t best=0;double bestValue=0;
        for(int64_t d=0;d<Window;++d)if(const double c=std::abs(correlation(played+d));c>bestValue) {bestValue=c;best=d;}
        double echo=0;
        for(int64_t d=best+4*Half;d<Window;++d)echo=std::max(echo,std::abs(correlation(played+d)));
        delays.push_back(best);weakest=std::min(weakest,bestValue);strongestEcho=std::max(strongestEcho,echo/bestValue);
    }
    std::cout<<"DELAYS";for(auto d:delays)std::cout<<" "<<d;
    std::cout<<" (gain of the weakest return "<<weakest<<", strongest echo "<<strongestEcho<<" of its return)\n";
    check(weakest>.1,"every pulse comes back through the cable: check the cable and the channels");
    check(strongestEcho<.05,"no pulse comes back twice: nothing else feeds the loop");
    // The delay is reported, never required constant: FlexASIO's input and output run as two shared
    // WASAPI streams, whose distance moved between runs and, within a run, by whole periods of the
    // system's mixer.
    std::vector<int64_t> sorted=delays;std::sort(sorted.begin(),sorted.end());
    const double measured=static_cast<double>(sorted[sorted.size()/2]);
    if(sorted.front()!=sorted.back())std::cout<<"MOVED the loop's delay moved during the measure, from "<<sorted.front()<<" to "<<sorted.back()<<" samples\n";
    const double engine=rate.totalLatency,roundTrip=measured+engine;
    std::cout<<"ROUNDTRIP rate="<<deviceRate<<" period="<<opened.effectiveFrames
             <<" measured="<<measured<<" samples ("<<ms(measured,deviceRate)<<", median of "<<sorted.front()<<".."<<sorted.back()<<")"
             <<" driverInput="<<last.inputLatency<<" ("<<ms(last.inputLatency,deviceRate)<<")"
             <<" driverOutput="<<last.outputLatency<<" ("<<ms(last.outputLatency,deviceRate)<<")"
             <<" driverSum="<<last.inputLatency+last.outputLatency<<" ("<<ms(last.inputLatency+last.outputLatency,deviceRate)<<")"
             <<" engine="<<engine<<" ("<<ms(engine,deviceRate)<<", block "<<opened.blockFrames<<", boundary "<<rate.boundaryLatency<<")"
             <<" roundTrip="<<roundTrip<<" samples ("<<ms(roundTrip,deviceRate)<<")\n";
    std::cout<<"PASS round trip measured through the loopback cable, the engine's passthrough out of the loop\n";
    return 0;
}
}
int main() {
    try { return run(); }
    catch(const std::exception& ex) { std::cerr<<"FAIL "<<ex.what()<<"\n";return 1; }
}
