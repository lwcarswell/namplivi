// The plugin without a host: its processor driven directly, its state restored from the package the
// core makes (fixtures/plugin/state.npst), its render compared with NampliviEngine.dll's.
#include "processor.h"
#include "editor.h"
#include "text.h"
#include "allocation.h"
#include <juce_audio_devices/juce_audio_devices.h>
#include <juce_cryptography/juce_cryptography.h>
#include <algorithm>
#include <atomic>
#include <chrono>
#include <climits>
#include <cmath>
#include <cstring>
#include <filesystem>
#include <fstream>
#include <functional>
#include <future>
#include <iostream>
#include <thread>
#include <vector>
#ifdef _WIN32
#include <windows.h>
#include <fcntl.h>
#include <io.h>
#else
#include <dlfcn.h>
#include <unistd.h>
// The process id, as Windows names its call.
static unsigned long GetCurrentProcessId() { return static_cast<unsigned long>(getpid()); }
#endif
#include <cstdio>

using Json=nlohmann::json;
namespace {
constexpr double Pi=3.14159265358979323846;
void check(bool ok,const std::string& message) { if(!ok)throw std::runtime_error(message); }

std::string readFile(const std::filesystem::path& path) {
    std::ifstream file(path,std::ios::binary);check(bool(file),"missing "+path.string());
    return {std::istreambuf_iterator<char>(file),{}};
}
std::filesystem::path repository() { return std::filesystem::path(std::u8string(reinterpret_cast<const char8_t*>(NAMPLIVI_REPOSITORY))); }
std::filesystem::path fixturesDir() { return repository()/"fixtures"; }
std::string fixturePackage() { return readFile(fixturesDir()/"plugin"/"state.npst"); }
std::string sha256(const std::string& bytes) { return juce::SHA256(bytes.data(),bytes.size()).toHexString().toStdString(); }

// A package in the core's layout, for the cases the core cannot make: the empty chain, a damaged
// model, a file that lies about its fingerprint.
std::string makePackage(const Json& plan,const std::vector<std::string>& files,uint32_t format=1,const std::string& inputMode="average") {
    Json list=Json::array();
    for(const auto& file:files)list.push_back({{"sha256",sha256(file)},{"size",file.size()}});
    const auto manifest=Json{{"instance","test"},{"name","essai"},{"inputMode",inputMode},
        {"project",Json::object()},{"plan",plan},{"files",list}}.dump();
    std::string body(4,'\0');
    const auto length=static_cast<uint32_t>(manifest.size());std::memcpy(body.data(),&length,4);
    body+=manifest;for(const auto& file:files)body+=file;
    juce::MemoryOutputStream compressed;
    {juce::GZIPCompressorOutputStream zlib(compressed);zlib.write(body.data(),body.size());}
    std::string package("NPLVSTAT",8);
    package.append(reinterpret_cast<const char*>(&format),4);
    const uint64_t size=body.size();package.append(reinterpret_cast<const char*>(&size),8);
    package.append(static_cast<const char*>(compressed.getData()),compressed.getDataSize());
    return package;
}
Json namBlock(const std::string& id,const std::string& file) {
    return {{"id",id},{"kind",0},{"processor",0},{"bypassed",false},{"model",{{"path",""},{"sha256",sha256(file)}}},
        {"impulseResponse",nullptr},{"parameters",Json::object()},{"children",Json::array()}};
}

juce::File scratch(const char* name) {
    auto folder=juce::File::getSpecialLocation(juce::File::tempDirectory).getChildFile("namplivi-plugin-tests").getChildFile(name);
    folder.deleteRecursively();folder.createDirectory();return folder;
}

struct Stereo { std::vector<float> left,right; };
bool same(const Stereo& a,const Stereo& b) {
    if(a.left.size()!=b.left.size())return false;
    for(size_t i=0;i<a.left.size();++i)
        if(std::memcmp(&a.left[i],&b.left[i],4)!=0 || std::memcmp(&a.right[i],&b.right[i],4)!=0) {
            std::cout<<"DIFFER at frame "<<i<<": "<<a.left[i]<<" "<<a.right[i]<<" against "<<b.left[i]<<" "<<b.right[i]<<"\n";
            return false;
        }
    return true;
}
double rms(const std::vector<float>& v,size_t from=0) {
    double sum=0;for(size_t i=from;i<v.size();++i)sum+=double(v[i])*v[i];return std::sqrt(sum/double(v.size()-from));
}

std::vector<float> guitar(double rate,double seconds) {
    std::vector<float> signal(static_cast<size_t>(rate*seconds));uint32_t noise=12345;
    for(size_t i=0;i<signal.size();++i) {
        noise=noise*1664525u+1013904223u;
        const double t=double(i)/rate;
        signal[i]=static_cast<float>(.2*std::sin(2*Pi*110*t)+.05*std::sin(2*Pi*1234*t)+.02*(double(noise>>8)/16777216.0-.5));
    }
    return signal;
}

// A processor as a host sets it up: mono input bus, stereo output.
struct Plugin {
    npl::Processor processor;
    int maximum=0;
    explicit Plugin(const juce::File& cache,juce::AudioChannelSet input=juce::AudioChannelSet::mono()) {
        processor.setCacheFolder(cache);
        juce::AudioProcessor::BusesLayout layout;layout.inputBuses.add(input);layout.outputBuses.add(juce::AudioChannelSet::stereo());
        check(processor.setBusesLayout(layout),"layout accepted");
    }
    void prepare(double rate,int block=16384) {processor.setRateAndBufferSizeDetails(rate,block);processor.prepareToPlay(rate,block);maximum=block;}
    bool restore(const std::string& package) {processor.setStateInformation(package.data(),static_cast<int>(package.size()));return processor.status().error.isEmpty();}
    // Renders `input` through processBlock in blocks of the given sizes, in turn.
    Stereo render(const std::vector<float>& input,const std::vector<int>& blocks={512},const std::vector<float>* right=nullptr) {
        Stereo out{std::vector<float>(input.size()),std::vector<float>(input.size())};
        juce::AudioBuffer<float> buffer(2,maximum);juce::MidiBuffer midi;
        size_t offset=0,index=0;
        while(offset<input.size()) {
            const int frames=static_cast<int>(std::min<size_t>(input.size()-offset,static_cast<size_t>(blocks[index++%blocks.size()])));
            buffer.setSize(2,frames,false,false,true);
            std::copy_n(input.data()+offset,frames,buffer.getWritePointer(0));
            if(right)std::copy_n(right->data()+offset,frames,buffer.getWritePointer(1));
            else std::fill_n(buffer.getWritePointer(1),frames,1e9f); // Not an input: must be ignored.
            processor.processBlock(buffer,midi);
            std::copy_n(buffer.getReadPointer(0),frames,out.left.data()+offset);
            std::copy_n(buffer.getReadPointer(1),frames,out.right.data()+offset);
            offset+=static_cast<size_t>(frames);
        }
        return out;
    }
};

// NampliviEngine.dll, the application's engine, for reference renders.
struct EngineDll {
#ifdef _WIN32
    HMODULE module=nullptr;
#else
    void* module=nullptr;
#endif
    int32_t (*create)(uint64_t*)=nullptr;int32_t (*destroy)(uint64_t)=nullptr;
    int32_t (*offline)(uint64_t,double,uint32_t)=nullptr;int32_t (*cancel)(uint64_t,uint64_t)=nullptr;
    int32_t (*plan)(uint64_t,const char*,uint32_t,uint64_t)=nullptr;int32_t (*mute)(uint64_t,uint32_t)=nullptr;
    int32_t (*stereo)(uint64_t,const float*,float*,float*,uint32_t)=nullptr;
    int32_t (*error)(char*,uint32_t,uint32_t*)=nullptr;
    EngineDll() {
#ifdef _WIN32
        wchar_t path[MAX_PATH];GetModuleFileNameW(nullptr,path,MAX_PATH);
        const auto dll=std::filesystem::path(path).parent_path()/"NampliviEngine.dll";
        module=LoadLibraryW(dll.c_str());check(module!=nullptr,"NampliviEngine.dll beside the tests");
        auto get=[&](auto& f,const char* name) {f=reinterpret_cast<std::remove_reference_t<decltype(f)>>(GetProcAddress(module,name));check(f!=nullptr,name);};
#else
        // macOS: libNampliviEngine.dylib, beside the tests as the DLL is on Windows.
        const auto folder=juce::File::getSpecialLocation(juce::File::currentExecutableFile).getParentDirectory();
        const auto dylib=folder.getChildFile("libNampliviEngine.dylib").getFullPathName();
        module=dlopen(dylib.toRawUTF8(),RTLD_NOW|RTLD_LOCAL);check(module!=nullptr,"libNampliviEngine.dylib beside the tests");
        auto get=[&](auto& f,const char* name) {f=reinterpret_cast<std::remove_reference_t<decltype(f)>>(dlsym(module,name));check(f!=nullptr,name);};
#endif
        get(create,"namplivi_create");get(destroy,"namplivi_destroy");get(offline,"namplivi_offline");get(cancel,"namplivi_cancel");
        get(plan,"namplivi_plan");get(mute,"namplivi_mute");get(stereo,"namplivi_process_stereo");get(error,"namplivi_error");
    }
    void ok(int32_t status) {
        if(status==NAMPLIVI_OK)return;
        uint32_t n=0;error(nullptr,0,&n);std::string text(n,'\0');error(text.data(),n,&n);throw std::runtime_error("engine: "+text);
    }
    // The engine's offline render of `plan` at `rate`, with the plugin's chain block.
    Stereo render(double rate,const Json& planJson,const std::vector<float>& input,const std::vector<size_t>& chunks={8192}) {
        uint64_t h=0;ok(create(&h));
        Stereo out{std::vector<float>(input.size()),std::vector<float>(input.size())};
        try {
            ok(offline(h,rate,npl::Processor::ChainBlock));ok(cancel(h,1));
            const auto text=planJson.dump();ok(plan(h,text.data(),static_cast<uint32_t>(text.size()),1));ok(mute(h,0));
            for(size_t offset=0,index=0;offset<input.size();) {
                const auto frames=static_cast<uint32_t>(std::min<size_t>(chunks[index++%chunks.size()],input.size()-offset));
                ok(stereo(h,input.data()+offset,out.left.data()+offset,out.right.data()+offset,frames));
                offset+=frames;
            }
        } catch(...) {destroy(h);throw;}
        destroy(h);return out;
    }
};
EngineDll& engineDll() { static EngineDll dll;return dll; }

// The fixture's plan, pointing at copies of its files, as the engine would be given it.
Json fixturePlan(const juce::File& cache) {
    const auto package=fixturePackage();
    return npl::planInCache(npl::readState(package.data(),package.size()),cache);
}

void restoredPackagePlaysLikeTheEngine() {
    std::cout<<"TEST a package made by the core, restored in the plugin, renders bit for bit as the engine renders its plan\n";
    for(double rate:{48000.0,44100.0,96000.0}) {
        const auto input=guitar(rate,2);
        Plugin plugin(scratch("bit-cache"));plugin.prepare(rate);
        const bool restored=plugin.restore(fixturePackage());
        check(restored,"fixture restored: "+plugin.processor.status().error.toStdString());
        const auto played=plugin.render(input,{512});
        const auto reference=engineDll().render(rate,fixturePlan(scratch("bit-reference")),input,{512});
        std::cout<<"BIT rate="<<rate<<" frames="<<input.size()<<" rms="<<rms(played.left,input.size()/2)<<" right="<<rms(played.right,input.size()/2)<<"\n";
        // The fixture's IR sends a sixth of the left channel's level to the right, 18 dB down.
        check(rms(played.left,input.size()/2)>1e-4 && rms(played.right,input.size()/2)>1e-4,"the chain sounds");
        check(same(played,reference),"bit-identical to the engine at "+std::to_string(rate));
    }
}

void savedStateRestoresTheSameSound() {
    std::cout<<"TEST the state saved by the host and restored in a new instance gives the same sound\n";
    const auto input=guitar(48000,1.5);
    Plugin first(scratch("save-a"));first.prepare(48000);check(first.restore(fixturePackage()),"restored");
    juce::MemoryBlock saved;first.processor.getStateInformation(saved);
    check(saved.getSize()==fixturePackage().size() && std::memcmp(saved.getData(),fixturePackage().data(),saved.getSize())==0,"saved as received");
    Plugin second(scratch("save-b"));
    second.processor.setStateInformation(saved.getData(),static_cast<int>(saved.getSize())); // before prepare, as hosts often do
    second.prepare(48000);
    check(same(first.render(input),second.render(input)),"same sound after the round trip");
}

void damagedPackageIsRefusedAndTheSoundGoesOn() {
    std::cout<<"TEST a damaged package is refused, what was playing goes on, and the window says why\n";
    const auto input=guitar(48000,3);
    const std::vector<float> head(input.begin(),input.begin()+48000),tail(input.begin()+48000,input.end());
    const auto good=fixturePackage();
    auto flipped=good;flipped[flipped.size()/2]^=0x10;
    auto missing=makePackage(Json::array({namBlock("a","x")}),{});
    const auto refused=readFile(fixturesDir()/"models"/"allocating-convnet.nam");
    const auto unplayable=makePackage(Json::array({namBlock("a",refused)}),{refused});
    Plugin untouched(scratch("damaged-ref"));untouched.prepare(48000);untouched.restore(good);
    untouched.render(head);const auto expected=untouched.render(tail);
    for(const std::string* bad:std::initializer_list<const std::string*>{&flipped,&missing,&unplayable}) {
        Plugin plugin(scratch("damaged"));plugin.prepare(48000);plugin.restore(good);plugin.render(head);
        check(!plugin.restore(*bad),"refused");
        const auto status=plugin.processor.status();
        check(status.project==juce::String::fromUTF8("chaîne d'essai"),"the loaded project stays named");
        const auto shown=npl::Editor::errorText(status);
        std::cout<<"REFUSED "<<shown<<"\n";
        check(shown.isNotEmpty(),"the window says why");
        check(same(plugin.render(tail),expected),"the sound goes on, unchanged");
        juce::MemoryBlock saved;plugin.processor.getStateInformation(saved);
        check(saved.getSize()==good.size(),"the saved state is still the one playing");
    }
    check(npl::Editor::errorText(Plugin(scratch("x")).processor.status()).isEmpty(),"no error at first");
}

void aPackageRestoredBeforePreparationIsCheckedInFull() {
    std::cout<<"TEST a package the engine would refuse is refused before the host prepares the plugin, the previous one kept\n";
    const auto input=guitar(48000,1);
    const auto good=fixturePackage();
    const auto allocating=readFile(fixturesDir()/"models"/"allocating-convnet.nam");
    const auto otherRate=readFile(fixturesDir()/"models"/"44100.nam");
    Plugin reference(scratch("unprepared-ref"));reference.prepare(48000);reference.restore(good);
    const auto expected=reference.render(input);
    for(const std::string* model:std::initializer_list<const std::string*>{&allocating,&otherRate}) {
        const auto bad=makePackage(Json::array({namBlock("a",*model)}),{*model});
        Plugin plugin(scratch("unprepared"));
        check(plugin.restore(good),"the good package restored before preparation");
        check(!plugin.restore(bad),"refused before preparation");
        std::cout<<"REFUSED before preparation: "<<npl::Editor::errorText(plugin.processor.status())<<"\n";
        if(model==&otherRate)check(plugin.processor.status().error==juce::String::fromUTF8("Fréquence NAM incompatible : la chaîne tourne à 48 kHz."),
            "the engine's reason in the plugin's language");
        juce::MemoryBlock saved;plugin.processor.getStateInformation(saved);
        check(saved.getSize()==good.size() && std::memcmp(saved.getData(),good.data(),good.size())==0,"the saved state is still the good one");
        plugin.prepare(48000);
        check(same(plugin.render(input),expected),"once prepared, the good package plays");
    }
}

void variableBlocksGiveTheSameSound() {
    std::cout<<"TEST blocks of any size up to the host's maximum give the same sound\n";
    // The plugin hands the engine at most 8192 frames at a time: these are the engine's blocks.
    const std::vector<int> host{1,7,97,16384,13,441,8193,2048,64};
    const std::vector<size_t> engine{1,7,97,8192,8192,13,441,8192,1,2048,64};
    for(double rate:{48000.0,96000.0,44100.0}) {
        const auto input=guitar(rate,2);
        Plugin a(scratch("var-a"));a.prepare(rate);a.restore(fixturePackage());
        Plugin b(scratch("var-b"));b.prepare(rate);b.restore(fixturePackage());
        const auto steady=a.render(input,{512}),varied=b.render(input,host);
        check(same(varied,engineDll().render(rate,fixturePlan(scratch("var-reference")),input,engine)),"the engine's sound for the same blocks");
        double worst=0;
        for(size_t i=0;i<input.size();++i)worst=std::max({worst,double(std::abs(steady.left[i]-varied.left[i])),double(std::abs(steady.right[i]-varied.right[i]))});
        std::cout<<"BLOCKS rate="<<rate<<" largest difference between steady and varied blocks "<<worst<<"\n";
        // At 44.1 kHz the engine's resampler, between two non-multiple rates, rounds differently
        // with the block partition (measured: 7.3e-12 between blocks of 512 and of 8192). Between
        // whole-ratio rates and at 48 kHz, the sound is bit for bit the same.
        if(std::fmod(std::max(rate,48000.0),std::min(rate,48000.0))==0)check(same(steady,varied),"bit for bit the same sound");
        else check(worst<1e-9,"the same sound to rounding (below -180 dBFS)");
    }
}

void processingTakesNoLockAndAllocatesNothing() {
    std::cout<<"TEST processing takes no lock and allocates nothing, a new package arriving meanwhile\n";
    Plugin plugin(scratch("rt"));plugin.prepare(48000,512);plugin.restore(fixturePackage());
    const auto input=guitar(48000,.5);
    juce::AudioBuffer<float> buffer(2,512);juce::MidiBuffer midi;
    // Half a second of sound processed on another thread while this one holds the plugin's locks
    // and the engine's: a lock taken would hold the processing back past the ceiling.
    struct Held { std::function<void()> run; } held;
    std::promise<unsigned long long> processed;auto counted=processed.get_future();
    std::thread processing;bool finished=false;
    held.run=[&] {
        processing=std::thread([&] {
            unsigned long long allocations=0;
            for(size_t offset=0;offset+512<=input.size();offset+=512) {
                std::copy_n(input.data()+offset,512,buffer.getWritePointer(0));
                namplivi::AllocationScope scope;plugin.processor.processBlock(buffer,midi);allocations+=namplivi::allocations+namplivi::deallocations;
            }
            processed.set_value(allocations);
        });
        finished=counted.wait_for(std::chrono::seconds(10))==std::future_status::ready;
    };
    plugin.processor.holdingLocksForTests([&] {
        check(namplivi_hold_control(plugin.processor.engineHandle(),[](void* context) {static_cast<Held*>(context)->run();},&held)==NAMPLIVI_OK,"locks held");
    });
    // The locks released, the processing ends in any case.
    processing.join();
    check(finished,"processing went on while the plugin's and the engine's locks were held");
    check(counted.get()==0,"no allocation in processBlock");
    // A new package published while the audio runs: the swap happens on the audio thread.
    std::atomic<bool> done{false};
    std::thread publisher([&] {for(int i=0;i<4;++i)plugin.restore(fixturePackage());done=true;});
    unsigned long long allocations=0;size_t offset=0;
    while(!done) {
        std::copy_n(input.data()+(offset%(input.size()-512)),512,buffer.getWritePointer(0));offset+=512;
        namplivi::AllocationScope scope;plugin.processor.processBlock(buffer,midi);allocations+=namplivi::allocations+namplivi::deallocations;
    }
    publisher.join();
    check(allocations==0,"no allocation in processBlock while plans change");
    NampliviTelemetry telemetry{};check(namplivi_poll(plugin.processor.engineHandle(),&telemetry,sizeof(telemetry))==NAMPLIVI_OK,"poll");
    check(telemetry.rtAllocations==0 && telemetry.faults==0,"the engine saw no allocation and no fault");
}

void announcedLatencyIsTheMeasuredOne() {
    std::cout<<"TEST the latency announced to the host is the one measured, at 44.1, 48 and 96 kHz\n";
    const auto empty=makePackage(Json::array(),{});
    for(double rate:{44100.0,48000.0,96000.0}) {
        Plugin plugin(scratch("latency"));plugin.prepare(rate);check(plugin.restore(empty),"empty chain");
        const long announced=plugin.processor.getLatencySamples();
        // Band-limited impulses at many phases: the boundary passes nothing above 24 kHz.
        constexpr size_t Phases=32,Spacing=4096;constexpr long Half=64;
        std::vector<float> pulse(2*Half+1);
        for(long j=-Half;j<=Half;++j) {
            const double cutoff=2*20000/rate,x=cutoff*j,window=.42+.5*std::cos(Pi*j/Half)+.08*std::cos(2*Pi*j/Half);
            pulse[static_cast<size_t>(j+Half)]=static_cast<float>(.5*cutoff*(j==0 ? 1 : std::sin(Pi*x)/(Pi*x))*window);
        }
        const size_t warm=static_cast<size_t>(rate);
        std::vector<float> input(warm+Phases*Spacing+Spacing,0.f);
        for(size_t k=0;k<Phases;++k)std::copy(pulse.begin(),pulse.end(),input.begin()+static_cast<long>(warm+k*Spacing+k)-Half);
        const auto output=plugin.render(input,{441,97,8192}).left;
        long sum=0,low=LONG_MAX,high=LONG_MIN;
        for(size_t k=0;k<Phases;++k) {
            const size_t at=warm+k*Spacing+k;size_t peak=at;
            for(size_t i=at;i<at+Spacing-Phases;++i)if(std::abs(output[i])>std::abs(output[peak]))peak=i;
            const long deviation=static_cast<long>(peak-at)-announced;
            sum+=deviation;low=std::min(low,deviation);high=std::max(high,deviation);
        }
        std::cout<<"LATENCY rate="<<rate<<" announced="<<announced<<" deviation "<<low<<".."<<high<<"\n";
        check(announced>0,"a latency is announced");
        check(low>=-1 && high<=1 && std::lround(double(sum)/Phases)==0,"announced latency is the impulses' mean delay");
        if(rate==48000)check(low==0 && high==0 && announced==long(npl::Processor::ChainBlock),"at 48 kHz exactly the chain block");
        plugin.restore(fixturePackage());
        check(plugin.processor.getLatencySamples()==announced,"loading a chain does not change it");
    }
}

void offlineRenderRightAfterRestoreDoesNotStartWithSilence() {
    std::cout<<"TEST an offline render started right after the restore does not start with silence\n";
    const auto input=guitar(48000,.5);
    const auto reference=engineDll().render(48000,fixturePlan(scratch("offline-reference")),input);
    for(bool restoreFirst:{false,true}) {
        Plugin plugin(scratch("offline"));plugin.processor.setNonRealtime(true);
        if(restoreFirst)plugin.restore(fixturePackage());
        plugin.prepare(48000);
        if(!restoreFirst)plugin.restore(fixturePackage());
        const auto rendered=plugin.render(input,{4096});
        check(same(rendered,reference),"the render is the engine's from its first sample");
        const auto latency=static_cast<size_t>(plugin.processor.getLatencySamples());
        double early=0;for(size_t i=latency;i<latency+480;++i)early=std::max(early,double(std::abs(rendered.left[i])));
        check(early>1e-3,"sound within 10 ms of the latency");
    }
}

void hostParametersActInDecibels() {
    std::cout<<"TEST the input gain and the output volume act, in dB, and read in dB\n";
    Plugin plugin(scratch("params"));plugin.prepare(48000);plugin.restore(makePackage(Json::array(),{}));
    check(plugin.processor.getParameters().size()==2,"two host parameters");
    auto* input=plugin.processor.parameters.getParameter(npl::Processor::InputGainId);
    auto* output=plugin.processor.parameters.getParameter(npl::Processor::OutputVolumeId);
    check(input->getName(64)==juce::String::fromUTF8("Gain d’entrée") && output->getName(64)=="Volume de sortie","names");
    check(input->getText(input->getDefaultValue(),64)=="0,0 dB","default 0 dB, read with its unit and the French separator");
    check(plugin.processor.parameters.getRawParameterValue(npl::Processor::InputGainId)->load()==0.f,"the default is exactly 0 dB");
    check(input->getText(input->convertTo0to1(-60.f),64)=="-60,0 dB" && input->getText(input->convertTo0to1(24.f),64)=="24,0 dB","bounds");
    check(std::abs(input->convertFrom0to1(input->getValueForText("-6,5 dB"))+6.5f)<1e-4f,"typed value, either separator");
    const std::vector<float> tone(48000,.25f);
    auto ratio=[&] {const auto out=plugin.render(tone).left;return double(out.back())/.25;};
    check(std::abs(ratio()-1)<1e-6,"unity at 0 dB");
    input->setValueNotifyingHost(input->convertTo0to1(-6.f));
    check(std::abs(20*std::log10(ratio())+6)<1e-3,"input gain -6 dB");
    output->setValueNotifyingHost(output->convertTo0to1(-12.f));
    check(std::abs(20*std::log10(ratio())+18)<1e-3,"output volume -12 dB on top");
}

void stereoInputIsTakenAsItsMean() {
    std::cout<<"TEST a stereo input is taken as the mean of its two channels\n";
    const auto left=guitar(48000,1);std::vector<float> right(left.size()),mean(left.size());
    for(size_t i=0;i<left.size();++i) {right[i]=left[(i*7)%left.size()]*.5f;mean[i]=(left[i]+right[i])*.5f;}
    Plugin stereo(scratch("stereo"),juce::AudioChannelSet::stereo());stereo.prepare(48000);stereo.restore(fixturePackage());
    Plugin mono(scratch("mono"));mono.prepare(48000);mono.restore(fixturePackage());
    check(same(stereo.render(left,{512},&right),mono.render(mean)),"stereo plays as its mean");
    Plugin layouts(scratch("layouts"));
    juce::AudioProcessor::BusesLayout bad;bad.inputBuses.add(juce::AudioChannelSet::mono());bad.outputBuses.add(juce::AudioChannelSet::mono());
    check(!layouts.processor.checkBusesLayoutSupported(bad),"the output is always stereo");
}

// The fixture's chain, a stereo impulse response and a parallel section among its blocks, in a
// package that takes its input as `mode` says.
std::string fixtureWithInputMode(const std::string& mode) {
    const auto fixture=fixturePackage();
    const auto state=npl::readState(fixture.data(),fixture.size());
    std::vector<std::string> files;for(const auto& file:state.files)files.push_back(file.bytes);
    return makePackage(state.plan,files,1,mode);
}

void inputModesTakeTheStereoInputAsChosen() {
    std::cout<<"TEST each input mode takes a stereo input as chosen, a mono input as it is, and is no host parameter\n";
    const auto left=guitar(48000,1);std::vector<float> right(left.size()),mean(left.size());
    for(size_t i=0;i<left.size();++i) {right[i]=left[(i*7)%left.size()]*.5f;mean[i]=(left[i]+right[i])*.5f;}
    auto mono=[&](const std::vector<float>& input) {
        Plugin plugin(scratch("modes-mono"));plugin.prepare(48000);check(plugin.restore(fixturePackage()),"mono reference");
        return plugin.render(input);
    };
    auto stereo=[&](const std::string& mode,const std::vector<float>& l,const std::vector<float>& r) {
        Plugin plugin(scratch("modes-stereo"),juce::AudioChannelSet::stereo());plugin.prepare(48000);
        check(plugin.restore(fixtureWithInputMode(mode)),mode+" restored: "+plugin.processor.status().error.toStdString());
        return plugin.render(l,{512},&r);
    };
    const auto ofLeft=mono(left),ofRight=mono(right);
    check(same(stereo("average",left,right),mono(mean)),"average plays the mean");
    const auto both=stereo("average",left,left);
    check(same(both,ofLeft) && rms(both.left)>1e-3,"average keeps the level of a signal on both channels");
    check(same(stereo("left",left,right),ofLeft),"left only ignores the right channel");
    check(same(stereo("right",left,right),ofRight),"right only ignores the left channel");
    const auto dual=stereo("dualMono",left,right);
    check(same({dual.left,dual.left},{ofLeft.left,ofLeft.left}),"dual mono: the left output is the chain's left of the left channel");
    check(same({dual.right,dual.right},{ofRight.right,ofRight.right}),"dual mono: the right output is the chain's right of the right channel");
    for(const std::string mode:{"left","right","dualMono"}) {
        Plugin plugin(scratch("modes-mono-bus"));plugin.prepare(48000);check(plugin.restore(fixtureWithInputMode(mode)),"mono bus restore");
        check(same(plugin.render(left),ofLeft),"a mono input ignores the mode "+mode);
    }
    Plugin refused(scratch("modes-refused"));refused.prepare(48000);
    check(!refused.restore(fixtureWithInputMode("surround")),"an unknown mode is refused");
    Plugin plugin(scratch("modes-params"),juce::AudioChannelSet::stereo());
    plugin.restore(fixtureWithInputMode("dualMono"));
    check(plugin.processor.getParameters().size()==2,"the mode is no host parameter");
    for(auto* parameter:plugin.processor.getParameters())
        check(!parameter->getName(64).containsIgnoreCase("mode"),"no host parameter named after the mode");
}

void theWindowIsReadWithTheKeyboard() {
    std::cout<<"TEST the window's controls are named, reached with Tab, and say the state; the errors field exists only with an error\n";
    Plugin plugin(scratch("window"));plugin.prepare(48000);
    std::unique_ptr<juce::AudioProcessorEditor> created(plugin.processor.createEditor());
    auto& editor=dynamic_cast<npl::Editor&>(*created);
    auto pump=[&] {plugin.processor.dispatchPendingMessages();};
    auto tabOrder=[&] {return editor.createKeyboardFocusTraverser()->getAllComponents(&editor);};
    auto named=[&](const std::vector<juce::Component*>& controls) {
        for(auto* control:controls) {
            check(control->getTitle().isNotEmpty() && control->getWantsKeyboardFocus() && control->isVisible(),"named and focusable");
            check(control->isAccessible(),"exposed to the screen reader");
        }
    };
    const std::vector<juce::Component*> calm{&editor.edit,&editor.state},troubled{&editor.edit,&editor.state,&editor.errors};
    std::cout<<"WINDOW button="<<editor.edit.getTitle()<<" | "<<editor.state.getTitle()<<": "<<editor.state.getText()
        <<" | errors field: "<<(editor.errors.isVisible() ? "shown" : "hidden")<<"\n";
    check(tabOrder()==calm,"just after the insertion, Tab goes button, state, and nothing else");
    named(calm);
    // A hidden component is left out of the window's accessibility tree as well as of Tab.
    check(!editor.errors.isVisible(),"no errors field");
    check(editor.state.getText()==juce::String::fromUTF8("Aucun projet chargé."),"nothing loaded yet, and nothing about the link");
    plugin.restore(fixturePackage());pump();
    check(editor.state.getText()==juce::String::fromUTF8("Projet : chaîne d'essai."),"the project");
    check(tabOrder()==calm,"a loaded project is no error");
    // No application answers, and none is launched: the window says so.
    plugin.processor.setDiscoveryFile(scratch("window-channel").getChildFile("channel.json"));
    plugin.processor.setApplication({});
    editor.edit.onClick();
    for(int i=0;i<200 && npl::Editor::errorText(plugin.processor.status()).isEmpty();++i)
        std::this_thread::sleep_for(std::chrono::milliseconds(10));
    pump();
    std::cout<<"WINDOW after the button, no application: "<<editor.state.getText()<<" | "<<editor.errors.getTitle()<<": "<<editor.errors.getText()<<"\n";
    check(editor.state.getText()==juce::String::fromUTF8("Projet : chaîne d'essai."),"a failed link leaves the state as it was");
    check(tabOrder()==troubled,"an error: Tab goes button, state, errors");
    named(troubled);
    check(editor.errors.getText()==juce::String::fromUTF8("L’application Namplivi ne répond pas."),"why, in plain words");
    auto bad=fixturePackage();bad[bad.size()/2]^=0x10;plugin.restore(bad);pump();
    std::cout<<"WINDOW after a damaged package: "<<editor.errors.getText()<<"\n";
    check(editor.errors.getText().startsWith(juce::String::fromUTF8("Paquet d’état abîmé")),"the error in plain words");
    check(tabOrder()==troubled,"the errors field still there");
}

void theFieldsGiveTheirTextAsAReadOnlyValue() {
    std::cout<<"TEST the State and Errors fields give the screen reader their name, and their text as a read-only value that follows it\n";
    Plugin plugin(scratch("window-value"));plugin.prepare(48000);
    std::unique_ptr<juce::AudioProcessorEditor> created(plugin.processor.createEditor());
    auto& editor=dynamic_cast<npl::Editor&>(*created);
    // A component has an accessibility handler only in a window: a hidden one, never shown.
    editor.addToDesktop(0);
    auto pump=[&] {plugin.processor.dispatchPendingMessages();};
    auto exposed=[&](juce::TextEditor& field,const char* name,const juce::String& text,const std::string& when) {
        auto* handler=field.getAccessibilityHandler();
        check(handler!=nullptr,when+": "+name+" exposed");
        auto* value=handler->getValueInterface();
        check(value!=nullptr,when+": "+name+" has a value");
        std::cout<<"VALUE "<<when<<": "<<handler->getTitle()<<" = "<<value->getCurrentValueAsString()<<"\n";
        check(handler->getTitle()==juce::String::fromUTF8(name),when+": "+name+" keeps its name");
        check(value->isReadOnly(),when+": "+name+" read-only");
        check(value->getCurrentValueAsString()==text && field.getText()==text,when+": "+name+" gives the text it shows");
        check(handler->getTextInterface()!=nullptr && handler->getTextInterface()->getText({0,text.length()})==text,
            when+": "+name+" still read word by word");
    };
    exposed(editor.state,"État",juce::String::fromUTF8("Aucun projet chargé."),"inserted");
    plugin.restore(fixturePackage());pump();
    exposed(editor.state,"État",juce::String::fromUTF8("Projet : chaîne d'essai."),"loaded");
    plugin.processor.setDiscoveryFile(scratch("window-value-channel").getChildFile("channel.json"));
    plugin.processor.setApplication({});
    editor.edit.onClick();
    for(int i=0;i<200 && npl::Editor::errorText(plugin.processor.status()).isEmpty();++i)
        std::this_thread::sleep_for(std::chrono::milliseconds(10));
    pump();
    exposed(editor.errors,"Erreurs",juce::String::fromUTF8("L’application Namplivi ne répond pas."),"no application");
    editor.removeFromDesktop();
}

void theWindowKeepsF6() {
    std::cout<<"TEST the window keeps F6 and Shift+F6, and leaves the host its other keys\n";
    Plugin plugin(scratch("window-f6"));plugin.prepare(48000);
    std::unique_ptr<juce::AudioProcessorEditor> created(plugin.processor.createEditor());
    auto& editor=dynamic_cast<npl::Editor&>(*created);
    using juce::KeyPress;using juce::ModifierKeys;
    // Outside a host, the window has no list of plugins to give the focus to: the key is kept all
    // the same.
    check(editor.keyPressed(KeyPress(KeyPress::F6Key)),"F6 is kept");
    check(editor.keyPressed(KeyPress(KeyPress::F6Key,ModifierKeys::shiftModifier,0)),"Shift+F6 is kept");
    check(!editor.keyPressed(KeyPress(KeyPress::F6Key,ModifierKeys::ctrlModifier,0)),"Ctrl+F6 is the host's");
    check(!editor.keyPressed(KeyPress(KeyPress::F5Key)),"F5 is the host's");
    check(!editor.keyPressed(KeyPress(KeyPress::spaceKey)),"Space is the host's");
}

// An application as the plugin meets it: a listener on the loopback address, its port and token in
// a discovery file, answering the plugin's first message with `answer`.
struct FakeApplication {
    juce::StreamingSocket listener;
    juce::File discovery;
    std::unique_ptr<juce::StreamingSocket> connection;
    npl::Message hello;
    explicit FakeApplication(const juce::File& folder) : discovery(folder.getChildFile("channel.json")) {
        check(listener.createListener(0,"127.0.0.1"),"listening");
        discovery.replaceWithText(Json{{"port",listener.getBoundPort()},{"token","jeton"},{"process",1}}.dump());
    }
    // Waits for the plugin, reads its first message and answers it.
    void admit(const Json& answer) {
        check(listener.waitUntilReady(true,10000)==1,"the plugin connects");
        connection.reset(listener.waitForNextConnection());check(connection!=nullptr,"connection");
        check(npl::readFrame(*connection,hello,10000),"the plugin's first message");
        npl::writeFrame(*connection,{answer,{}});
    }
};

// Waits until the window's texts satisfy `done`, pumping the window's messages.
template<class F> void waitWindow(Plugin& plugin,F&& done) {
    for(int i=0;i<500 && !done(plugin.processor.status());++i)std::this_thread::sleep_for(std::chrono::milliseconds(10));
    plugin.processor.dispatchPendingMessages();
    check(done(plugin.processor.status()),"the window's texts changed in time");
}

void theWindowSaysWhenTheApplicationIsLinked() {
    std::cout<<"TEST the window says when the application is linked, and the plugin says who it is\n";
    Plugin plugin(scratch("linked"));plugin.prepare(48000);check(plugin.restore(fixturePackage()),"restored");
    FakeApplication application(scratch("linked-channel"));
    plugin.processor.setDiscoveryFile(application.discovery);plugin.processor.setApplication({});
    plugin.processor.editRequested();
    waitWindow(plugin,[](const npl::Status& s) {return s.link==juce::String::fromUTF8("Connexion à l’application…");});
    check(npl::Editor::stateText(plugin.processor.status())==juce::String::fromUTF8("Projet : chaîne d'essai. Connexion à l’application…"),
        "the state line while linking");
    application.admit({{"type","welcome"},{"protocol",npl::Protocol}});
    waitWindow(plugin,[](const npl::Status& s) {return s.link==juce::String::fromUTF8("Application reliée.");});
    const auto& hello=application.hello;
    std::cout<<"HELLO "<<hello.body.dump()<<" package "<<hello.attachment.size()<<" bytes\n";
    check(hello.body["type"]=="hello" && hello.body["protocol"]==npl::Protocol && hello.body["token"]=="jeton","the first message, with the token");
    check(hello.body["instance"]=="fixture-instance","the instance's identifier, from its package");
    check(hello.attachment==fixturePackage(),"its package");
    // In a DAW the host holds the device: the plugin compiles no ASIO nor Core Audio device of its
    // own and does not say it has one.
    check((hello.body["features"].get<uint32_t>() & (NAMPLIVI_FEATURE_ASIO|NAMPLIVI_FEATURE_COREAUDIO))==0,"the plugin says it has no device of its own");
    check(std::unique_ptr<juce::AudioIODeviceType>(juce::AudioIODeviceType::createAudioIODeviceType_ASIO())==nullptr,"the plugin compiles no ASIO");
    check(npl::Editor::stateText(plugin.processor.status())==juce::String::fromUTF8("Projet : chaîne d'essai. Application reliée."),"the state line");
    application.connection.reset();
    waitWindow(plugin,[](const npl::Status& s) {return s.link.isEmpty();});
    check(npl::Editor::stateText(plugin.processor.status())==juce::String::fromUTF8("Projet : chaîne d'essai."),
        "the application closed, the state says nothing more of the link");
    check(npl::Editor::errorText(plugin.processor.status()).isEmpty(),"a closed application is no error");
}

#if JUCE_MAC
// An application bundle whose executable, a shell script, runs `script`.
juce::File scriptBundle(const juce::File& folder,const juce::String& script) {
    const auto bundle=folder.getChildFile("Namplivi.app");
    const auto executable=bundle.getChildFile("Contents/MacOS/namplivi");
    check(executable.getParentDirectory().createDirectory().wasOk(),"the bundle's folders");
    bundle.getChildFile("Contents/Info.plist").replaceWithText(R"(<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
<key>CFBundleIdentifier</key><string>com.namplivi.plugin-tests.application</string>
<key>CFBundleExecutable</key><string>namplivi</string>
<key>CFBundlePackageType</key><string>APPL</string>
</dict></plist>
)");
    // Unix line endings: with JUCE's default CRLF, launchd finds no "/bin/sh\r" to run.
    executable.replaceWithText("#!/bin/sh\n"+script+"\n",false,false,"\n");
    check(executable.setExecutePermission(true),"the script made executable");
    return bundle;
}

void theApplicationIsFoundByItsRecordedPathOtherwiseByItsIdentifier() {
    std::cout<<"TEST on the Mac the plugin finds the application at the path recorded for it, otherwise by its bundle identifier\n";
    const auto folder=scratch("find");
    const auto recorded=scriptBundle(folder,"exit 0");
    const auto finder=juce::File("/System/Library/CoreServices/Finder.app");
    check(npl::findApplication(recorded.getFullPathName(),"com.apple.finder")==recorded,"the recorded application first");
    check(npl::findApplication(folder.getChildFile("Gone.app").getFullPathName(),"com.apple.finder")==finder,
        "a recorded application that is gone: the one of that identifier");
    check(npl::findApplication({},"com.apple.finder")==finder,"nothing recorded: the one of that identifier");
    check(npl::findApplication({},"com.namplivi.plugin-tests.nothing")==juce::File(),"none of either: no application");
}

void aFoundApplicationBundleIsLaunchedAndLinked() {
    std::cout<<"TEST on the Mac the plugin launches the application bundle when none answers, and links to it\n";
    const auto folder=scratch("launch");
    Plugin plugin(folder.getChildFile("cache"));plugin.prepare(48000);check(plugin.restore(fixturePackage()),"restored");
    FakeApplication application(folder);
    // The discovery file appears only once the bundle has run.
    const auto written=folder.getChildFile("written.json");
    check(application.discovery.moveFileTo(written),"the discovery file put aside");
    const auto bundle=scriptBundle(folder,"cp '"+written.getFullPathName()+"' '"+application.discovery.getFullPathName()+"'");
    plugin.processor.setDiscoveryFile(application.discovery);plugin.processor.setApplication(bundle);
    plugin.processor.editRequested();
    application.admit({{"type","welcome"},{"protocol",npl::Protocol}});
    waitWindow(plugin,[](const npl::Status& s) {return s.link==juce::String::fromUTF8("Application reliée.");});
    check(application.hello.body["token"]=="jeton","the launched application's discovery file read");
}
#endif

void theTrackNameFollowsTheHost() {
    std::cout<<"TEST the track's name goes in the first message, and a new name in the telemetry that follows\n";
    Plugin plugin(scratch("track"));plugin.prepare(48000);check(plugin.restore(fixturePackage()),"restored");
    juce::AudioProcessor::TrackProperties properties;properties.name=juce::String("Rythmique");
    plugin.processor.updateTrackProperties(properties);
    FakeApplication application(scratch("track-channel"));
    plugin.processor.setDiscoveryFile(application.discovery);plugin.processor.setApplication({});
    plugin.processor.editRequested();
    application.admit({{"type","welcome"},{"protocol",npl::Protocol}});
    check(application.hello.body["track"]=="Rythmique","the track's name in the first message");
    properties.name=juce::String("Solo");plugin.processor.updateTrackProperties(properties);
    // Telemetry goes out every 250 ms: within two seconds, one carries the new name.
    npl::Message message;bool renamed=false;
    const auto until=std::chrono::steady_clock::now()+std::chrono::seconds(2);
    while(!renamed && std::chrono::steady_clock::now()<until && npl::readFrame(*application.connection,message,2000))
        renamed=message.body.value("type",std::string())=="telemetry" && message.body["track"]=="Solo";
    check(renamed,"the new name in the telemetry");
}

void anApplicationOfAnotherProtocolIsRefusedAndTheSoundGoesOn() {
    std::cout<<"TEST an application of another protocol version is refused, the window says so, the sound goes on\n";
    const auto input=guitar(48000,2);
    const std::vector<float> head(input.begin(),input.begin()+48000),tail(input.begin()+48000,input.end());
    Plugin untouched(scratch("refused-ref"));untouched.prepare(48000);untouched.restore(fixturePackage());
    untouched.render(head);const auto expected=untouched.render(tail);
    Plugin plugin(scratch("refused"));plugin.prepare(48000);plugin.restore(fixturePackage());plugin.render(head);
    FakeApplication application(scratch("refused-channel"));
    plugin.processor.setDiscoveryFile(application.discovery);plugin.processor.setApplication({});
    plugin.processor.editRequested();
    application.admit({{"type","refused"},{"protocol",npl::Protocol+1}});
    waitWindow(plugin,[](const npl::Status& s) {return s.linkError.isNotEmpty();});
    const auto status=plugin.processor.status();
    std::cout<<"REFUSED "<<npl::Editor::stateText(status)<<" | "<<npl::Editor::errorText(status)<<"\n";
    check(npl::Editor::errorText(status)==juce::String::fromUTF8(
        "L’application Namplivi (protocole 3) ne peut pas se relier à ce plugin (protocole 2) : installez le plugin et l’application à la même version."),
        "the refusal in plain words");
    check(npl::Editor::stateText(status)==juce::String::fromUTF8("Projet : chaîne d'essai."),"the state says nothing of the refused link");
    check(same(plugin.render(tail),expected),"the sound goes on, unchanged");
}

// What the plugin tells its host, as the VST3 wrapper hears it: a change of the state the host saves.
struct HostListener final : juce::AudioProcessorListener {
    std::atomic<int> sessionChanges{0};
    void audioProcessorParameterChanged(juce::AudioProcessor*,int,float) override {}
    void audioProcessorChanged(juce::AudioProcessor*,const ChangeDetails& details) override {
        if(details.nonParameterStateChanged)++sessionChanges;
    }
};

void parameterValues(const Json& nodes,Json& into) {
    for(const auto& node:nodes) {
        into.push_back({{"id",node["id"]},{"parameters",node.value("parameters",Json::object())}});
        if(node.contains("children"))parameterValues(node["children"],into);
    }
}

void everyChangeReceivedIsSignalledToTheHost() {
    std::cout<<"TEST every package the application sends is signalled to the host as a change of its session\n";
    const auto cache=scratch("session");
    Plugin plugin(cache);plugin.prepare(48000);
    HostListener host;plugin.processor.addListener(&host);
    check(plugin.restore(fixturePackage()),"restored");
    check(host.sessionChanges==0,"a state the host restores is no change of its session");
    FakeApplication application(scratch("session-channel"));
    plugin.processor.setDiscoveryFile(application.discovery);plugin.processor.setApplication({});
    plugin.processor.editRequested();
    application.admit({{"type","welcome"},{"protocol",npl::Protocol}});
    waitWindow(plugin,[](const npl::Status& s) {return s.link==juce::String::fromUTF8("Application reliée.");});
    int next=0;
    auto ask=[&](Json body,const std::string& attachment) {
        body["id"]=++next;
        npl::writeFrame(*application.connection,{body,attachment});
        npl::Message reply;
        for(int i=0;i<100;++i) {
            check(npl::readFrame(*application.connection,reply,10000),"the plugin answers");
            if(reply.body.value("type",std::string())=="reply" && reply.body.value("id",0)==next)return reply.body;
        }
        throw std::runtime_error("no reply to request "+std::to_string(next));
    };
    const auto published=ask({{"type","publish"}},fixturePackage());
    check(published.value("ok",false),"the publication is taken");
    check(host.sessionChanges==1,"a publication is a change of the session");
    Json values=Json::array();parameterValues(fixturePlan(cache),values);
    const auto updated=ask({{"type","parameters"},{"parameters",values}},fixturePackage());
    check(updated.value("ok",false) && updated.value("applied",false),"the values are applied");
    check(host.sessionChanges==2,"new values are a change of the session");
    auto damaged=fixturePackage();damaged[damaged.size()/2]^=0x10;
    check(!ask({{"type","publish"}},damaged).value("ok",true),"a damaged package is refused");
    check(host.sessionChanges==2,"a refused package changes nothing in the session");
    std::cout<<"SESSION CHANGES "<<host.sessionChanges<<"\n";
    plugin.processor.removeListener(&host);
}

void aMeasurementNamesThePluginsHostAsItsSource() {
    std::cout<<"TEST a measurement in the plugin names the plugin's host as its source\n";
    Plugin plugin(scratch("meter-source"));plugin.prepare(48000,512);check(plugin.restore(fixturePackage()),"restored");
    plugin.render(guitar(48000,.5));
    const auto handle=plugin.processor.engineHandle();
    NampliviParameterTelemetry parameters{};check(namplivi_parameter_poll(handle,&parameters,sizeof(parameters))==NAMPLIVI_OK,"parameters polled");
    const std::string block="11111111-1111-4111-8111-111111111111"; // The fixture's NAM block.
    uint64_t request=0;
    check(namplivi_nam_meter_start(handle,block.data(),static_cast<uint32_t>(block.size()),parameters.structureRevision,
        parameters.publishedSequence,&request)==NAMPLIVI_OK,"measurement started");
    plugin.render(guitar(48000,.1));
    uint32_t needed=0;check(namplivi_nam_meter_poll(handle,nullptr,0,&needed)==NAMPLIVI_BUFFER,"report size");
    std::string text(needed,'\0');check(namplivi_nam_meter_poll(handle,text.data(),needed,&needed)==NAMPLIVI_OK,"report");
    text.resize(needed-1);const auto report=Json::parse(text);
    std::cout<<"METER "<<report.dump()<<"\n";
    check(report.at("requestId")==request && report.at("sourceKind")==2,"the source is the plugin's host");
}

void theTelemetryFollowsTheHostRate() {
    std::cout<<"TEST the telemetry sent through the channel gives the host's rate, the boundary, the delay and the load, at 44.1 then 48 kHz\n";
    Plugin plugin(scratch("telemetry"));plugin.prepare(44100);check(plugin.restore(fixturePackage()),"restored");
    FakeApplication application(scratch("telemetry-channel"));
    plugin.processor.setDiscoveryFile(application.discovery);plugin.processor.setApplication({});
    plugin.processor.editRequested();
    application.admit({{"type","welcome"},{"protocol",npl::Protocol}});
    // The next telemetry whose rate the test accepts; the link sends one every period.
    auto next=[&](double rate) {
        for(int i=0;i<40;++i) {
            npl::Message message;check(npl::readFrame(*application.connection,message,10000),"a telemetry frame");
            if(message.body.value("type",std::string())=="telemetry" && message.body["rate"].is_object()
                && message.body["rate"]["deviceRate"]==rate)return message.body;
        }
        throw std::runtime_error("no telemetry at the host's rate");
    };
    plugin.render(guitar(44100,.5));
    for(double rate:{44100.0,48000.0}) {
        if(rate!=44100) {plugin.processor.releaseResources();plugin.prepare(rate);plugin.render(guitar(rate,.5));}
        const auto body=next(rate);
        std::cout<<"TELEMETRY "<<body.dump()<<"\n";
        const auto& r=body["rate"];const auto& t=body["telemetry"];
        check(r["chainRate"]==48000.0,"the chain at 48 kHz");
        check(r["boundaryActive"]==(rate==48000 ? 0 : 1),"the boundary active only away from 48 kHz");
        check(r["totalLatency"]==plugin.processor.getLatencySamples(),"the delay announced to the host");
        check(rate!=48000 || r["totalLatency"]==npl::Processor::ChainBlock,"at 48 kHz the chain block alone");
        check(t.is_object() && t["cpuLast"].is_number() && t["cpuMax"].is_number() && t["cpuMax"].get<double>()>0,"the load, measured");
    }
}

// A chain other than the fixture's, as the application publishes it after a paste: fir.nam alone.
std::string pastedPackage() {
    const auto fir=readFile(fixturesDir()/"models"/"fir.nam");
    return makePackage(Json::array({namBlock("pasted",fir)}),{fir});
}

// The plugin restored with the fixture, linked to `application`, then given `package` by it as a
// publication, which it takes.
void linkAndPublish(Plugin& plugin,FakeApplication& application,const std::string& package) {
    plugin.prepare(48000);check(plugin.restore(fixturePackage()),"restored");
    plugin.processor.setDiscoveryFile(application.discovery);plugin.processor.setApplication({});
    plugin.processor.editRequested();
    application.admit({{"type","welcome"},{"protocol",npl::Protocol}});
    waitWindow(plugin,[](const npl::Status& s) {return s.link==juce::String::fromUTF8("Application reliée.");});
    npl::writeFrame(*application.connection,{{{"type","publish"},{"id",1}},package});
    npl::Message reply;
    for(int i=0;i<100;++i) {
        check(npl::readFrame(*application.connection,reply,10000),"the plugin answers");
        if(reply.body.value("type",std::string())=="reply" && reply.body.value("id",0)==1)break;
    }
    check(reply.body.value("ok",false),"the publication is taken");
}

void theChainKeepsPlayingWhenTheApplicationLetsGo() {
    std::cout<<"TEST the chain the application sent plays on, sample for sample, once the application closes its link\n";
    const auto input=guitar(48000,2);
    const std::vector<float> head(input.begin(),input.begin()+48000),tail(input.begin()+48000,input.end());
    Plugin reference(scratch("let-go-ref"));reference.prepare(48000);check(reference.restore(pastedPackage()),"the pasted chain restored");
    reference.render(head);const auto expected=reference.render(tail);
    check(rms(expected.left)>1e-3,"the pasted chain sounds");
    Plugin plugin(scratch("let-go"));
    FakeApplication application(scratch("let-go-channel"));
    linkAndPublish(plugin,application,pastedPackage());
    plugin.render(head);
    // Ctrl+F4 on the instance's tab: the application closes its end of the link.
    application.connection.reset();
    waitWindow(plugin,[](const npl::Status& s) {return s.link.isEmpty();});
    check(same(plugin.render(tail),expected),"after the closing, the pasted chain's sound, unchanged");
}

void aLinkAgainSendsTheChainLastReceived() {
    std::cout<<"TEST linking again after the application closed its link sends the package last received, the pasted chain\n";
    Plugin plugin(scratch("again"));
    FakeApplication application(scratch("again-channel"));
    linkAndPublish(plugin,application,pastedPackage());
    application.connection.reset();
    waitWindow(plugin,[](const npl::Status& s) {return s.link.isEmpty();});
    plugin.processor.editRequested();
    application.admit({{"type","welcome"},{"protocol",npl::Protocol}});
    check(application.hello.body["type"]=="hello","the plugin's first message again");
    check(application.hello.attachment==pastedPackage(),"its package is the pasted chain's, not the one restored");
}

// The engine's load per block, its median over `seconds` of a stereo input through `package`,
// rendered one chain block at a time as the telemetry measures each call.
double medianLoad(const std::string& package,const char* name,double seconds) {
    Plugin plugin(scratch(name),juce::AudioChannelSet::stereo());plugin.prepare(48000,npl::Processor::ChainBlock);
    check(plugin.restore(package),std::string(name)+" restored");
    const auto left=guitar(48000,seconds);std::vector<float> right(left.rbegin(),left.rend());
    std::vector<double> loads;
    juce::AudioBuffer<float> buffer(2,npl::Processor::ChainBlock);juce::MidiBuffer midi;
    for(size_t offset=0;offset+npl::Processor::ChainBlock<=left.size();offset+=npl::Processor::ChainBlock) {
        std::copy_n(left.data()+offset,npl::Processor::ChainBlock,buffer.getWritePointer(0));
        std::copy_n(right.data()+offset,npl::Processor::ChainBlock,buffer.getWritePointer(1));
        plugin.processor.processBlock(buffer,midi);
        NampliviTelemetry telemetry{};check(namplivi_poll(plugin.processor.engineHandle(),&telemetry,sizeof(telemetry))==NAMPLIVI_OK,"poll");
        loads.push_back(telemetry.cpuLast);
    }
    std::nth_element(loads.begin(),loads.begin()+loads.size()/2,loads.end());
    return loads[loads.size()/2];
}

void dualMonoDoublesTheLoad() {
    std::cout<<"TEST in dual mono the load the telemetry carries is near double the load of the average\n";
    // NAM Core's standard WaveNet, whose cost outweighs the rest of the processing, as a real
    // model's does: the fixtures' small Linear models measured a ratio of 1.04. It names no rate.
    std::ifstream listed(fixturesDir()/"models"/"manifest.json");
    const auto upstream=Json::parse(listed)["my_model"]["path"].get<std::string>();
    const auto model=readFile(repository()/std::filesystem::path(std::u8string(upstream.begin(),upstream.end())));
    auto block=namBlock("standard",model);block["model"]["assumedSampleRate"]=48000;
    const auto average=medianLoad(makePackage(Json::array({block}),{model},1,"average"),"load-average",4);
    const auto dual=medianLoad(makePackage(Json::array({block}),{model},1,"dualMono"),"load-dual",4);
    std::cout<<"LOAD average "<<average<<", dual mono "<<dual<<", ratio "<<dual/average<<"\n";
    // Measured 2.18 to 2.24 over five runs, and 1.97 to 2.04 with two real amp models: halfway to
    // the chain run once (1) and run three times (3).
    check(dual/average>1.5 && dual/average<3,"dual mono runs the chain twice");
}

// The plugin driven by another process through its standard input and output, as a host drives
// it: the Rust tests play the engine contract's suite against it, through the channel. Commands,
// one line each: "edit"; "render <frames>" then the frames as raw floats, answered by the left
// channel; "protocol <n>", the version the plugin says it speaks from its next link on; "status", answered by the state line and the errors, one line each; "quit".
int hostForTests(const char* discovery) {
#ifdef _WIN32
    _setmode(_fileno(stdin),_O_BINARY);_setmode(_fileno(stdout),_O_BINARY);
#endif
    Plugin plugin(scratch(("host-"+std::to_string(GetCurrentProcessId())).c_str()));
    plugin.processor.setDiscoveryFile(juce::File(juce::String::fromUTF8(discovery)));
    plugin.processor.setApplication({});
    plugin.prepare(48000,npl::Processor::ChainBlock);
    std::string line;
    for(int c;(c=std::fgetc(stdin))!=EOF;) {
        if(c!='\n') {line.push_back(static_cast<char>(c));continue;}
        const auto command=line;line.clear();
        if(command=="quit")break;
        if(command=="edit") {plugin.processor.editRequested();std::fputs("ok\n",stdout);}
        else if(command.rfind("protocol ",0)==0) {
            plugin.processor.setProtocolForTests(static_cast<uint32_t>(std::stoul(command.substr(9))));std::fputs("ok\n",stdout);
        }
        else if(command=="status") {
            const auto status=plugin.processor.status();
            const auto text=(npl::Editor::stateText(status)+"\n"+npl::Editor::errorText(status)+"\n").toStdString();
            std::fwrite(text.data(),1,text.size(),stdout);
        } else if(command.rfind("render ",0)==0) {
            const auto frames=static_cast<size_t>(std::stoul(command.substr(7)));
            std::vector<float> input(frames);
            if(std::fread(input.data(),sizeof(float),frames,stdin)!=frames)return 1;
            const auto output=plugin.render(input,{static_cast<int>(npl::Processor::ChainBlock)}).left;
            std::fwrite(output.data(),sizeof(float),frames,stdout);
        } else {
            std::fputs("unknown\n",stdout);
        }
        std::fflush(stdout);
    }
    return 0;
}

void theLanguageIsTheApplications() {
    std::cout<<"TEST the plugin takes the application's language from the settings of its data folder, otherwise the system's\n";
    using npl::text::applicationLanguage;
    // The data folder the plugin reads is the application's own default one.
#ifdef _WIN32
    wchar_t local[MAX_PATH]{};
    check(GetEnvironmentVariableW(L"LOCALAPPDATA",local,MAX_PATH)>0,"Windows names the local application data");
    check(npl::dataFolder()==juce::File(juce::String(local)).getChildFile("Namplivi"),"the data folder is Namplivi in the local application data");
#else
    check(npl::dataFolder()==juce::File::getSpecialLocation(juce::File::userHomeDirectory).getChildFile("Library/Application Support/Namplivi"),
        "the data folder is Namplivi in the user's Application Support");
#endif
    const auto folder=scratch("language");
    auto settings=[&](const char* text) {folder.getChildFile("settings.txt").replaceWithText(text);};
    check(npl::text::languages()==std::vector<std::string>{"en","de","es","fr","it","ja","pt_BR"},"English and each catalogue of the application");
    settings("jaws_reading=off\nlanguage=en\n");
    check(applicationLanguage(folder,"fr-FR")=="en","the application's setting, English, over a French system");
    settings("language=fr\r\n");
    check(applicationLanguage(folder,"en-US")=="fr","the application's setting, French, over an English system");
    settings("language=pt_BR\n");
    check(applicationLanguage(folder,"fr-FR")=="pt_BR","a regional catalogue by its code");
    settings("jaws_reading=off\n");
    check(applicationLanguage(folder,"fr-FR")=="fr" && applicationLanguage(folder,"en-GB")=="en","no setting: the system's");
    folder.getChildFile("settings.txt").deleteFile();
    check(applicationLanguage(folder,"fr-CA")=="fr","no settings file in the data folder: the system's");
    check(applicationLanguage({},"fr-FR")=="fr" && applicationLanguage({},"de-DE")=="de","no data folder: the system's");
    check(applicationLanguage(folder.getChildFile("absent"),"fr-FR")=="fr","a data folder that does not exist: the system's");
    check(applicationLanguage({},"sv-SE")=="en" && applicationLanguage({},"")=="en","a language without catalogue, or none: English");
    // The application reads the session's display language from Windows itself
    // (platform::system_language): the plugin, through JUCE, must land on the same catalogue.
#ifdef _WIN32
    wchar_t name[LOCALE_NAME_MAX_LENGTH]{};
    check(LCIDToLocaleName(GetUserDefaultUILanguage(),name,LOCALE_NAME_MAX_LENGTH,0)>0,"Windows names the display language");
    const auto windows=juce::String(name).toStdString(),system=npl::text::systemLanguage();
    std::cout<<"LANGUAGE system "<<system<<", Windows "<<windows<<"\n";
    check(npl::text::choose({system})==npl::text::choose({windows}),"the system's language as the application finds it");
#else
    std::cout<<"LANGUAGE system "<<npl::text::systemLanguage()<<"\n";
#endif
}

void theTextsFollowTheLanguage() {
    std::cout<<"TEST the host parameters, the buses, the values and the window are in the instance's language, the identifiers the same\n";
    struct Expected { const char *language,*inputGain,*outputVolume,*input,*output,*value,*button,*state,*fresh,*damaged; };
    const Expected languages[]{
        {"en","Input gain","Output volume","Input","Output","-6.0 dB","Edit in Namplivi","State","No project loaded.","Damaged state package: "},
        {"fr","Gain d’entrée","Volume de sortie","Entrée","Sortie","-6,0 dB","Éditer dans Namplivi","État","Aucun projet chargé.","Paquet d’état abîmé : "}};
    std::vector<juce::String> identifiers;
    juce::MemoryBlock saved;
    for(const auto& expected:languages) {
        npl::Processor::setLanguageForTests(expected.language);
        Plugin plugin(scratch(expected.language));
        auto& processor=plugin.processor;
        auto* input=processor.parameters.getParameter(npl::Processor::InputGainId);
        auto* output=processor.parameters.getParameter(npl::Processor::OutputVolumeId);
        std::cout<<"TEXTS "<<expected.language<<": "<<input->getName(64)<<" | "<<output->getName(64)<<" | "<<processor.getBus(true,0)->getName()
            <<" | "<<processor.getBus(false,0)->getName()<<" | "<<input->getText(input->convertTo0to1(-6.f),64)<<"\n";
        check(input->getName(64)==juce::String::fromUTF8(expected.inputGain) && output->getName(64)==juce::String::fromUTF8(expected.outputVolume),
            std::string(expected.language)+": parameter names");
        check(processor.getBus(true,0)->getName()==juce::String::fromUTF8(expected.input) && processor.getBus(false,0)->getName()==juce::String::fromUTF8(expected.output),
            std::string(expected.language)+": bus names");
        check(input->getText(input->convertTo0to1(-6.f),64)==expected.value && output->getText(output->convertTo0to1(-6.f),64)==expected.value,
            std::string(expected.language)+": the value with the language's separator and its unit");
        for(const char* typed:{"-6,5","-6.5","-6,5 dB","-6.5 dB"})
            check(std::abs(input->convertFrom0to1(input->getValueForText(typed))+6.5f)<1e-4f,std::string(expected.language)+": typed "+typed);
        juce::String ids;
        for(auto* parameter:processor.getParameters())ids+=dynamic_cast<juce::AudioProcessorParameterWithID&>(*parameter).getParameterID()+" ";
        identifiers.push_back(ids);
        std::unique_ptr<juce::AudioProcessorEditor> created(processor.createEditor());
        auto& editor=dynamic_cast<npl::Editor&>(*created);
        check(editor.edit.getTitle()==juce::String::fromUTF8(expected.button) && editor.state.getTitle()==juce::String::fromUTF8(expected.state)
            && editor.state.getText()==juce::String::fromUTF8(expected.fresh) && !editor.errors.isVisible(),
            std::string(expected.language)+": the window");
        auto bad=fixturePackage();bad[bad.size()/2]^=0x10;plugin.restore(bad);
        check(processor.status().error.startsWith(juce::String::fromUTF8(expected.damaged)),std::string(expected.language)+": a refusal");
        // The session saved in the first language opens in the second: the host gives back the
        // state and each parameter's value by its identifier.
        if(saved.isEmpty()) {
            check(plugin.restore(fixturePackage()),"the fixture restored");
            input->setValueNotifyingHost(input->convertTo0to1(-6.f));
            processor.getStateInformation(saved);
        } else {
            processor.setStateInformation(saved.getData(),static_cast<int>(saved.getSize()));
            check(processor.status().project==juce::String::fromUTF8("chaîne d'essai") && processor.status().error.isEmpty(),"the session's chain, in another language");
        }
    }
    check(identifiers.size()==2 && identifiers[0]==identifiers[1] && identifiers[0]=="inputGain outputVolume ","the identifiers stay whatever the language");
    npl::Processor::setLanguageForTests("fr");
}

void pluginvalPasses() {
    std::cout<<"TEST pluginval passes at strictness 10\n";
    std::filesystem::path pluginval;
    if(const char* configured=std::getenv("PLUGINVAL"))pluginval=configured;
    else {
#ifdef _WIN32
        wchar_t found[MAX_PATH];
        if(SearchPathW(nullptr,L"pluginval.exe",nullptr,MAX_PATH,found,nullptr))pluginval=found;
        else if(std::filesystem::exists("C:/Program Files/pluginval/pluginval.exe"))pluginval="C:/Program Files/pluginval/pluginval.exe";
#else
        if(std::filesystem::exists("/Applications/pluginval.app/Contents/MacOS/pluginval"))pluginval="/Applications/pluginval.app/Contents/MacOS/pluginval";
#endif
    }
    if(pluginval.empty() || !std::filesystem::exists(pluginval)) {
        std::cout<<"SKIP pluginval: not found on PATH, at C:/Program Files/pluginval/pluginval.exe, or in PLUGINVAL\n";return;
    }
    // TARGET_FILE is the binary inside the bundle: <bundle>/Contents/x86_64-win/Namplivi.vst3, or
    // <bundle>/Contents/MacOS/Namplivi on macOS.
    const auto bundle=std::filesystem::path(std::u8string(reinterpret_cast<const char8_t*>(NAMPLIVI_PLUGIN_BINARY))).parent_path().parent_path().parent_path();
    juce::ChildProcess process;
    juce::StringArray arguments{juce::String(pluginval.wstring().c_str()),"--strictness-level","10","--validate",juce::String(bundle.wstring().c_str())};
    check(process.start(arguments),"pluginval started");
    const auto output=process.readAllProcessOutput();
    process.waitForProcessToFinish(600000);
    std::cout<<output<<"\n";
    const auto code=process.getExitCode();
    check(code==0,"pluginval exit code "+std::to_string(code)+", expected 0");
}
}

