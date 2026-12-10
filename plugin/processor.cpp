#include "processor.h"
#include "editor.h"
#include "rate_boundary.h"
#include "text.h"

namespace npl {
namespace {
std::string engineError() {
    uint32_t needed=0;namplivi_error(nullptr,0,&needed);
    std::string text(needed,'\0');
    if(needed==0 || namplivi_error(text.data(),needed,&needed)!=NAMPLIVI_OK)return tr("Engine error.");
    text.resize(needed-1);return text;
}
juce::String utf8(const std::string& text) { return juce::String::fromUTF8(text.c_str()); }
std::mutex languageLock;
float fromText(const juce::String& text) { return text.replaceCharacter(',','.').retainCharacters("+-.0123456789").getFloatValue(); }
// The values of every node of `plan`, the full snapshot namplivi_parameters takes: the plan carries them.
void collectParameters(const nlohmann::json& nodes,nlohmann::json& into) {
    if(!nodes.is_array())return;
    for(const auto& node:nodes) {
        if(!node.is_object() || !node.contains("id"))continue;
        into.push_back({{"id",node["id"]},{"parameters",node.value("parameters",nlohmann::json::object())}});
        if(node.contains("children"))collectParameters(node["children"],into);
    }
}
// Whether the engine takes `plan`, compiled in an engine of its own at the chain's rate, the rate
// every plan runs at whatever the host's: what prepareToPlay would refuse is refused now.
bool playable(const nlohmann::json& plan,uint32_t channels,std::string& failure) {
    uint64_t probe=0;
    if(namplivi_create(&probe)!=NAMPLIVI_OK) {failure=engineError();return false;}
    const auto text=plan.dump();
    const bool ok=namplivi_offline(probe,namplivi::ChainSampleRate,Processor::ChainBlock)==NAMPLIVI_OK && namplivi_input_channels(probe,channels)==NAMPLIVI_OK
        && namplivi_cancel(probe,1)==NAMPLIVI_OK && namplivi_plan(probe,text.data(),static_cast<uint32_t>(text.size()),1)==NAMPLIVI_OK;
    if(!ok)failure=engineError();
    namplivi_destroy(probe);
    return ok;
}
juce::File defaultCache() {
#if JUCE_WINDOWS
    return juce::File::getSpecialLocation(juce::File::windowsLocalAppData).getChildFile("Namplivi").getChildFile("Plugin cache");
#else
    return juce::File::getSpecialLocation(juce::File::userApplicationDataDirectory).getChildFile("Namplivi").getChildFile("Plugin cache");
#endif
}
}

// The language is read as each instance is made, before its first text: an instance inserted
// after the user changed the application's language takes the new one.
juce::AudioProcessor::BusesProperties Processor::buses() {
    {
        std::lock_guard lock(languageLock);
        const auto imposed=languageForTests();
        text::setLanguage(imposed.empty() ? text::applicationLanguage(dataFolder(),text::systemLanguage()) : imposed);
    }
    return BusesProperties().withInput(utf8(tr("Input")),juce::AudioChannelSet::stereo(),true)
        .withOutput(utf8(tr("Output")),juce::AudioChannelSet::stereo(),true);
}

juce::AudioProcessorValueTreeState::ParameterLayout Processor::layout() {
    // Each exposed parameter is a promise to the users' sessions: its identifier and its range stay.
    // Snapped to tenths by rounding: JUCE's own snapping, start plus a multiple of the step, puts
    // the default at 8.9e-7 dB, which is not unity gain.
    juce::NormalisableRange<float> range(-60.f,24.f,
        [](float start,float end,float normalised) {return start+normalised*(end-start);},
        [](float start,float end,float value) {return (value-start)/(end-start);},
        [](float start,float end,float value) {return juce::jlimit(start,end,std::round(value*10.f)/10.f);});
    range.interval=0.1f;
    // The separator of the instance's language, whatever language another instance takes later.
    auto decibels=[pattern=decimalPattern()](float value,int) {
        return utf8(decimal(juce::String(value,1).toStdString(),pattern))+" dB";
    };
    auto attributes=juce::AudioParameterFloatAttributes().withStringFromValueFunction(decibels).withValueFromStringFunction(fromText);
    juce::AudioProcessorValueTreeState::ParameterLayout result;
    result.add(std::make_unique<juce::AudioParameterFloat>(juce::ParameterID{InputGainId,1},utf8(tr("Input gain")),range,0.f,attributes));
    result.add(std::make_unique<juce::AudioParameterFloat>(juce::ParameterID{OutputVolumeId,1},utf8(tr("Output volume")),range,0.f,attributes));
    return result;
}

Processor::Processor()
    : juce::AudioProcessor(buses()),
      parameters(*this,nullptr,"Namplivi",layout()),cache(defaultCache()) {
    inputGain=parameters.getRawParameterValue(InputGainId);
    outputVolume=parameters.getRawParameterValue(OutputVolumeId);
    if(namplivi_create(&engine)!=NAMPLIVI_OK) {engine=0;current.error=juce::String::fromUTF8(engineError().c_str());}
    instance=juce::Uuid().toDashedString().toStdString();
}

Processor::~Processor() { if(engine)namplivi_destroy(engine); }

void Processor::setCacheFolder(const juce::File& folder) { std::lock_guard lock(control);cache=folder; }

Status Processor::status() const { std::lock_guard lock(statusLock);return current; }

void Processor::setStatus(std::function<void(Status&)> change) {
    {std::lock_guard lock(statusLock);change(current);}
    sendChangeMessage();
}

void Processor::editRequested() { link.edit(); }

uint32_t Processor::chainChannels(InputMode mode) const {
    // Two channels through the chain only when there are two: a mono input is taken as it is.
    return mode==InputMode::DualMono && getMainBusNumInputChannels()==2 ? 2 : 1;
}

bool Processor::publish(const nlohmann::json& next,InputMode mode,std::string& failure) {
    const auto wanted=++revision;
    const auto text=next.dump();
    const uint32_t channels=chainChannels(mode);
    if(namplivi_input_channels(engine,channels)!=NAMPLIVI_OK || namplivi_cancel(engine,wanted)!=NAMPLIVI_OK
        || namplivi_plan(engine,text.data(),static_cast<uint32_t>(text.size()),wanted)!=NAMPLIVI_OK) {
        failure=engineError();
        namplivi_cancel(engine,playing); // The plan still playing stays the one the engine wants.
        return false;
    }
    playing=wanted;
    inputMode.store(mode,std::memory_order_release);
    // A parameter sequence of its own, as the application's engine gets after each plan: the
    // application's measurements name the plan by it.
    auto values=nlohmann::json::array();collectParameters(next,values);
    const auto parameterText=values.dump();
    if(namplivi_parameters(engine,parameterText.data(),static_cast<uint32_t>(parameterText.size()),wanted)!=NAMPLIVI_OK) {
        failure=engineError();return false;
    }
    return true;
}

bool Processor::restore(const void* data,size_t size) {
    std::string failure;
    return restore(data,size,failure);
}

bool Processor::restore(const void* data,size_t size,std::string& failure) {
    std::lock_guard lock(control);
    nlohmann::json next;
    std::string id;
    juce::String name;
    auto mode=InputMode::Average;
    try {
        if(!engine)throw PackageError(tr("Engine unavailable."));
        const auto state=readState(data,size);
        next=planInCache(state,cache);
        name=juce::String::fromUTF8(state.name.c_str());
        id=state.instance;mode=state.inputMode;
    } catch(const std::exception& e) {failure=e.what();}
    // Prepared, the engine compiles the plan as it takes it; otherwise it is compiled apart, so that
    // a package is refused now rather than when the host prepares the plugin.
    if(failure.empty() && prepared)publish(next,mode,failure);
    else if(failure.empty())playable(next,chainChannels(mode),failure);
    if(!failure.empty()) {
        const auto text=juce::String::fromUTF8(failure.c_str());
        setStatus([&](Status& s) {s.error=text;});
        return false;
    }
    package.replaceAll(data,size);plan=std::move(next);planMode=mode;hasPlan=true;
    if(!prepared)inputMode.store(mode,std::memory_order_release);
    if(!id.empty())instance=id;
    setStatus([&](Status& s) {s.project=name;s.error={};});
    return true;
}

void Processor::prepareToPlay(double sampleRate,int) {
    std::lock_guard lock(control);
    audio=nullptr;prepared=false;
    const auto in=inputGain->load(),out=outputVolume->load();
    inputSmoothed.reset(sampleRate,.02);inputSmoothed.setCurrentAndTargetValue(juce::Decibels::decibelsToGain(in,-100.f));
    outputSmoothed.reset(sampleRate,.02);outputSmoothed.setCurrentAndTargetValue(juce::Decibels::decibelsToGain(out,-100.f));
    emergencyStep=static_cast<float>(1/(sampleRate*.005));emergencyGain=emergency ? 0.f : 1.f;
    NampliviRateInfo info{};
    if(!engine || namplivi_host_prepare(engine,sampleRate,ChainBlock)!=NAMPLIVI_OK || namplivi_host_audio(engine,&audio)!=NAMPLIVI_OK
        || namplivi_rate_info(engine,&info,sizeof(info))!=NAMPLIVI_OK) {
        audio=nullptr;
        const auto text=utf8(engine ? engineError() : tr("Engine unavailable."));
        setStatus([&](Status& s) {s.error=text;});
        setLatencySamples(0);return;
    }
    setLatencySamples(static_cast<int>(info.totalLatency));
    prepared=true;playing=0;
    std::string failure;
    if(hasPlan && !publish(plan,planMode,failure)) {
        const auto text=juce::String::fromUTF8(failure.c_str());
        setStatus([&](Status& s) {s.error=text;});
    }
}

void Processor::releaseResources() {
    std::lock_guard lock(control);
    if(engine)namplivi_stop(engine);
    audio=nullptr;prepared=false;
}

bool Processor::isBusesLayoutSupported(const BusesLayout& layouts) const {
    const auto input=layouts.getMainInputChannelSet();
    return layouts.getMainOutputChannelSet()==juce::AudioChannelSet::stereo()
        && (input==juce::AudioChannelSet::mono() || input==juce::AudioChannelSet::stereo());
}

// No lock, no allocation, no file: the engine's audio side is reached through a raw pointer.
void Processor::processBlock(juce::AudioBuffer<float>& buffer,juce::MidiBuffer&) {
    const int frames=buffer.getNumSamples(),inputs=getTotalNumInputChannels();
    if(!audio || buffer.getNumChannels()<2) {buffer.clear();return;}
    inputSmoothed.setTargetValue(juce::Decibels::decibelsToGain(inputGain->load(std::memory_order_relaxed),-100.f));
    outputSmoothed.setTargetValue(juce::Decibels::decibelsToGain(outputVolume->load(std::memory_order_relaxed),-100.f));
    const float* left=inputs>0 ? buffer.getReadPointer(0) : nullptr;
    const float* right=inputs>1 ? buffer.getReadPointer(1) : nullptr;
    const auto mode=inputMode.load(std::memory_order_acquire);
    // A mono input is taken as it is, whatever the mode.
    if(right && mode==InputMode::Left)right=nullptr;
    else if(right && mode==InputMode::Right) {left=right;right=nullptr;}
    const bool dual=right && mode==InputMode::DualMono;
    // The host's tempo, for a delay synced to it; none while the host gives no tempo.
    double tempo=0;
    if(auto* head=getPlayHead())
        if(auto position=head->getPosition())
            if(auto bpm=position->getBpm())tempo=*bpm;
    namplivi_host_tempo(audio,tempo);
    for(int offset=0;offset<frames;) {
        const int count=std::min(frames-offset,static_cast<int>(mono.size()));
        for(int i=0;i<count;++i) {
            const float gain=inputSmoothed.getNextValue();
            if(dual) {mono[static_cast<size_t>(i)]=left[offset+i]*gain;second[static_cast<size_t>(i)]=right[offset+i]*gain;continue;}
            const float sample=right ? (left[offset+i]+right[offset+i])*.5f : left ? left[offset+i] : 0.f;
            mono[static_cast<size_t>(i)]=sample*gain;
        }
        float* outLeft=buffer.getWritePointer(0,offset);float* outRight=buffer.getWritePointer(1,offset);
        namplivi_host_render(audio,mono.data(),dual ? second.data() : nullptr,outLeft,outRight,static_cast<uint32_t>(count));
        const bool cut=emergency.load(std::memory_order_relaxed);
        for(int i=0;i<count;++i) {
            emergencyGain=cut ? 0.f : std::min(1.f,emergencyGain+emergencyStep);
            const float gain=outputSmoothed.getNextValue()*emergencyGain;outLeft[i]*=gain;outRight[i]*=gain;
        }
        offset+=count;
    }
    for(int channel=2;channel<buffer.getNumChannels();++channel)buffer.clear(channel,0,frames);
}

void Processor::updateTrackProperties(const TrackProperties& properties) {
    std::lock_guard lock(control);track=properties.name.value_or(juce::String());
}

Message Processor::hello() {
    std::lock_guard lock(control);
    auto host=juce::String(juce::PluginHostType().getHostDescription());
    if(host=="Unknown")host={};
    Message message;
    message.body={{"instance",instance},{"track",track.isEmpty() ? nlohmann::json() : nlohmann::json(track.toStdString())},
        {"host",host.isEmpty() ? nlohmann::json() : nlohmann::json(host.toStdString())},{"features",namplivi_features()}};
    message.attachment.assign(static_cast<const char*>(package.getData()),package.getSize());
    return message;
}

std::optional<nlohmann::json> Processor::answer(const Message& request) {
    using Json=nlohmann::json;
    const auto type=request.body.value("type",std::string());
    if(type!="publish" && type!="parameters" && type!="parameterPoll" && type!="meterStart" && type!="meterCancel" && type!="meterPoll")
        return std::nullopt;
    Json reply{{"type","reply"},{"id",request.body.value("id",Json(0))},{"ok",true}};
    auto refuse=[&](const std::string& error,bool cancelled=false) {reply["ok"]=false;reply["error"]=error;reply["cancelled"]=cancelled;};
    auto call=[&](int32_t status) {
        if(status==NAMPLIVI_CANCELLED)refuse(engineError(),true);
        else if(status!=NAMPLIVI_OK)refuse(engineError());
        return status==NAMPLIVI_OK;
    };
    // A chain the application changed is a change of the host's session, which the host then
    // offers to save on closing. A state the host itself restores is not.
    bool changed=false;
    try {
        if(type=="publish") {
            std::string failure;
            if(restore(request.attachment.data(),request.attachment.size(),failure))changed=true;
            else refuse(failure);
        } else if(type=="parameters") {
            // Values for the plan that plays, which the package also carries for the host's session.
            // Without such a plan, nothing changes: the application publishes the chain instead.
            std::lock_guard lock(control);
            reply["applied"]=false;
            if(prepared && playing!=0 && hasPlan) {
                const auto state=readState(request.attachment.data(),request.attachment.size());
                auto next=planInCache(state,cache);
                const auto values=request.body.at("parameters").dump();
                const auto status=namplivi_parameters(engine,values.data(),static_cast<uint32_t>(values.size()),playing);
                if(status==NAMPLIVI_OK) {
                    package.replaceAll(request.attachment.data(),request.attachment.size());plan=std::move(next);
                    reply["applied"]=true;changed=true;
                } else if(status!=NAMPLIVI_CANCELLED) {
                    refuse(engineError());
                }
            }
        } else if(type=="parameterPoll") {
            std::lock_guard lock(control);requireEngine();
            NampliviParameterTelemetry t{};
            if(call(namplivi_parameter_poll(engine,&t,sizeof(t))))
                reply["telemetry"]={{"structureRevision",t.structureRevision},{"publishedSequence",t.publishedSequence},
                    {"appliedSequence",t.appliedSequence},{"modelLoads",t.modelLoads},{"planBuilds",t.planBuilds}};
        } else if(type=="meterStart") {
            std::lock_guard lock(control);requireEngine();
            const auto node=request.body.at("node").get<std::string>();
            uint64_t id=0;
            if(call(namplivi_nam_meter_start(engine,node.data(),static_cast<uint32_t>(node.size()),request.body.at("revision").get<uint64_t>(),
                request.body.at("sequence").get<uint64_t>(),&id)))reply["requestId"]=id;
        } else if(type=="meterCancel") {
            std::lock_guard lock(control);requireEngine();
            call(namplivi_nam_meter_cancel(engine,request.body.at("request").get<uint64_t>()));
        } else {
            std::lock_guard lock(control);requireEngine();
            uint32_t needed=0;
            namplivi_nam_meter_poll(engine,nullptr,0,&needed);
            std::string text(needed,' ');
            if(needed>0 && call(namplivi_nam_meter_poll(engine,text.data(),needed,&needed))) {text.resize(needed-1);reply["report"]=Json::parse(text);}
            else if(needed==0)refuse(engineError());
        }
    } catch(const std::exception& e) {refuse(e.what());}
    if(changed)updateHostDisplay(ChangeDetails{}.withNonParameterStateChanged(true));
    return reply;
}

nlohmann::json Processor::telemetry() {
    using Json=nlohmann::json;
    Json message{{"type","telemetry"},{"telemetry",nullptr},{"rate",nullptr}};
    NampliviTelemetry t{};
    if(engine && namplivi_poll(engine,&t,sizeof(t))==NAMPLIVI_OK)
        message["telemetry"]={{"callbacks",t.callbacks},{"renderedBlocks",t.renderedBlocks},{"appliedRevision",t.appliedRevision},
            {"faults",t.faults},{"overloads",t.overloads},{"rtAllocations",t.rtAllocations},{"sampleRate",t.sampleRate},
            {"cpuLast",t.cpuLast},{"cpuMax",t.cpuMax},{"inputPeak",t.inputPeak},{"outputPeak",t.outputPeak},
            {"effectiveFrames",t.effectiveFrames},{"blockFrames",t.blockFrames},{"inputLatency",t.inputLatency},
            {"outputLatency",t.outputLatency},{"adapterLatency",t.adapterLatency},{"running",t.running},
            {"muted",t.muted!=0 || emergency.load() ? 1u : 0u}};
    std::lock_guard lock(control);
    // The host may rename the track at any time: the application's tab follows it from here.
    message["track"]=track.isEmpty() ? Json() : Json(track.toStdString());
    // Under the lock: prepareToPlay changes the rates.
    NampliviRateInfo r{};
    if(prepared && namplivi_rate_info(engine,&r,sizeof(r))==NAMPLIVI_OK)
        message["rate"]={{"deviceRate",r.deviceRate},{"chainRate",r.chainRate},{"boundaryActive",r.boundaryActive},
            {"boundaryLatency",r.boundaryLatency},{"totalLatency",r.totalLatency}};
    return message;
}

void Processor::emergencyMute(bool muted) { emergency.store(muted); }

void Processor::requireEngine() const { if(!engine)throw PackageError(tr("Engine unavailable.")); }

void Processor::linkChanged(const juce::String& text,const juce::String& error) {
    setStatus([&](Status& s) {s.link=text;s.linkError=error;});
}

juce::AudioProcessorEditor* Processor::createEditor() { return new Editor(*this); }

void Processor::getStateInformation(juce::MemoryBlock& destination) {
    std::lock_guard lock(control);destination=package;
}

void Processor::setStateInformation(const void* data,int size) {
    if(data && size>0)restore(data,static_cast<size_t>(size));
}

}

juce::AudioProcessor* JUCE_CALLTYPE createPluginFilter() { return new npl::Processor(); }