int main(int argc,char** argv) {
    juce::ScopedJuceInitialiser_GUI juce;
    // The tests' texts are French, whatever language the machine's application speaks.
    npl::Processor::setLanguageForTests("fr");
    if(argc==3 && std::string(argv[1])=="--host")return hostForTests(argv[2]);
    // The application the plugin would launch, for the tests of the development install script.
    if(argc==2 && std::string(argv[1])=="--registered-application") {
        std::cout<<npl::registeredApplication().getFullPathName()<<"\n";return 0;
    }
    try {
        const std::string suite=argc==3 && std::string(argv[1])=="--suite" ? argv[2] : "";
        auto run=[&](const char* name,void(*test)()) {if(suite.empty() || suite==name)test();};
        run("bit",restoredPackagePlaysLikeTheEngine);
        run("state",savedStateRestoresTheSameSound);
        run("damaged",damagedPackageIsRefusedAndTheSoundGoesOn);
        run("damaged",aPackageRestoredBeforePreparationIsCheckedInFull);
        run("blocks",variableBlocksGiveTheSameSound);
        run("realtime",processingTakesNoLockAndAllocatesNothing);
        run("latency",announcedLatencyIsTheMeasuredOne);
        run("offline",offlineRenderRightAfterRestoreDoesNotStartWithSilence);
        run("parameters",hostParametersActInDecibels);
        run("stereo",stereoInputIsTakenAsItsMean);
        run("modes",inputModesTakeTheStereoInputAsChosen);
        run("window",theWindowIsReadWithTheKeyboard);
        run("window",theWindowKeepsF6);
        run("window",theFieldsGiveTheirTextAsAReadOnlyValue);
        run("linked",theWindowSaysWhenTheApplicationIsLinked);
        run("refused",anApplicationOfAnotherProtocolIsRefusedAndTheSoundGoesOn);
#if JUCE_MAC
        run("find",theApplicationIsFoundByItsRecordedPathOtherwiseByItsIdentifier);
        run("find",aFoundApplicationBundleIsLaunchedAndLinked);
#endif
        run("track",theTrackNameFollowsTheHost);
        run("session",everyChangeReceivedIsSignalledToTheHost);
        run("telemetry",theTelemetryFollowsTheHostRate);
        run("telemetry",dualMonoDoublesTheLoad);
        run("closed",theChainKeepsPlayingWhenTheApplicationLetsGo);
        run("closed",aLinkAgainSendsTheChainLastReceived);
        run("meter",aMeasurementNamesThePluginsHostAsItsSource);
        run("language",theLanguageIsTheApplications);
        run("language",theTextsFollowTheLanguage);
        run("pluginval",pluginvalPasses);
        std::cout<<"PASS "<<(suite.empty() ? "all" : suite)<<"\n";
        return 0;
    } catch(const std::exception& e) {
        std::cout<<"FAIL "<<e.what()<<"\n";return 1;
    }
}
