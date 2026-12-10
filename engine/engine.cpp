#include "api.h"
#include "refusal.h"
#include "allocation.h"
#include "gain.h"
#include "gain_node.h"
#include "boost_node.h"
#include "lane_mixer.h"
#include "effects/noise_gate.h"
#include "effects/nam_tone_stack.h"
#include "effects/nam_ir.h"
#include "effects/delay.h"
#include "effects/reverb.h"
#include "effects/compressor.h"
#include "effects/pedal_compressor.h"
#include "ir_stage.h"
#include "nam_output.h"
#include "parameter_state.h"
#include "model_validation.h"
#include "device_channels.h"
#include "block_size.h"
#include "rate_boundary.h"
#include "asio_device.h"
#include "wasapi_output.h"
#include "rt/seqlock.h"
#include <juce_audio_devices/juce_audio_devices.h>
#include <juce_cryptography/juce_cryptography.h>
#include <NAM/get_dsp.h>
#include <algorithm>
#include <array>
#include <atomic>
#include <chrono>
#include <fstream>
#include <mutex>
#include <optional>
#include <utility>
#include <thread>
#include <unordered_map>
#include <unordered_set>
#if defined(__x86_64__) || defined(_M_X64)
#include <immintrin.h>
#endif

using Json = nlohmann::json;
namespace {
// The audio callback's floating-point mode: denormals flushed to zero, rounding to nearest. The
// previous mode is given back when the callback returns. x64: MXCSR's FTZ and DAZ. ARM64 (Apple
// silicon): FPCR's FZ, and its rounding mode cleared to nearest.
#if defined(__x86_64__) || defined(_M_X64)
using FloatMode = unsigned int;
inline FloatMode enterAudioFloatMode() noexcept { const auto mxcsr=_mm_getcsr(); _mm_setcsr((mxcsr | 0x8040u) & ~0x6000u); return mxcsr; }
inline void leaveAudioFloatMode(FloatMode mode) noexcept { _mm_setcsr(mode); }
#elif defined(__aarch64__)
// The status register too, whose sticky flags MXCSR holds on x64: the caller's are given back.
struct FloatMode { uint64_t control,status; };
inline FloatMode enterAudioFloatMode() noexcept {
    FloatMode mode; asm volatile("mrs %0, fpcr" : "=r"(mode.control)); asm volatile("mrs %0, fpsr" : "=r"(mode.status));
    asm volatile("msr fpcr, %0" :: "r"((mode.control | (1ull<<24)) & ~(3ull<<22)));
    return mode;
}
inline void leaveAudioFloatMode(FloatMode mode) noexcept {
    asm volatile("msr fpcr, %0" :: "r"(mode.control)); asm volatile("msr fpsr, %0" :: "r"(mode.status));
}
#else
#error "Namplivi's engine sets the floating-point mode of x64 and ARM64 processors only."
#endif
thread_local char error[4096]{};
// The last error's sentence, then each value of its variable parts, each ended by a NUL.
thread_local char reason[4096]{};
thread_local size_t reasonParts=0;
// Copies `text` into `out`, NUL included, within `capacity`; returns its length.
size_t copyText(char* out,size_t capacity,const char* text) noexcept {
    // Never allocate while handling an exception. Copy complete UTF-8 scalars;
    // replace malformed exception bytes rather than exposing invalid UTF-8.
    size_t source=0,dest=0;
    while(text[source] && dest<capacity-1) {
        const auto lead=static_cast<unsigned char>(text[source]);
        size_t count=lead<0x80 ? 1 : lead>=0xc2 && lead<=0xdf ? 2 : lead>=0xe0 && lead<=0xef ? 3 : lead>=0xf0 && lead<=0xf4 ? 4 : 0;
        bool valid=count!=0;
        for(size_t i=1;valid && i<count;++i) {
            const auto byte=static_cast<unsigned char>(text[source+i]);
            valid=byte>=0x80 && byte<=0xbf;
            if(i==1) valid=valid && !(lead==0xe0 && byte<0xa0) && !(lead==0xed && byte>=0xa0)
                && !(lead==0xf0 && byte<0x90) && !(lead==0xf4 && byte>=0x90);
        }
        if(!valid) { out[dest++]='?';++source;continue; }
        if(dest+count>=capacity) break;
        for(size_t i=0;i<count;++i) out[dest++]=text[source++];
    }
    out[dest]=0;
    return dest;
}
// An error with no variable part: its whole text is its sentence.
void setError(const char* text) noexcept {
    copyText(error,sizeof(error),text);copyText(reason,sizeof(reason),text);reasonParts=1;
}
void setError(const namplivi::Reason& e) noexcept {
    copyText(error,sizeof(error),e.what());
    size_t at=copyText(reason,sizeof(reason),e.pattern.c_str())+1;reasonParts=1;
    for(const auto& value:e.values) {
        if(at>=sizeof(reason)) break;
        at+=copyText(reason+at,sizeof(reason)-at,value.c_str())+1;++reasonParts;
    }
}
struct Failure : namplivi::Reason {
    int code;
    Failure(const std::string& text,int c=NAMPLIVI_ERROR):Reason(text,{}),code(c){}
    Failure(const std::string& pattern,std::initializer_list<std::string> values):Reason(pattern,values),code(NAMPLIVI_ERROR){}
};
void require(bool ok, const std::string& text) { if (!ok) throw Failure(text); }
void require(bool ok, const std::string& pattern, std::initializer_list<std::string> values) { if (!ok) throw Failure(pattern,values); }
template<class F> int guard(F&& f) noexcept {
    try { error[0]=0;reason[0]=0;reasonParts=0; f(); return NAMPLIVI_OK; }
    catch(const Failure& e) { setError(e); return e.code; }
    catch(const namplivi::Reason& e) { setError(e); return NAMPLIVI_ERROR; }
    catch(const std::exception& e) { setError(e.what()); return NAMPLIVI_ERROR; }
    catch(...) {
        try { setError(npl::tr("Unknown native error.").c_str()); } catch(...) { setError("Unknown native error."); }
        return NAMPLIVI_ERROR;
    }
}
Json parse(const char* data, uint32_t length) {
    require(data && length && length <= 1024*1024, npl::tr("Engine document invalid or too large."));
    std::array<std::unordered_set<std::string>,65> keys;
    return Json::parse(data,data+length,[&](int depth, Json::parse_event_t event, Json& parsed) {
        if (depth > 64) throw Failure(npl::tr("Document nested too deeply."));
        if(event==Json::parse_event_t::object_start)keys[depth].clear();
        if(event==Json::parse_event_t::key && (depth==0 || !keys[depth-1].insert(parsed.get<std::string>()).second))
            throw Failure(npl::tr("Duplicate JSON property."));
        return true;
    });
}
int textResult(std::string_view value, char* out, uint32_t capacity, uint32_t* needed) {
    if (!needed || (!out && capacity)) return NAMPLIVI_ERROR;
    *needed=static_cast<uint32_t>(value.size()+1);
    if (capacity < *needed) return NAMPLIVI_BUFFER;
    if (!out) return NAMPLIVI_ERROR;
    std::memcpy(out,value.data(),value.size());out[value.size()]=0;return NAMPLIVI_OK;
}
namplivi::NodeParameters parameterValues(const Json& parameters,int processor,int kind=0) {
    require(parameters.is_object() && parameters.size()<=(kind==2 ? 6u : kind==1 ? 1u : processor==1 ? 2u : processor==2 ? 22u : processor==3 ? 5u : processor==4 ? 6u : processor==5 ? 4u : processor==6 ? 4u : processor==7 ? 2u : 10u),npl::tr("Invalid parameters."));
    namplivi::NodeParameters result{};
    if(kind==0 && processor==0) {result[namplivi::ToneBass]=result[namplivi::ToneMiddle]=result[namplivi::ToneTreble]=5;}
    if(kind==0 && processor==2)result=namplivi::delayDefaults();
    if(kind==0 && processor==3)result=namplivi::reverbDefaults();
    if(kind==0 && processor==4)result=namplivi::compressorDefaults();
    if(kind==0 && processor==5)result=namplivi::noiseGateDefaults();
    if(kind==0 && processor==6)result=namplivi::pedalCompressorDefaults();
    if(kind==0 && processor==7)result=namplivi::convolutionDefaults();
    if(kind==1)result[namplivi::ParallelCompensate]=1;
    if(kind==0 && processor==0)result[namplivi::OutputCoefficient]=1;
    // A NAM block's tone stack has no switch: it always runs. Its bands at 5 leave the sound as is,
    // to the last bit of a float sample.
    if(kind==0 && processor==0)result[namplivi::ToneEnabled]=1;
    for(auto i=parameters.begin();i!=parameters.end();++i) {
        require(i.value().is_number(),npl::tr("Parameter value not numeric."));
        const double value=i.value().get<double>();require(std::isfinite(value),npl::tr("Parameter not finite."));
        if(kind==1 && i.key()=="parallel.compensate") {require(value==0 || value==1,npl::tr("Invalid compensation."));result[namplivi::ParallelCompensate]=value;}
        else if(kind==2 && i.key()=="lane.pan") {require(value>=-1 && value<=1,npl::tr("Pan out of range."));result[namplivi::LanePan]=value;}
        else if(kind==2 && i.key()=="lane.delay.ms") {require(value>=0 && value<=250,npl::tr("Lane delay out of range."));result[namplivi::LaneDelayMs]=value;}
        else if(kind==2 && (i.key()=="lane.invert" || i.key()=="lane.mute" || i.key()=="lane.solo")) {
            require(value==0 || value==1,npl::tr("Invalid lane state."));
            result[i.key()=="lane.invert" ? namplivi::LaneInvert : i.key()=="lane.mute" ? namplivi::LaneMute : namplivi::LaneSolo]=value;
        }
        else if((kind==2 || (kind==0 && (processor==0 || processor==1))) && i.key()=="gain.db") { require(value>=-60 && value<=24,npl::tr("Gain out of range (-60 to +24 dB)."));result[namplivi::GainDb]=value; }
        else if(kind==0 && processor==1 && i.key()=="boost.type") {require(namplivi::validBoostType(value),npl::tr("Invalid boost type."));result[namplivi::BoostTypeIndex]=value;}
        else if(kind==0 && processor==2)result[namplivi::delayParameterSlot(i.key())]=value;
        else if(kind==0 && processor==3)result[namplivi::reverbParameterSlot(i.key())]=value;
        else if(kind==0 && processor==4)result[namplivi::compressorParameterSlot(i.key())]=value;
        else if(kind==0 && processor==5)result[namplivi::noiseGateParameterSlot(i.key())]=value;
        else if(kind==0 && processor==6)result[namplivi::pedalCompressorParameterSlot(i.key())]=value;
        else if(kind==0 && processor==7 && i.key()=="convolution.level.db")result[namplivi::ConvolutionLevelDb]=value;
        else if(kind==0 && processor==7 && i.key()=="convolution.mix.percent")result[namplivi::ConvolutionMixPercent]=value;
        else if(kind==0 && processor==0 && i.key()=="nam.ir.enabled") {require(value==0 || value==1,npl::tr("Invalid IR state."));result[namplivi::IrEnabled]=value;}
        else if(kind==0 && processor==0 && i.key()=="nam.output.mode") {require(value==0 || value==1,npl::tr("Invalid NAM output mode."));result[namplivi::OutputMode]=value;}
        else if(kind==0 && processor==0 && i.key()=="nam.output.gain.db") {require(value>=-40 && value<=40,npl::tr("NAM output gain out of range (-40 to +40 dB)."));result[namplivi::OutputGainDb]=value;}
        else if(kind==0 && processor==0 && (i.key()=="nam.tone.bass" || i.key()=="nam.tone.middle" || i.key()=="nam.tone.treble")) {
            require(value>=0 && value<=10,npl::tr("Tone stack setting out of range (0 to 10)."));
            result[i.key()=="nam.tone.bass" ? namplivi::ToneBass : i.key()=="nam.tone.middle" ? namplivi::ToneMiddle : namplivi::ToneTreble]=value;
        }
        else throw Failure(npl::tr("Unknown parameter identifier."));
    }
    if(kind==0 && processor==2)require(namplivi::validDelayParameters(result),npl::tr("Delay parameters out of range."));
    if(kind==0 && processor==3)require(namplivi::validReverbParameters(result),npl::tr("Reverb parameters out of range."));
    if(kind==0 && processor==4)require(namplivi::validCompressorParameters(result),npl::tr("Compressor parameters out of range."));
    if(kind==0 && processor==5)require(namplivi::validNoiseGateParameters(result),npl::tr("Noise gate parameters out of range."));
    if(kind==0 && processor==6)require(namplivi::validPedalCompressorParameters(result),npl::tr("Pedal compressor parameters out of range."));
    if(kind==0 && processor==7)require(namplivi::validConvolutionParameters(result),npl::tr("Convolution parameters out of range."));
    return result;
}
using namplivi::ParameterFrame;
struct ParameterMailbox {
    uint64_t revision=0, published=0,meterPublication=0;
    std::vector<std::string> ids;
    std::vector<int> processors;
    std::vector<int> kinds;
    std::vector<bool> irReady;
    std::vector<bool> namActive;
    std::vector<std::optional<namplivi::ModelLevels>> modelLevels;
    std::vector<std::string> modelHashes;
    std::vector<std::array<uint32_t,2>> namChannels;
    // A delay's input and rendered channels: its mode may change them only with a new plan.
    std::vector<std::array<uint32_t,2>> delayChannels;
    nam::rt::Seqlock<ParameterFrame> latest;
    std::atomic<uint64_t> applied{0};
};
class NamNode final : public namplivi::ProcessingNode {
    namplivi::PrepareSpec spec;
    std::array<std::unique_ptr<nam::DSP>,2> dsps;
    namplivi::GainNode gain;
    std::unique_ptr<namplivi::ProcessingNode> toneStack;
    std::array<std::array<double,256>,2> gained{};
public:
    NamNode(namplivi::PrepareSpec prepared,std::array<std::unique_ptr<nam::DSP>,2> models,const namplivi::NodeParameters& initial)
        :spec(prepared),dsps(std::move(models)),gain(prepared,initial[namplivi::GainDb]) {
        toneStack=namplivi::effects::createNamToneStack(prepared,initial);
        require(bool(toneStack),npl::tr("NAM tone stack factory missing."));
        require(toneStack->latencyFrames()==0,npl::tr("The NAM tone stack must keep zero latency."));
    }
    bool process(const namplivi::ProcessBlock& block,const namplivi::NodeParameters& values) noexcept override {
        return processImpl<false>(block,values,nullptr);
    }
    bool processObserved(const namplivi::ProcessBlock& block,const namplivi::NodeParameters& values,namplivi::MeterBlock& meter) noexcept {
        return processImpl<true>(block,values,&meter);
    }
private:
    template<bool Observe> bool processImpl(const namplivi::ProcessBlock& block,const namplivi::NodeParameters& values,namplivi::MeterBlock* meter) noexcept {
        if(block.channels!=spec.channels || block.frames>spec.maxBlockFrames || !block.input || !block.output)return false;
        double* staged[]{gained[0].data(),gained[1].data()};
        if(!gain.process({block.input,staged,block.channels,block.frames},values))return false;
        if constexpr(Observe) {const double* captured[]{gained[0].data(),gained[1].data()};meter->copy(1,captured,block.channels);}
        try {
            for(uint32_t channel=0;channel<spec.channels;++channel) {
                if(!block.output[channel])return false;
                double* source=gained[channel].data();double* destination=block.output[channel];
                dsps[channel]->process(&source,&destination,static_cast<int>(block.frames));
            }
            if(toneStack) {const double* input[]{block.output[0],block.channels==2 ? block.output[1] : nullptr};
                return toneStack->process({input,block.output,block.channels,block.frames},values);}
            return true;
        } catch(...) { return false; }
    }
};
// A delay's loop model: each side through its own model, in place, then brought back to the level
// that entered it. The levels in and out are followed over about 40 ms, so that a repeat keeps the
// model's tone and saturation but leaves at the level it came in: a model's compression neither
// buries the echoes nor holds up their fading, which the feedback alone sets. The gain starts at
// the one measured when the model loaded. The delay's trims act around it.
class NamLoop final : public namplivi::ProcessingNode {
    std::array<std::unique_ptr<nam::DSP>,2> dsps;
    uint32_t channels;
    double seconds; // a frame's length
    std::array<double,2> powerIn{},powerOut{},gain{};
public:
    NamLoop(std::array<std::unique_ptr<nam::DSP>,2> models,uint32_t count,double rate,double start)
        :dsps(std::move(models)),channels(count),seconds(1/rate) {gain.fill(start);}
    bool process(const namplivi::ProcessBlock& block,const namplivi::NodeParameters&) noexcept override {
        if(block.channels!=channels || !block.input || !block.output || block.frames==0)return false;
        try {
            const double follow=1-std::exp(-static_cast<double>(block.frames)*seconds/0.04);
            for(uint32_t c=0;c<channels;++c) {
                double* source=const_cast<double*>(block.input[c]);double* destination=block.output[c];
                double in=0;for(uint32_t i=0;i<block.frames;++i)in+=source[i]*source[i];
                dsps[c]->process(&source,&destination,static_cast<int>(block.frames));
                double out=0;for(uint32_t i=0;i<block.frames;++i)out+=destination[i]*destination[i];
                powerIn[c]+=follow*(in/block.frames-powerIn[c]);
                powerOut[c]+=follow*(out/block.frames-powerOut[c]);
                // Below -100 dBFS either way, nothing to follow: the gain stays as it was.
                double target=gain[c];
                if(powerIn[c]>1e-10 && powerOut[c]>1e-10 && std::isfinite(powerOut[c]))
                    target=std::clamp(std::sqrt(powerIn[c]/powerOut[c]),0.001,31.6);
                const double step=(target-gain[c])/block.frames;
                for(uint32_t i=0;i<block.frames;++i)destination[i]*=gain[c]+step*(i+1);
                gain[c]=target;
            }
            return true;
        } catch(...) {return false;}
    }
};
struct NodeRuntime {
    const std::string signature;
    uint64_t sourceBytes=0;
    std::optional<namplivi::ModelLevels> modelLevels;
    std::string modelHash;
    std::shared_ptr<namplivi::IrMemoryLease> irMemory;
    std::shared_ptr<namplivi::DelayMemoryLease> delayMemory;
    std::shared_ptr<namplivi::ReverbMemoryLease> reverbMemory;
    std::shared_ptr<namplivi::CompressorMemoryLease> compressorMemory;
    std::unique_ptr<namplivi::ProcessingNode> processor;
    NamNode* nam=nullptr; // non-owning alias into processor, initialized only by control
    NodeRuntime(std::string key,std::unique_ptr<namplivi::ProcessingNode> node):signature(std::move(key)),processor(std::move(node)) {}
};
// The channels a block hands the next one, from the channels it receives and those of its IR (0
// without one). The delay renders what its mode asks; the reverb gives two whatever its width, which
// moves while the sound plays; an IR, of a NAM block or a convolution, widens to its own.
uint32_t blockOutputChannels(int processor,const namplivi::NodeParameters& values,uint32_t input,uint32_t irChannels) noexcept {
    if(processor==2)return namplivi::delayChannels(values,input);
    if(processor==3)return 2;
    return std::max(input,irChannels);
}
// widens: the processor itself writes two channels from one; bypassed, its mono input is copied to both.
struct PlanEntry { std::shared_ptr<NodeRuntime> node;bool bypassed=false;uint32_t channels=1,outputChannels=1;std::shared_ptr<NodeRuntime> ir,output;bool widens=false; };
struct LaneRoute { size_t index=0;std::vector<size_t> blocks;uint32_t compensation=0,outputChannels=1; };
struct ParallelRoute { size_t index=0;uint32_t channels=1;std::vector<LaneRoute> lanes; };
struct PlanStep { size_t index=0;bool parallel=false; };
struct Plan {
    uint64_t revision=0;
    // shared_ptr ownership is manipulated only by control, including retirement.
    // Audio renders exactly one plan and never copies/releases a reference.
    std::vector<PlanEntry> nodes;
    std::vector<ParallelRoute> parallels;
    std::vector<PlanStep> steps;
    // 2: the chain takes each input channel through its own path, from its first block.
    uint32_t inputChannels=1;
    std::shared_ptr<ParameterMailbox> parameters;
    ParameterFrame values{};
    using Buffer=std::array<std::array<double,256>,2>;
    Buffer a{},b{},laneA{},laneB{};
    // The host's tempo for this callback, 0 without one: set by the audio thread before it renders.
    double tempo=0;
    bool processNode(size_t index,Buffer*& source,Buffer*& destination,int n,namplivi::NamMeter* meter) noexcept {
        const auto& entry=nodes[index];
        auto* observation=meter ? meter->forNode(index) : nullptr;
        const bool ran=!entry.bypassed && entry.node;
        if(ran) {
            const double* input[]{(*source)[0].data(),(*source)[1].data()};
            double* output[]{(*destination)[0].data(),(*destination)[1].data()};
            const namplivi::ProcessBlock block{input,output,entry.channels,static_cast<uint32_t>(n),nullptr,tempo};
            if(!(observation && entry.node->nam ? entry.node->nam->processObserved(block,values.nodes[index],*observation)
                : entry.node->processor->process(block,values.nodes[index])))return false;
            std::swap(source,destination);
        }
        if(entry.channels==1 && entry.outputChannels==2 && !(ran && entry.widens))std::copy_n((*source)[0].data(),n,(*source)[1].data());
        if(!entry.bypassed && entry.ir) {
            const double* input[]{(*source)[0].data(),(*source)[1].data()};
            double* output[]{(*destination)[0].data(),(*destination)[1].data()};
            if(!entry.ir->processor->process({input,output,entry.outputChannels,static_cast<uint32_t>(n)},values.nodes[index]))return false;
            std::swap(source,destination);
        }
        if(!entry.bypassed && entry.output) {
            const double* input[]{(*source)[0].data(),(*source)[1].data()};
            double* output[]{(*destination)[0].data(),(*destination)[1].data()};
            const namplivi::ProcessBlock block{input,output,entry.outputChannels,static_cast<uint32_t>(n)};
            auto& stage=static_cast<namplivi::NamOutputStage&>(*entry.output->processor);
            if(!(observation ? stage.processObserved(block,values.nodes[index],*observation) : stage.process(block,values.nodes[index])))return false;
            std::swap(source,destination);
        }
        return true;
    }
    bool process(const float* in,const float* inRight,float* out,float* outRight,int n,namplivi::NamMeter* meter,uint64_t configuration,
        uint64_t firstFrame,const float* raw,const bool* present) noexcept {
        for(int i=0;i<n;++i)a[0][i]=a[1][i]=std::isfinite(in[i]) ? in[i] : 0;
        if(inputChannels==2)for(int i=0;i<n;++i)a[1][i]=std::isfinite(inRight[i]) ? inRight[i] : 0;
        auto fail=[&] {std::fill(out,out+n,0);std::fill(outRight,outRight+n,0);return false;};
        try {
            const auto acknowledged=parameters->applied.load(std::memory_order_acquire);
            parameters->latest.load(values,2); // Failed read retains prior coherent values.
            // Recheck the loaded sequence, not only the acknowledgement sampled before it.
            if(meter)meter->begin(configuration,revision,values.sequence,acknowledged,firstFrame,n,raw,present,parameters->meterPublication);
            Buffer* src=&a;Buffer* dst=&b;uint32_t channels=inputChannels;
            for(const auto& step:steps) {
                if(!step.parallel) {if(!processNode(step.index,src,dst,n,meter))return fail();channels=nodes[step.index].outputChannels;continue;}
                const auto& route=parallels[step.index];
                if(nodes[route.index].bypassed) {
                    if(channels==1)std::copy_n((*src)[0].data(),n,(*src)[1].data());
                    channels=2;continue;
                }
                for(auto& channel:*dst)std::fill_n(channel.data(),n,0.0);
                bool anySolo=false;
                for(const auto& lane:route.lanes)anySolo|=values.nodes[lane.index][namplivi::LaneSolo]!=0;
                for(const auto& lane:route.lanes) {
                    for(uint32_t channel=0;channel<2;++channel)
                        std::copy_n((*src)[channels==1 ? 0 : channel].data(),n,laneA[channel].data());
                    Buffer* branch=&laneA;Buffer* spare=&laneB;
                    if(!nodes[lane.index].bypassed)
                        for(const auto index:lane.blocks)if(!processNode(index,branch,spare,n,meter))return fail();
                    if((nodes[lane.index].bypassed ? route.channels : lane.outputChannels)==1)std::copy_n((*branch)[0].data(),n,(*branch)[1].data());
                    auto controls=values.nodes[lane.index];
                    if(anySolo && controls[namplivi::LaneSolo]==0)controls[namplivi::LaneMute]=1;
                    controls[namplivi::LaneCompensationFrames]=values.nodes[route.index][namplivi::ParallelCompensate] ? lane.compensation : 0;
                    const double* input[]{(*branch)[0].data(),(*branch)[1].data()};
                    double* output[]{(*branch)[0].data(),(*branch)[1].data()};
                    if(!nodes[lane.index].node->processor->process({input,output,2,static_cast<uint32_t>(n)},controls))return fail();
                    for(uint32_t channel=0;channel<2;++channel)for(int i=0;i<n;++i)(*dst)[channel][i]+=(*branch)[channel][i];
                }
                channels=2;
                std::swap(src,dst);
            }
            parameters->applied.store(values.sequence,std::memory_order_release);
            for(int i=0;i<n;++i) {
                const double left=(*src)[0][i],right=(*src)[channels==1 ? 0 : 1][i];
                if(!std::isfinite(left) || !std::isfinite(right))return fail();
                out[i]=static_cast<float>(std::clamp(left,-0.944060876,0.944060876));
                outRight[i]=static_cast<float>(std::clamp(right,-0.944060876,0.944060876));
            }
            return true;
        } catch(...) {return fail();}
    }
};
// Held by whoever creates, loads, opens or destroys an ASIO device, whatever its handle: JUCE keeps
// its ASIO devices in one table for the process, unguarded, and a driver may keep state for the
// process too. ReaRoute, loaded on two threads at once, closes invalid handles, reads no channel
// and no error, and its own thread then reads a null pointer (measured). Whoever holds it never
// takes a handle's control lock.
std::mutex asioDrivers;
// The words for the device a configuration names, as its system calls it: an ASIO driver on
// Windows, an audio device on macOS.
#if defined(NAMPLIVI_COREAUDIO) && NAMPLIVI_COREAUDIO
std::string deviceMissing() { return npl::tr("Audio device missing."); }
std::string deviceNotLoaded() { return npl::tr("Audio device not loaded."); }
std::string deviceWithoutOutput() { return npl::tr("The device has no output."); }
std::string deviceErrorUnsaid() { return npl::tr("Device error, without a message."); }
std::string deviceNotReopened() { return npl::tr("The device did not reopen."); }
#else
std::string deviceMissing() { return npl::tr("ASIO driver missing."); }
std::string deviceNotLoaded() { return npl::tr("ASIO driver not loaded."); }
std::string deviceWithoutOutput() { return npl::tr("The driver has no output."); }
std::string deviceErrorUnsaid() { return npl::tr("Driver error, without a message."); }
std::string deviceNotReopened() { return npl::tr("The driver did not reopen."); }
#endif
struct Engine : juce::AudioIODeviceCallback {
    std::mutex control;
    // deviceFaults counts the device's faults, apart from the engine's own in stats.faults: a
    // device fault silences its buffer only, never latches `muted`.
    std::atomic<uint64_t> wanted{0}, deviceFaults{0};
    std::atomic<bool> muted{true}, suspended{true}, running{false}, closing{false};
    // What the device did by itself (namplivi_device_state): restarts the engine followed, those that
    // changed the chain's block and so dropped the plan, and a device lost with its reason.
    std::atomic<uint64_t> deviceRestarts{0}, deviceReplans{0};
    std::atomic<bool> deviceLost{false};
    std::mutex deviceText;
    std::string deviceReason; // Under deviceText.
    // The engine starts the device itself: the start that follows is not a restart.
    std::atomic<bool> starting{false};
    // JUCE reopened the ASIO driver by itself: namplivi_device_settle reopens it with its own settings.
    bool settle=false; // Under control.
    // The driver's preferred buffer size when the engine last opened it, before any reset: what
    // tells a size changed in its panel. Under control.
    int preferredAtOpen=0;
    std::unique_ptr<juce::AudioIODeviceType> type;
    std::unique_ptr<juce::AudioIODevice> device;
    // The device the input comes from: the open device's own name, unless the system opens an
    // input device apart from the output one (Core Audio). Under control.
    juce::String inputName;
    // One producer/control, one consumer/audio. Three plans maximum. No audio
    // ownership operations: only raw pointer transfers; destruction on control.
    std::atomic<Plan*> pending{nullptr}, retired{nullptr};
    Plan* active=nullptr;
    std::shared_ptr<ParameterMailbox> parameterControl;
    // Weak cache also finds the still-active original after cancellation of a
    // replacement. Cache does not keep removed/cancelled DSPs alive by itself.
    std::unordered_map<std::string,std::weak_ptr<NodeRuntime>> nodeCache;
    std::shared_ptr<namplivi::IrMemoryBudget> irBudget=std::make_shared<namplivi::IrMemoryBudget>();
    std::shared_ptr<namplivi::DelayMemoryBudget> delayBudget=std::make_shared<namplivi::DelayMemoryBudget>();
    std::shared_ptr<namplivi::ReverbMemoryBudget> reverbBudget=std::make_shared<namplivi::ReverbMemoryBudget>();
    std::shared_ptr<namplivi::CompressorMemoryBudget> compressorBudget=std::make_shared<namplivi::CompressorMemoryBudget>();
    uint64_t modelLoads=0,planBuilds=0;
    namplivi::NamMeter meter;
    struct MeterControl {
        namplivi::MeterCommand command{};
        namplivi::MeterResult last{};
        std::string nodeId,modelHash;
        double rate=0;
        uint32_t source=0;
        bool frozen=false;
    } meterControl;
    uint64_t nextMeterId=0,configurationRevision=0,planFrames=0,meterPlanPublication=0;
    std::atomic<bool> meterFramesExhausted{false};
    std::array<float,256> meterInput{};
    std::array<bool,256> meterPresent{};
    nam::rt::Seqlock<NampliviTelemetry> telemetry;
    NampliviTelemetry stats{};
    std::array<float,256> input{}, inputRight{}, output{},outputRight{};
    // The input channels of the plans compiled from now on (namplivi_input_channels). Control only.
    uint32_t inputChannels=1;
    int cursor=0, block=128, effective=128, inChannel=0, outLeft=0, outRight=1;
    // rate is the chain's, always ChainSampleRate; deviceRate is the device's (or the bench's).
    double rate=namplivi::ChainSampleRate, deviceRate=namplivi::ChainSampleRate, fade=0, outputGain=0;
    namplivi::RateBoundary boundary;
    std::array<double,namplivi::BoundaryMaximumFrames> boundaryInput{},boundaryInputRight{},boundaryLeft{},boundaryRight{};
    bool inputPresent=false;
    bool offline=false,offlineScheduled=false;
    // Hosted by the plugin: the host drives time, a failed plan leaves the playing one sounding,
    // and a new plan replaces one the audio thread has not taken yet.
    bool hosted=false;
    // The host's tempo, which a synced delay follows; 0 when it gives none, as a device never does.
    std::atomic<double> hostTempo{0};
    // The open device is an ASIO driver's.
    bool asio=false;
    // A separate output: the input device's callback runs the chain and pushes its output into
    // `fifo`; the output endpoint's own thread pulls from it, steering its ratio by the fill. The
    // input device's own outputs stay silent. Set and reset by control while no callback runs.
    struct Separate {
        namplivi::DriftFifo fifo;
        // Null for the tests' simulated endpoint, which a test drives itself.
        std::unique_ptr<namplivi::WasapiOutput> device;
        std::string name,format;
        double rate=namplivi::ChainSampleRate;
        // The frames the endpoint usually asks for at once, and the delay it adds, at its rate.
        uint32_t frames=480,endpointLatency=0;
        // That delay in the input device's frames, set with the input device's rate.
        uint32_t endpointLatencyInInputFrames=0;
    };
    std::unique_ptr<Separate> separate;
    // namplivi_device_state reads `separate` under this lock, which control takes to set or reset it.
    std::mutex separateMutex;
    std::array<float,namplivi::MaximumDeviceFrames> separateLeft{},separateRight{};
    // Raised by the emergency mute: the separate output drops what its endpoint queued.
    namplivi::OutputWake outputWake;
#if defined(NAMPLIVI_TEST_HOOKS) && NAMPLIVI_TEST_HOOKS
    void (*tap)(void*,const float*,float*,float*,int)=nullptr;
    void* tapContext=nullptr;
    void (*listing)(void*)=nullptr;
    void* listingContext=nullptr;
#endif
    ~Engine() { stop(); }
    void reclaim() {
        delete retired.exchange(nullptr,std::memory_order_acq_rel);
        std::erase_if(nodeCache,[](const auto& item) { return item.second.expired(); });
    }
    uint64_t meterView() {
        auto status=meter.status();
        if(namplivi::NamMeter::active(status)) {
            if(meterControl.command.revision!=wanted.load())meter.cancelCurrent(namplivi::MeterReason::StructureChanged);
            else if(!offline && !running.load())meter.cancelCurrent(namplivi::MeterReason::Stopped);
            status=meter.status();
        }
        if(!meterControl.frozen) {
            namplivi::MeterResult copy{};
            if(meter.read(copy) && copy.id==meterControl.command.id)meterControl.last=copy;
            status=meter.status();
            if(namplivi::NamMeter::state(status)==namplivi::MeterState::Completed && meterControl.last.frames!=meterControl.command.target)
                throw Failure(npl::tr("Measurement being published."),NAMPLIVI_BUSY);
            if(namplivi::NamMeter::id(status) && !namplivi::NamMeter::active(status))meterControl.frozen=true;
        }
        return status;
    }
    void stop(namplivi::MeterReason reason=namplivi::MeterReason::Stopped) {
        meter.cancelCurrent(reason);
        muted=true; running=false;
        if(device) { std::lock_guard drivers(asioDrivers);device->stop(); device->close(); device.reset(); }
        dropSeparate();
        meterView(); // Audio joined: retain the same-ID terminal snapshot before retiring plans.
        type.reset(); // No more callbacks: active and both slots belong to control.
        delete active; active=nullptr; delete pending.exchange(nullptr); reclaim();
        parameterControl.reset();nodeCache.clear();
        input.fill(0); inputRight.fill(0); output.fill(0);outputRight.fill(0);cursor=0; fade=0; offline=false;offlineScheduled=false;hosted=false;
        stats.running=0; stats.muted=1; telemetry.store(stats);
        deviceLost=false;settle=false;inputName={};
    }
    void configure(double r, int b, int actual) {
        require(std::isfinite(r) && r>=8000 && r<=192000 && b>=32 && b<=256,npl::tr("Sample rate or block size out of range."));
        require(configurationRevision!=UINT64_MAX,npl::tr("Configuration revisions exhausted."));
        boundary.prepare(r,static_cast<uint32_t>(b));
        ++configurationRevision;planFrames=0;meterFramesExhausted=false;
        deviceRate=r; block=b; effective=actual; cursor=0; fade=0; outputGain=0;suspended=true; input.fill(0);inputRight.fill(0);output.fill(0);outputRight.fill(0);
        const auto faults=stats.faults, overloads=stats.overloads, rtAllocations=stats.rtAllocations;
        stats={}; stats.faults=faults;stats.overloads=overloads;stats.rtAllocations=rtAllocations;
        stats.size=sizeof(stats);stats.abi=1;stats.sampleRate=deviceRate;
        stats.effectiveFrames=actual;stats.blockFrames=b;stats.adapterLatency=b;stats.muted=1;
        telemetry.store(stats);
    }
    void renderBlock() noexcept {
        if (pending.load(std::memory_order_acquire) && fade<=0 && !retired.load(std::memory_order_acquire)) {
            if(auto* next=pending.exchange(nullptr,std::memory_order_acq_rel)) {
                if (next->revision==wanted.load() && !closing.load()) {
                    if(active) retired.store(active,std::memory_order_release);
                    active=next;stats.appliedRevision=next->revision;
                } else retired.store(next,std::memory_order_release);
            }
        }
        bool ok=true;
        if(active)active->tempo=hostTempo.load(std::memory_order_relaxed);
        if(active) ok=active->process(input.data(),inputRight.data(),output.data(),outputRight.data(),block,&meter,configurationRevision,planFrames,meterInput.data(),meterPresent.data());
        else {output.fill(0);outputRight.fill(0);}
        if(planFrames>UINT64_MAX-static_cast<uint64_t>(block)) {meterFramesExhausted=true;meter.cancelCurrent(namplivi::MeterReason::FrameCounterOverflow);}
        else planFrames+=block;
        meter.finish(ok);
        if (!ok) { ++stats.faults; latchMute(); }
        bool fadeOut=pending.load(std::memory_order_acquire)!=nullptr;
        const double step=1.0/(rate*0.005);
        for(int i=0;i<block;++i) {
            fade=std::clamp(fade+(fadeOut ? -step : step),0.0,1.0);
            output[i]*=static_cast<float>(fade);
            outputRight[i]*=static_cast<float>(fade);
        }
        ++stats.renderedBlocks;
    }
    // The block adapter, at the chain's rate: one sample in, the sample `block` frames older out.
    static void chainSide(void* context,const double* in,const double* inRight,double* left,double* right,uint32_t frames) noexcept {
        auto& e=*static_cast<Engine*>(context);
        for(uint32_t i=0;i<frames;++i) {
            const float sample=static_cast<float>(in[i]);
            e.meterInput[e.cursor]=sample;e.meterPresent[e.cursor]=e.inputPresent;
            left[i]=e.output[e.cursor];right[i]=e.outputRight[e.cursor];
            e.input[e.cursor]=sample;e.inputRight[e.cursor]=static_cast<float>(inRight[i]);
            if(++e.cursor==e.block) { e.cursor=0;e.renderBlock(); }
        }
    }
    // Device side of the boundary. The emergency mute and the ramps act here, after the boundary,
    // so that a mute is never delayed by it.
    void processThroughBoundary(const float* in,const float* inRight,float* out,int frames,float* right,bool fold,double& peakIn,double& peakOut) noexcept {
        for(int i=0;i<frames;++i) {
            const float sample=inputSample(in,i,peakIn),second=inRight ? inputSample(inRight,i,peakIn) : sample;
            boundaryInput[i]=sample;boundaryInputRight[i]=second;
        }
        inputPresent=in!=nullptr;
        if(!boundary.process(boundaryInput.data(),boundaryInputRight.data(),boundaryLeft.data(),boundaryRight.data(),static_cast<uint32_t>(frames),chainSide,this)) {
            std::fill_n(boundaryLeft.data(),frames,0.0);std::fill_n(boundaryRight.data(),frames,0.0);++stats.faults;latchMute();
        }
        for(int i=0;i<frames;++i) {
            if(muted.load(std::memory_order_relaxed)) outputGain=0;
            else outputGain=std::clamp(outputGain+(suspended.load(std::memory_order_relaxed) ? -1.0 : 1.0)/(deviceRate*.005),0.0,1.0);
            const float y=static_cast<float>(boundaryLeft[i])*static_cast<float>(outputGain);
            const float r=static_cast<float>(boundaryRight[i])*static_cast<float>(outputGain);
            out[i]=fold ? (y+r)*.5f : y;if(right)right[i]=r;
            peakOut=std::max({peakOut,std::abs(double(y)),std::abs(double(r))});
        }
    }
    // The engine's own mute, latched by a fault: the output is cut at once, and a separate output
    // drops what its endpoint already queued.
    void latchMute() noexcept { muted=true;outputWake.raise(); }
    // One input sample, a non-finite one silenced and counted as a fault.
    float inputSample(const float* in,int i,double& peak) noexcept {
        float sample=in ? in[i] : 0;
        if(!std::isfinite(sample)) { sample=0; ++stats.faults; latchMute(); }
        peak=std::max(peak,std::abs(double(sample)));
        return sample;
    }
    // `inRight`, when given, is the second input channel, which only a plan of two input channels
    // hears; without it, the second channel is the first.
    void process(const float* in, float* out, int frames,float* right=nullptr,bool fold=false,const float* inRight=nullptr) noexcept {
        const auto start=std::chrono::steady_clock::now();
        const auto floatMode=enterAudioFloatMode();
        {
            namplivi::AllocationScope allocations;
            double peakIn=0,peakOut=0;
            if(boundary.active()) processThroughBoundary(in,inRight,out,frames,right,fold,peakIn,peakOut);
            else for(int i=0;i<frames;++i) { // At the chain's rate the adapter takes device samples as they come.
                meterInput[cursor]=in ? in[i] : 0;meterPresent[cursor]=in!=nullptr;
                const float sample=inputSample(in,i,peakIn),second=inRight ? inputSample(inRight,i,peakIn) : sample;
                if(muted.load(std::memory_order_relaxed)) outputGain=0;
                else outputGain=std::clamp(outputGain+(suspended.load(std::memory_order_relaxed) ? -1.0 : 1.0)/(deviceRate*.005),0.0,1.0);
                const float y=output[cursor]*static_cast<float>(outputGain);
                const float r=outputRight[cursor]*static_cast<float>(outputGain);
                out[i]=fold ? (y+r)*.5f : y;if(right)right[i]=r;
                peakOut=std::max({peakOut,std::abs(double(y)),std::abs(double(r))});
                input[cursor]=sample;inputRight[cursor]=second;
                if(++cursor==block) { cursor=0;renderBlock(); }
            }
            stats.inputPeak=peakIn;stats.outputPeak=peakOut;
            if(namplivi::allocations || namplivi::deallocations) { stats.rtAllocations+=namplivi::allocations+namplivi::deallocations; latchMute(); }
        }
        ++stats.callbacks;
        stats.cpuLast=std::chrono::duration<double>(std::chrono::steady_clock::now()-start).count()/(frames/deviceRate);
        stats.cpuMax=std::max(stats.cpuMax,stats.cpuLast);
        if(stats.cpuLast>1) ++stats.overloads;
        stats.running=running;stats.muted=muted; telemetry.store(stats);
        leaveAudioFloatMode(floatMode);
    }
    void audioDeviceIOCallbackWithContext(const float* const* ins,int ni,float* const* outs,int no,int frames,
                                          const juce::AudioIODeviceCallbackContext&) override {
        if(separate) {separateCallback(ins,ni,outs,no,frames);return;}
        // Compact active-channel arrays, not physical indices (device_channels.h).
        if(!running) {
            for(int c=0;c<no;++c) if(outs[c]) std::fill(outs[c],outs[c]+std::max(0,frames),0);
            return;
        }
        if(frames<=0 || frames>namplivi::MaximumDeviceFrames || no<=0 || outLeft>=no || !outs[outLeft]) {
            for(int c=0;c<no;++c) if(outs[c]) std::fill(outs[c],outs[c]+std::max(0,frames),0);
            deviceFault();return;
        }
        for(int c=0;c<no;++c) if(outs[c] && c!=outLeft) std::fill(outs[c],outs[c]+frames,0);
        const float* src=inChannel<ni ? ins[inChannel] : nullptr;
        if(outRight>=no || !outs[outRight]) {std::fill_n(outs[outLeft],frames,0);deviceFault();return;}
        process(src,outs[outLeft],frames,outRight!=outLeft ? outs[outRight] : nullptr,outRight==outLeft);
#if defined(NAMPLIVI_TEST_HOOKS) && NAMPLIVI_TEST_HOOKS
        if(tap)tap(tapContext,src,outs[outLeft],outRight!=outLeft ? outs[outRight] : nullptr,frames);
#endif
    }
    // The input device's callback with a separate output: its own outputs silent, the chain's
    // output into the buffer the output endpoint pulls from.
    void separateCallback(const float* const* ins,int ni,float* const* outs,int no,int frames) noexcept {
        for(int c=0;c<no;++c) if(outs[c]) std::fill(outs[c],outs[c]+std::max(0,frames),0);
        if(!running) {separate->fifo.pause();return;}
        if(frames<=0 || frames>namplivi::MaximumDeviceFrames) {deviceFault();return;}
        const float* src=inChannel<ni ? ins[inChannel] : nullptr;
        // The target grows after an underrun: the latency announced follows it.
        stats.outputLatency=separate->fifo.targetFill()+separate->endpointLatencyInInputFrames;
        process(src,separateLeft.data(),frames,separateRight.data(),false);
#if defined(NAMPLIVI_TEST_HOOKS) && NAMPLIVI_TEST_HOOKS
        if(tap)tap(tapContext,src,separateLeft.data(),separateRight.data(),frames);
#endif
        separate->fifo.push(separateLeft.data(),separateRight.data(),static_cast<uint32_t>(frames));
    }
    // The delay after the chain, in the input device's frames: the device's own output latency,
    // or, with a separate output, the buffer's target and the endpoint's own delay.
    uint32_t outputLatency(juce::AudioIODevice& d,double r,int actual) {
        if(!separate)return static_cast<uint32_t>(std::max(0,d.getOutputLatencyInSamples()));
        const auto target=namplivi::DriftFifo::initialTarget(r,separate->rate,static_cast<uint32_t>(actual),separate->frames);
        separate->endpointLatencyInInputFrames=static_cast<uint32_t>(std::lround(separate->endpointLatency*r/separate->rate));
        return target+separate->endpointLatencyInInputFrames;
    }
    // Control, no callback running on either side once the input device stopped.
    void dropSeparate() {
        std::unique_ptr<Separate> dropped;
        {std::lock_guard lock(separateMutex);dropped=std::move(separate);}
        dropped.reset(); // The endpoint's thread joins before its buffer goes.
    }
    // A buffer the device gave wrong: silent, and the sound comes back by the ordinary ramp.
    void deviceFault() noexcept {
        ++deviceFaults;outputGain=0;meter.cancelCurrent(namplivi::MeterReason::DeviceFault);
    }
    // JUCE calls back with no audio callback running: from stop() on, until start() returns.
    void audioDeviceAboutToStart(juce::AudioIODevice* d) override {
        if(starting.load())return; // The engine's own start, already configured.
        std::lock_guard lock(control);
        // JUCE reopens an ASIO driver that asked for a reset with the buffer size it had before
        // (measured: FlexASIO's new size not taken) and asks it for the old rate again: the engine
        // plays nothing until namplivi_device_settle reopens it with the settings the driver has now.
        if(asio && d->isOpen()) {settle=true;running=false;return;}
        try { follow(*d); }
        catch(const std::exception& failure) { running=false;lose(failure.what()); }
        catch(...) { running=false;lose(npl::tr("Unknown native error.")); }
    }
    void audioDeviceStopped() override {
        if(separate)separate->fifo.pause();
        if(running.exchange(false))lose(npl::tr("The device stopped."));
    }
    void audioDeviceError(const juce::String& text) override {
        running=false;lose(text.isEmpty() ? deviceErrorUnsaid() : text.toStdString());
    }
    // The device stopped or failed by itself: the engine plays no more until it starts again.
    void lose(std::string reason) {
        {std::lock_guard lock(deviceText);deviceReason=std::move(reason);}
        deviceLost=true;meter.cancelCurrent(namplivi::MeterReason::Stopped);
    }
    // The device started again by itself (JUCE reopening a driver that asked for a reset) or was
    // reopened by the engine: the engine takes its rate and period and goes
    // on. Only a new chain block drops the plan, prepared for the old one; otherwise the sound
    // comes back by the ordinary ramp, the emergency mute and a suspension kept. Control held, no
    // audio callback running.
    void follow(juce::AudioIODevice& d) {
        const double r=d.getCurrentSampleRate();const int actual=d.getCurrentBufferSizeSamples();
        if(!d.isOpen() || !std::isfinite(r) || r<8000 || r>192000 || actual<=0 || actual>namplivi::MaximumDeviceFrames) {
            running=false;
            const auto failure=d.getLastError();
            lose(failure.isNotEmpty() ? failure.toStdString() : deviceNotReopened());
            return;
        }
        const int chainBlock=namplivi::blockFrames(actual);
        const bool replan=chainBlock!=block;
        if(replan) {
            ++wanted;meter.cancelCurrent(namplivi::MeterReason::DeviceChanged);
            delete active;active=nullptr;delete pending.exchange(nullptr);delete retired.exchange(nullptr);
            parameterControl.reset();nodeCache.clear();
        }
        const bool wasSuspended=suspended.load();
        configure(r,chainBlock,actual);
        if(!replan)suspended=wasSuspended;
        if(separate)separate->fifo.sourceChanged(r,static_cast<uint32_t>(actual));
        stats.inputLatency=d.getInputLatencyInSamples();stats.outputLatency=outputLatency(d,r,actual);
        stats.running=1;telemetry.store(stats);
        deviceLost=false;running=true;
        if(replan)++deviceReplans;
        ++deviceRestarts;
    }
};
std::mutex enginesMutex;
std::unordered_map<uint64_t,std::shared_ptr<Engine>> engines;
uint64_t nextHandle=1;
std::shared_ptr<Engine> get(uint64_t h) {
    std::lock_guard lock(enginesMutex);auto it=engines.find(h);
    require(it!=engines.end(),npl::tr("Engine handle invalid or stale."));return it->second;
}
// Scanning reads the system's list only: no ASIO driver is loaded before a device is created.
std::unique_ptr<juce::AudioIODeviceType> makeType() {
    std::unique_ptr<juce::AudioIODeviceType> type(npl::makeAsioType());
    require(bool(type),npl::tr("ASIO unavailable in this engine."));
    type->scanForDevices();return type;
}
Json names(const juce::StringArray& values) {
    Json list=Json::array();for(const auto& value:values)list.push_back(value.toStdString());return list;
}
// JUCE's ASIO device reads its buffer sizes as it loads its driver, and has none when the load failed.
bool loaded(juce::AudioIODevice& device) { return !device.getAvailableBufferSizes().isEmpty(); }
// Empty once the device's driver is loaded with an output, otherwise why not. JUCE keeps no error
// from the load it makes as it creates the device: a second try gives the driver's words. A driver
// may load with no channel and no error, which nothing could play through.
juce::String load(juce::AudioIODevice& device) {
    if(!loaded(device)) {
        auto failure=device.open({},{},0,0);device.close();
        if(failure.isNotEmpty())return failure;
        if(!loaded(device))return deviceNotLoaded();
    }
    if(device.getOutputChannelNames().isEmpty())return deviceWithoutOutput();
    return {};
}
#if defined(NAMPLIVI_TEST_HOOKS) && NAMPLIVI_TEST_HOOKS
std::optional<bool> testResetPending(juce::AudioIODevice& device);
#endif
// A reset the driver asked for, that JUCE has not carried out yet.
bool resetPending(juce::AudioIODevice& device) {
#if defined(NAMPLIVI_TEST_HOOKS) && NAMPLIVI_TEST_HOOKS
    if(const auto pending=testResetPending(device))return *pending;
#endif
    return npl::asioResetPending(device);
}
// The open ASIO driver again, with the rate and size it has now and the same channels: what a
// change in its own panel asks for. JUCE's own reopening, after a reset the driver asks for, asks
// the driver for the old rate again; destroying the device cancels it. Control held.
// The buffer size stays the one that played unless the driver's preferred size changed, the
// change a panel makes, or the driver no longer takes it: an ASIO driver keeps no current size, the
// host chooses it.
void reopen(Engine& e) {
    const auto name=e.device->getName();
    const auto ins=e.device->getActiveInputChannels(),outs=e.device->getActiveOutputChannels();
    const int played=e.effective,preferred=e.preferredAtOpen;
    std::lock_guard drivers(asioDrivers);
    e.running=false;e.device->stop();e.device->close();e.device.reset();
    e.device.reset(e.type->createDevice(name,e.inputName.isEmpty() ? name : e.inputName));
    if(!e.device) {e.lose(npl::tr("The device could not be created."));return;}
    if(const auto failure=load(*e.device);failure.isNotEmpty()) {e.lose(failure.toStdString());return;}
    const int now=e.device->getDefaultBufferSize();
    const int frames=now!=preferred || !e.device->getAvailableBufferSizes().contains(played) ? now : played;
    const auto failure=e.device->open(ins,outs,e.device->getCurrentSampleRate(),frames);
    if(failure.isNotEmpty()) {e.lose(failure.toStdString());return;}
    e.preferredAtOpen=e.device->getDefaultBufferSize();
    e.follow(*e.device);
    if(!e.running)return;
    e.starting=true;e.device->start(&e);e.starting=false;
}
// The device opened, the engine set for its rate and period, with the driver's latencies published
// before its first buffer, then started. Control held.
void play(Engine& e) {
    const int actual=e.device->getCurrentBufferSizeSamples();require(actual>0 && actual<=namplivi::MaximumDeviceFrames,npl::tr("Actual audio period out of range."));
    e.configure(e.device->getCurrentSampleRate(),namplivi::blockFrames(actual),actual);
    e.stats.inputLatency=e.device->getInputLatencyInSamples();
    e.stats.outputLatency=e.outputLatency(*e.device,e.device->getCurrentSampleRate(),actual);
    e.telemetry.store(e.stats);
    e.running=true;e.starting=true;e.device->start(&e);e.starting=false;
    // The output endpoint starts once the input device plays: it waits for the buffer to reach its
    // target, in silence.
    if(e.separate && e.separate->device)e.separate->device->start(e.separate->fifo,e.muted,e.outputWake);
}
// The WASAPI endpoint `name` as the separate output, opened in shared mode, and its buffer
// prepared for the open input device. Control held, the input device not started.
void openSeparate(Engine& e,const std::string& name) {
    const double rate=e.device->getCurrentSampleRate();const int actual=e.device->getCurrentBufferSizeSamples();
    require(actual>0 && actual<=namplivi::MaximumDeviceFrames,npl::tr("Actual audio period out of range."));
    auto separate=std::make_unique<Engine::Separate>();
    separate->device=std::make_unique<namplivi::WasapiOutput>(name);
    separate->name=name;separate->format=separate->device->format();
    separate->rate=separate->device->rate();separate->frames=separate->device->frames();
    separate->endpointLatency=separate->device->latency();
    separate->fifo.prepare(rate,separate->rate,static_cast<uint32_t>(actual),separate->frames);
    std::lock_guard lock(e.separateMutex);e.separate=std::move(separate);
}
// What the dialog offers of one ASIO driver, read from a device of it.
Json asioDriver(const juce::String& name,juce::AudioIODevice* device,const juce::String& failure) {
    Json driver{{"name",name.toStdString()},{"inputs",Json::array()},{"outputs",Json::array()},{"sampleRates",Json::array()},
        {"bufferSizes",Json::array()},{"currentRate",0.0},{"preferredFrames",0},{"error",failure.toStdString()}};
    if(device==nullptr || failure.isNotEmpty())return driver;
    driver["inputs"]=names(device->getInputChannelNames());driver["outputs"]=names(device->getOutputChannelNames());
    for(auto rate:device->getAvailableSampleRates())driver["sampleRates"].push_back(rate);
    for(auto size:device->getAvailableBufferSizes())driver["bufferSizes"].push_back(size);
    driver["currentRate"]=device->getCurrentSampleRate();driver["preferredFrames"]=device->getDefaultBufferSize();
    return driver;
}
void checkRevision(Engine& e,uint64_t rev) {
    if(e.closing || e.wanted!=rev) throw Failure(npl::tr("Loading cancelled."),NAMPLIVI_CANCELLED);
}
bool containsSlimmable(const Json& value) {
    if(value.is_object()) {
        for(auto it=value.begin();it!=value.end();++it) {
            if(it.key()=="slimmable" && !it.value().is_null()) return true;
            if(it.key()=="architecture" && it.value().is_string() && it.value().get<std::string>().find("Slimmable")!=std::string::npos) return true;
            if(containsSlimmable(it.value())) return true;
        }
    } else if(value.is_array()) for(const auto& child:value) if(containsSlimmable(child)) return true;
    return false;
}
// A slimmable container packs several sizes of one model and swaps them inside
// process. The engine never swaps live: one size is taken, the one the plan
// names or, when it names none, the last of the container, then validated and
// probed like any ordinary model.
Json selectSubmodel(Json document,const Json& asset) {
    const Json requested=asset.value("submodel",Json());
    if(!(document.is_object() && document.value("architecture",std::string())=="SlimmableContainer")) {
        require(requested.is_null(),npl::tr("This NAM model offers no size variants."));
        return document;
    }
    require(document.contains("config") && document["config"].is_object() && document["config"].contains("submodels"),
        npl::tr("NAM container without size variants."));
    auto& submodels=document["config"]["submodels"];
    require(submodels.is_array() && !submodels.empty() && submodels.size()<=16,npl::tr("Invalid number of NAM variants."));
    size_t index=submodels.size()-1;
    if(!requested.is_null()) {
        require(requested.is_number_integer(),npl::tr("Invalid NAM model variant."));
        const auto value=requested.get<int64_t>();
        require(value>=0 && static_cast<uint64_t>(value)<submodels.size(),npl::tr("NAM model variant does not exist."));
        index=static_cast<size_t>(value);
    }
    auto& entry=submodels[index];
    require(entry.is_object() && entry.contains("model") && entry["model"].is_object(),npl::tr("Invalid NAM model variant."));
    Json child=std::move(entry["model"]);
    require(child.value("architecture",std::string())!="SlimmableContainer",npl::tr("Nested NAM container: not supported."));
    if(!child.contains("sample_rate") || child["sample_rate"].is_null()) {
        if(document.contains("sample_rate"))child["sample_rate"]=std::move(document["sample_rate"]);
    }
    // The container declares once what every size shares; the chosen size wins on
    // what it declares itself, starting with its loudness, which differs by size.
    if(document.contains("metadata") && document["metadata"].is_object()) {
        if(child.contains("metadata") && child["metadata"].is_object()) {
            Json metadata=std::move(document["metadata"]);
            for(auto it=child["metadata"].begin();it!=child["metadata"].end();++it)metadata[it.key()]=std::move(it.value());
            child["metadata"]=std::move(metadata);
        } else if(!child.contains("metadata") || child["metadata"].is_null())child["metadata"]=std::move(document["metadata"]);
    }
    return child;
}
std::unique_ptr<Plan> compile(Engine& engine,const Json& board,uint64_t revision) {
    require(board.is_array() && board.size()<=32,npl::tr("The audio plan accepts at most 32 nodes, containers included."));
    auto plan=std::make_unique<Plan>();plan->revision=revision;
    plan->parameters=std::make_shared<ParameterMailbox>();plan->parameters->revision=revision;
    plan->values.sequence=1;plan->parameters->published=1;
    uint64_t totalFileBytes=0,totalIrFileBytes=0,totalIrMemoryBytes=0,totalDelayMemoryBytes=0,totalReverbMemoryBytes=0,totalCompressorMemoryBytes=0;
    std::unordered_set<std::string> ids;
    auto addEntry=[&](const Json& entry,int expectedKind,uint32_t channels) {
        checkRevision(engine,revision);
        require(entry.is_object() && entry.at("kind").is_number_integer() && entry.at("kind")==expectedKind,
            npl::tr("Invalid audio topology: only one layer of parallel is allowed."));
        const auto id=entry.at("id").get<std::string>();
        require(!id.empty() && id.size()<=128 && ids.insert(id).second,npl::tr("Node identity invalid or duplicated."));
        require(plan->nodes.size()<32,npl::tr("The audio plan accepts at most 32 nodes, containers included."));
        const auto processorJson=entry.value("processor",Json(0));
        require(processorJson.is_number_integer() && (processorJson==0 || (expectedKind==0 && (processorJson==1 || processorJson==2 || processorJson==3 || processorJson==4 || processorJson==5 || processorJson==6 || processorJson==7))),npl::tr("Unknown processing type."));
        const int processor=processorJson.get<int>();
        if(expectedKind!=0)require(entry.value("model",Json()).is_null(),npl::tr("A container carries no model."));
        if(expectedKind!=0 || (processor!=0 && processor!=7))require(entry.value("impulseResponse",Json()).is_null(),npl::tr("Only a NAM block or a convolution carries an IR."));
        if(expectedKind==0 && processor==7)require(!entry.value("impulseResponse",Json()).is_null(),npl::tr("A convolution block has no IR."));
        if(expectedKind==0 && entry.contains("children"))require(entry["children"].is_array() && entry["children"].empty(),npl::tr("A block contains no children."));
        const size_t index=plan->nodes.size();
        plan->nodes.push_back({nullptr,entry.at("bypassed").get<bool>(),channels,channels});
        plan->parameters->ids.push_back(id);plan->parameters->processors.push_back(processor);plan->parameters->kinds.push_back(expectedKind);
        plan->parameters->irReady.push_back(false);
        plan->parameters->namActive.push_back(false);plan->parameters->modelLevels.emplace_back();plan->parameters->modelHashes.emplace_back();
        plan->parameters->namChannels.push_back({channels,channels});plan->parameters->delayChannels.push_back({channels,channels});
        plan->values.nodes[index]=parameterValues(entry.value("parameters",Json::object()),processor,expectedKind);
        return index;
    };
    auto cached=[&](size_t index,const std::string& signature)->std::shared_ptr<NodeRuntime> {
        const auto& id=plan->parameters->ids[index];
        auto found=engine.nodeCache.find(std::to_string(id.size())+":"+id+signature);
        return found==engine.nodeCache.end() ? nullptr : found->second.lock();
    };
    // A block's NAM models, one per channel, read, checked against their hash and proven
    // allocation-free at the chain's block before they may play.
    struct LoadedModels {std::array<std::unique_ptr<nam::DSP>,2> models;std::string hash;uint64_t bytes=0;double match=1;};
    // The coefficient that plays a model at the level of what enters it, the loop's gain until it
    // follows the echoes themselves: a guitar-like noise at a played level goes through, and its
    // gain is undone.
    auto levelMatch=[&](nam::DSP& dsp)->double {
        dsp.Reset(engine.rate,engine.block);
        std::array<double,256> in{},out{};double* ip=in.data();double* op=out.data();
        double loudest=0;
        for(const double rms:{0.125}) { // -18 dBFS, a played note
            uint32_t seed=0x9e3779b9u;double low=0,sumIn=0,sumOut=0;
            for(int pass=0;pass<112;++pass) {
                checkRevision(engine,revision);
                for(int i=0;i<engine.block;++i) {
                    seed=seed*1664525u+1013904223u;
                    const double white=(static_cast<double>(seed>>8)/16777216.0)*2-1;
                    low+=0.3*(white-low); // a guitar's darker spectrum, its RMS about 0.24
                    in[i]=low*rms/0.24;
                }
                dsp.process(&ip,&op,engine.block);
                if(pass<16)continue; // the model settles first
                for(int i=0;i<engine.block;++i) {sumIn+=in[i]*in[i];sumOut+=out[i]*out[i];}
            }
            if(sumIn>0 && std::isfinite(sumOut))loudest=std::max(loudest,std::sqrt(sumOut/sumIn));
        }
        // A silent or broken measurement leaves the model as it is; the correction stays within
        // -60 to +24 dB.
        if(!(loudest>1e-6) || !std::isfinite(loudest))return 1;
        return std::clamp(1/loudest,0.001,15.85);
    };
    auto loadModels=[&](const Json& asset,uint32_t channels,bool matchLevel=false)->LoadedModels {
        const auto pathText=asset.at("path").get<std::string>();
        const auto path=std::filesystem::path(std::u8string(reinterpret_cast<const char8_t*>(pathText.data()),pathText.size()));
        std::ifstream file(path,std::ios::binary|std::ios::ate);
        require(bool(file),npl::tr("NAM model not found: {0}"),{asset.at("path").get<std::string>()});
        const auto size=file.tellg(); require(size>0 && size<=128*1024*1024,npl::tr("NAM file empty or too large."));
        totalFileBytes+=static_cast<uint64_t>(size)*channels;require(totalFileBytes<=256ULL*1024*1024,npl::tr("The chain's NAM files exceed the loading budget."));
        std::string bytes(static_cast<size_t>(size),'\0');file.seekg(0);file.read(bytes.data(),size);
        require(bool(file),npl::tr("Incomplete NAM read."));
        const auto hash=juce::SHA256(bytes.data(),bytes.size()).toHexString().toStdString();
        require(juce::String(hash).equalsIgnoreCase(juce::String(asset.at("sha256").get<std::string>())),npl::tr("The NAM file has changed. Select it again and check its sample rate again."));
        auto json=Json::parse(bytes,[](int depth,Json::parse_event_t,Json&) { if(depth>64) throw Failure(npl::tr("NAM nested too deeply."));return true; });
        json=selectSubmodel(std::move(json),asset);
        require(!containsSlimmable(json),npl::tr("This Slimmable model uses a shared exchange in process; its live path is not validated."));
        namplivi::validateModel(json);
        // Validate metadata before get_dsp (including null versus malformed values).
        // The published values below are read from the actual musical instance.
        if(json.contains("metadata") && !json["metadata"].is_null()) {
            const auto& metadata=json["metadata"];require(metadata.is_object(),npl::tr("Invalid NAM metadata."));
            for(const auto* key:{"loudness","input_level_dbu","output_level_dbu"})if(metadata.contains(key) && !metadata[key].is_null())
                require(metadata[key].is_number() && std::isfinite(metadata[key].get<double>()),npl::tr("Invalid NAM level metadata."));
        }
        std::array<std::unique_ptr<nam::DSP>,2> models;double match=1;
        for(uint32_t channel=0;channel<channels;++channel) {
            auto dsp=nam::get_dsp(json,nam::DspLoadOptions{false});
            require(dsp && dsp->NumInputChannels()==1 && dsp->NumOutputChannels()==1,npl::tr("Only mono NAM models are supported."));
            const double expected=dsp->GetExpectedSampleRate();
            if(expected==-1) {
                require(asset.contains("assumedSampleRate") && asset["assumedSampleRate"].is_number()
                    && asset["assumedSampleRate"].get<double>()==engine.rate,npl::tr("Unknown NAM sample rate: explicit consent required for this rate and this file."));
            } else require(std::isfinite(expected) && expected>0 && expected==engine.rate,npl::tr("Incompatible NAM sample rate: the chain runs at 48 kHz."));
            dsp->SetPrewarmOnReset(true);dsp->Reset(engine.rate,engine.block);
            std::array<double,256> in{},out{};double* ip=in.data();double* op=out.data();
            // NAM's Reset prewarm can be zero (Linear). Explicitly prepare buffers at
            // the actual constant block size before observing prepared processing.
            for(int warm=0;warm<8;++warm) { checkRevision(engine,revision);dsp->process(&ip,&op,engine.block); }
            uint64_t observed=0;
            // 96 blocks: silence, alternating values, sine. Same fixed size as live.
            for(int pass=0;pass<96;++pass) {
                checkRevision(engine,revision);
                for(int i=0;i<engine.block;++i) in[i]=pass<32 ? 0 : pass<64 ? (i%2 ? 0.25 : -0.25) : 0.1*std::sin((pass*engine.block+i)*0.071);
                { namplivi::AllocationScope scope; dsp->process(&ip,&op,engine.block); observed+=namplivi::allocations+namplivi::deallocations; }
                for(int i=0;i<engine.block;++i) if(!std::isfinite(out[i]))throw Failure(npl::tr("NAM output not finite during the probe."));
            }
            require(observed==0,npl::tr("Allocations or releases observed in process: model refused for live use."));
            if(matchLevel && channel==0)match=levelMatch(*dsp);
            // The stimulus probe is disposable: its generated tone is not musical input.
            // Prepare a fresh identical instance on silence, then observe that exact
            // instance after all Reset/warmup allocations before publishing it.
            dsp.reset();checkRevision(engine,revision);
            dsp=nam::get_dsp(json,nam::DspLoadOptions{false});
            require(dsp && dsp->NumInputChannels()==1 && dsp->NumOutputChannels()==1,npl::tr("Inconsistent NAM preparation."));
            dsp->SetPrewarmOnReset(true);dsp->Reset(engine.rate,engine.block);in.fill(0);out.fill(0);
            for(int warm=0;warm<8;++warm) {checkRevision(engine,revision);dsp->process(&ip,&op,engine.block);}
            observed=0;
            for(int pass=0;pass<96;++pass) {
                checkRevision(engine,revision);
                {namplivi::AllocationScope scope;dsp->process(&ip,&op,engine.block);observed+=namplivi::allocations+namplivi::deallocations;}
                for(int i=0;i<engine.block;++i)if(!std::isfinite(out[i]))throw Failure(npl::tr("NAM output not finite after silent preparation."));
            }
            require(observed==0,npl::tr("Allocations or releases after silent preparation: model refused for live use."));
            models[channel]=std::move(dsp);
        }
        LoadedModels loaded;loaded.models=std::move(models);loaded.hash=hash;loaded.bytes=static_cast<uint64_t>(size);loaded.match=match;
        return loaded;
    };
    auto prepareBlock=[&](const Json& entry,size_t index,bool inheritedBypass) {
        const auto& values=plan->values.nodes[index];
        const auto processor=plan->parameters->processors[index];
        auto& node=plan->nodes[index];
        node.outputChannels=blockOutputChannels(processor,values,node.channels,0);
        node.widens=node.channels==1 && node.outputChannels==2;
        if(processor==2)plan->parameters->delayChannels[index]={node.channels,node.outputChannels};
        // A delay is prepared with the channels it renders: its two lines when it widens.
        const auto channels=processor==2 ? node.outputChannels : node.channels;const bool bypassed=node.bypassed || inheritedBypass;
        const Json assetKey=entry.value("model",Json());
        require(processor==0 || processor==2 || assetKey.is_null(),npl::tr("Only a NAM block or a delay carries a NAM model."));
        if(processor==2)namplivi::admitDelayPlanMemory(totalDelayMemoryBytes);
        if(processor==3)namplivi::admitReverbPlanMemory(totalReverbMemoryBytes);
        if(processor==4 || processor==6)namplivi::admitCompressorPlanMemory(totalCompressorMemoryBytes);
        if(processor==7)return; // Its IR stage, prepared with the NAM blocks' IRs, is all it plays.
        // A bypassed delay leaves its loop model unread, as a bypassed NAM block does its own.
        const bool loopModel=processor==2 && !assetKey.is_null() && !bypassed;
        const std::string signature=std::to_string(processor)+":"+std::to_string(channels)+":"+assetKey.dump()+(processor==2 && !loopModel ? ":dry" : "");
        if(auto retained=cached(index,signature)) {
            totalFileBytes+=retained->sourceBytes;
            require(totalFileBytes<=256ULL*1024*1024,npl::tr("The chain's NAM files exceed the loading budget."));
            plan->nodes[index].node=std::move(retained);return;
        }
        if(processor==1) {
            auto boost=std::make_unique<namplivi::BoostNode>(namplivi::PrepareSpec{engine.rate,static_cast<uint32_t>(engine.block),channels},values);
            plan->nodes[index].node=std::make_shared<NodeRuntime>(signature,std::move(boost));return;
        }
        if(processor==5) {
            auto gate=namplivi::effects::createNoiseGate({engine.rate,static_cast<uint32_t>(engine.block),channels},values);
            require(gate && gate->latencyFrames()==0,npl::tr("The noise gate factory returned no processor or a nonzero latency."));
            plan->nodes[index].node=std::make_shared<NodeRuntime>(signature,std::move(gate));return;
        }
        if(processor==2) {
            std::unique_ptr<namplivi::ProcessingNode> loop;uint64_t loopBytes=0;std::string loopHash;
            if(loopModel) {
                auto loaded=loadModels(assetKey,channels,true);
                loop=std::make_unique<NamLoop>(std::move(loaded.models),channels,engine.rate,loaded.match);
                loopBytes=loaded.bytes*channels;loopHash=loaded.hash;++engine.modelLoads;
            }
            auto prepared=namplivi::prepareDelay({engine.rate,static_cast<uint32_t>(engine.block),channels},values,engine.delayBudget,
                [&loop](const auto& spec,const auto& initial) {return namplivi::effects::createDelay(spec,initial,std::move(loop));});
            checkRevision(engine,revision);
            auto runtime=std::make_shared<NodeRuntime>(signature,std::move(prepared.processor));runtime->delayMemory=std::move(prepared.memory);
            runtime->sourceBytes=loopBytes;runtime->modelHash=loopHash;
            plan->nodes[index].node=std::move(runtime);return;
        }
        if(processor==4) {
            auto prepared=namplivi::prepareCompressor({engine.rate,static_cast<uint32_t>(engine.block),channels},values,engine.compressorBudget,
                [](const auto& spec,const auto& initial) {return namplivi::effects::createCompressor(spec,initial);});
            checkRevision(engine,revision);
            auto runtime=std::make_shared<NodeRuntime>(signature,std::move(prepared.processor));runtime->compressorMemory=std::move(prepared.memory);
            plan->nodes[index].node=std::move(runtime);return;
        }
        if(processor==6) {
            // The pedal plays one compressor: it takes a compressor's share of the budget.
            auto memory=std::make_shared<namplivi::CompressorMemoryLease>(engine.compressorBudget);
            auto pedal=namplivi::effects::createPedalCompressor({engine.rate,static_cast<uint32_t>(engine.block),channels},values);
            require(pedal && pedal->latencyFrames()==0,npl::tr("The pedal compressor factory returned no processor or a nonzero latency."));
            checkRevision(engine,revision);
            auto runtime=std::make_shared<NodeRuntime>(signature,std::move(pedal));runtime->compressorMemory=std::move(memory);
            plan->nodes[index].node=std::move(runtime);return;
        }
        if(processor==3) {
            auto prepared=namplivi::prepareReverb({engine.rate,static_cast<uint32_t>(engine.block),channels},values,engine.reverbBudget,
                [](const auto& spec,const auto& initial) {return namplivi::effects::createReverb(spec,initial);});
            checkRevision(engine,revision);
            auto runtime=std::make_shared<NodeRuntime>(signature,std::move(prepared.processor));runtime->reverbMemory=std::move(prepared.memory);
            plan->nodes[index].node=std::move(runtime);return;
        }
        if(bypassed)return; // A missing NAM is legal while its containing route is bypassed.
        require(!assetKey.is_null(),npl::tr("An active block has no NAM model."));
        auto loaded=loadModels(entry.at("model"),channels);
        auto& models=loaded.models;const auto& hash=loaded.hash;const auto size=loaded.bytes;
        ++engine.modelLoads;
        auto& musical=*models[0];
        namplivi::ModelLevels levels;
        if(musical.HasLoudness())levels.loudness=musical.GetLoudness();
        if(musical.HasInputLevel())levels.inputLevel=musical.GetInputLevel();
        if(musical.HasOutputLevel())levels.outputLevel=musical.GetOutputLevel();
        for(const auto& value:{levels.loudness,levels.inputLevel,levels.outputLevel})
            require(!value || std::isfinite(*value),npl::tr("Level metadata of the prepared model not finite."));
        auto processorNode=std::make_unique<NamNode>(namplivi::PrepareSpec{engine.rate,static_cast<uint32_t>(engine.block),channels},std::move(models),values);
        auto prepared=std::make_shared<NodeRuntime>(signature,std::move(processorNode));
        prepared->modelLevels=levels;prepared->modelHash=hash;
        prepared->nam=static_cast<NamNode*>(prepared->processor.get());
        prepared->sourceBytes=static_cast<uint64_t>(size)*channels;plan->nodes[index].node=std::move(prepared);
    };
    auto prepareIr=[&](const Json& entry,size_t index) {
        auto& node=plan->nodes[index];const auto ir=entry.value("impulseResponse",Json());
        // Other processors use the slot of IrEnabled for their own settings.
        if(ir.is_null()) {require(plan->parameters->processors[index]!=0 || plan->values.nodes[index][namplivi::IrEnabled]==0,npl::tr("Select an IR before enabling it."));return;}
        // The core decides whether the response is a cabinet's, from its samples; the engine levels it by that law.
        require(ir.is_object() && ir.size()==6 && ir.contains("path") && ir.contains("sha256")
            && ir.contains("sampleRate") && ir.contains("channels") && ir.contains("frames")
            && ir.contains("cabinet") && ir.at("cabinet").is_boolean(),npl::tr("Invalid IR identity."));
        const auto pathText=ir.at("path").get<std::string>(),hashText=ir.at("sha256").get<std::string>();
        require(!pathText.empty() && pathText.size()<=131040 && pathText.find('\0')==std::string::npos && hashText.size()==64
            && hashText.find_first_not_of("0123456789abcdefABCDEF")==std::string::npos,npl::tr("Invalid IR path or hash."));
        require(ir.at("sampleRate").is_number_integer() && ir.at("channels").is_number_integer() && ir.at("frames").is_number_integer(),npl::tr("IR metadata not integers."));
        require(ir["sampleRate"]>=8000 && ir["sampleRate"]<=192000 && ir["channels"]>=1 && ir["channels"]<=2
            && ir["frames"]>=1 && ir["frames"]<=int64_t(namplivi::IrMaximumSeconds)*namplivi::IrMaximumRate
            && namplivi::irFramesAdmitted(ir["frames"].get<uint64_t>(),ir["sampleRate"].get<uint64_t>()),npl::tr("IR metadata out of range."));
        const auto processor=plan->parameters->processors[index];
        const uint32_t outputChannels=blockOutputChannels(processor,plan->values.nodes[index],node.channels,ir["channels"].get<uint32_t>());
        const bool convolution=processor==7;
        const std::string signature=std::string(convolution ? "convolution:" : "ir:")+std::to_string(engine.rate)+":"+std::to_string(engine.block)+":"+std::to_string(outputChannels)+":"+ir.dump();
        auto retained=cached(index,signature);
        totalIrMemoryBytes+=namplivi::IrInstanceMemoryBytes;require(totalIrMemoryBytes<=namplivi::IrMaximumPlanMemoryBytes,npl::fill(npl::tr("IR memory of the plan over budget ({0} IRs)."),{std::to_string(namplivi::IrMaximumPlanCount)}));
        // Reserve before file buffers and factory scratch; retained runtimes already
        // retain their reservation even while an older plan is still in flight.
        auto lease=retained ? retained->irMemory : std::make_shared<namplivi::IrMemoryLease>(engine.irBudget);
        const auto path=std::filesystem::path(std::u8string(reinterpret_cast<const char8_t*>(pathText.data()),pathText.size()));
        std::ifstream file(path,std::ios::binary|std::ios::ate);require(bool(file),npl::tr("IR not found: {0}"),{pathText});
        const auto size=static_cast<int64_t>(file.tellg());require(size>=44 && size<=static_cast<int64_t>(namplivi::IrMaximumFileBytes),npl::tr("IR file empty or too large."));
        totalIrFileBytes+=static_cast<uint64_t>(size);require(totalIrFileBytes<=namplivi::IrMaximumPlanFileBytes,npl::tr("IR files of the plan over budget."));
        std::vector<uint8_t> bytes(static_cast<size_t>(size));file.seekg(0);
        for(size_t offset=0;offset<bytes.size();) {
            checkRevision(engine,revision);const size_t count=std::min<size_t>(65536,bytes.size()-offset);
            file.read(reinterpret_cast<char*>(bytes.data()+offset),static_cast<std::streamsize>(count));require(bool(file),npl::tr("Incomplete IR read."));offset+=count;
        }
        require(file.peek()==std::char_traits<char>::eof(),npl::tr("The IR file changed while being read."));
        const auto hash=juce::SHA256(bytes.data(),bytes.size()).toHexString();
        require(hash.equalsIgnoreCase(juce::String(hashText)),npl::tr("The IR file has changed. Select it again."));checkRevision(engine,revision);
        if(!retained) {
            auto decoded=namplivi::decodeImpulseResponse(bytes,[&] {checkRevision(engine,revision);});
            require(decoded.sampleRate==ir["sampleRate"] && decoded.channels==ir["channels"] && decoded.frames==ir["frames"],npl::tr("The IR metadata do not match the file."));
            namplivi::levelImpulseResponse(decoded,ir["cabinet"].get<bool>());
            const namplivi::PrepareSpec spec{engine.rate,static_cast<uint32_t>(engine.block),outputChannels};
            auto processor=namplivi::effects::createNamIr(spec,decoded,[&] {checkRevision(engine,revision);});checkRevision(engine,revision);
            std::unique_ptr<namplivi::ProcessingNode> stage;
            if(convolution)stage=std::make_unique<namplivi::ConvolutionStage>(spec,std::move(processor),plan->values.nodes[index]);
            else stage=std::make_unique<namplivi::IrStage>(spec,std::move(processor),plan->values.nodes[index][namplivi::IrEnabled]!=0);
            retained=std::make_shared<NodeRuntime>(signature,std::move(stage));retained->irMemory=std::move(lease);
            retained->sourceBytes=static_cast<uint64_t>(size);
        }
        node.ir=std::move(retained);node.outputChannels=outputChannels;plan->parameters->irReady[index]=true;
    };
    auto prepareOutput=[&](size_t index,bool inheritedBypass) {
        if(plan->parameters->processors[index]!=0)return;
        auto& node=plan->nodes[index];auto& mailbox=*plan->parameters;
        mailbox.namChannels[index]={node.channels,node.outputChannels};
        const bool active=!node.bypassed && !inheritedBypass;mailbox.namActive[index]=active;
        if(node.node) {mailbox.modelLevels[index]=node.node->modelLevels;mailbox.modelHashes[index]=node.node->modelHash;}
        auto& values=plan->values.nodes[index];
        namplivi::prepareOutputParameters(values,namplivi::normalizationInfo(mailbox.modelLevels[index]),active);
        if(!node.node)return;
        const std::string signature="output:"+std::to_string(engine.rate)+":"+std::to_string(engine.block)+":"
            +std::to_string(node.outputChannels)+":"+node.node->signature;
        node.output=cached(index,signature);
        if(!node.output)node.output=std::make_shared<NodeRuntime>(signature,std::make_unique<namplivi::NamOutputStage>(
            namplivi::PrepareSpec{engine.rate,static_cast<uint32_t>(engine.block),node.outputChannels},values[namplivi::OutputCoefficient]));
    };
    uint32_t channels=engine.inputChannels;plan->inputChannels=channels;
    for(const auto& entry:board) {
        if(entry.at("kind")==0) {
            const auto index=addEntry(entry,0,channels);prepareBlock(entry,index,false);prepareIr(entry,index);prepareOutput(index,false);
            channels=plan->nodes[index].outputChannels;plan->steps.push_back({index,false});continue;
        }
        const auto index=addEntry(entry,1,channels);
        const auto& lanes=entry.at("children");
        require(lanes.is_array() && !lanes.empty() && lanes.size()<=8,npl::tr("An audio section accepts 1 to 8 lanes."));
        ParallelRoute route;route.index=index;route.channels=channels;
        uint32_t maximumLatency=0;bool anySolo=false;
        for(const auto& lane:lanes) {
            LaneRoute path;path.index=addEntry(lane,2,2);
            anySolo|=plan->values.nodes[path.index][namplivi::LaneSolo]!=0;
            const auto& blocks=lane.at("children");require(blocks.is_array(),npl::tr("Invalid lane children."));
            const bool bypassed=plan->nodes[index].bypassed || plan->nodes[path.index].bypassed;
            uint32_t laneChannels=channels;
            for(const auto& block:blocks) {
                const auto blockIndex=addEntry(block,0,laneChannels);prepareBlock(block,blockIndex,bypassed);prepareIr(block,blockIndex);prepareOutput(blockIndex,bypassed);path.blocks.push_back(blockIndex);
                laneChannels=plan->nodes[blockIndex].outputChannels;
                const auto& node=plan->nodes[blockIndex];
                if(!bypassed && !node.bypassed && node.node) {
                    const auto latency=node.node->processor->latencyFrames()+(node.ir ? node.ir->processor->latencyFrames() : 0);
                    require(latency<=namplivi::LaneMixer::maximumCompensation(engine.rate)-path.compensation,npl::tr("Lane latency above the 500 ms budget."));
                    path.compensation+=latency;
                }
            }
            path.outputChannels=laneChannels;maximumLatency=std::max(maximumLatency,path.compensation);route.lanes.push_back(std::move(path));
        }
        for(auto& path:route.lanes) {
            path.compensation=maximumLatency-path.compensation;
            auto controls=plan->values.nodes[path.index];
            controls[namplivi::LaneCompensationFrames]=plan->values.nodes[index][namplivi::ParallelCompensate] ? path.compensation : 0;
            if(anySolo && controls[namplivi::LaneSolo]==0)controls[namplivi::LaneMute]=1;
            const std::string signature="lane:2";
            auto mixer=cached(path.index,signature);
            if(!mixer)mixer=std::make_shared<NodeRuntime>(signature,std::make_unique<namplivi::LaneMixer>(
                namplivi::PrepareSpec{engine.rate,static_cast<uint32_t>(engine.block),2},controls));
            plan->nodes[path.index].node=std::move(mixer);
        }
        plan->steps.push_back({plan->parallels.size(),true});plan->parallels.push_back(std::move(route));channels=2;
    }
    checkRevision(engine,revision);plan->parameters->latest.store(plan->values);return plan;
}
}
NAMPLIVI_API uint32_t namplivi_abi_version() { return 1; }
NAMPLIVI_API int32_t namplivi_rate_info(uint64_t h,NampliviRateInfo* out,uint32_t size) { return guard([&] {
    require(out && size==sizeof(NampliviRateInfo),npl::tr("Incompatible rate state size."));
    auto e=get(h);std::lock_guard lock(e->control);
    NampliviRateInfo value{};value.size=sizeof(value);value.abi=1;value.deviceRate=e->deviceRate;value.chainRate=e->rate;
    value.boundaryActive=e->boundary.active();value.boundaryLatency=e->boundary.latency();value.totalLatency=e->boundary.totalLatency();
    *out=value;
}); }
NAMPLIVI_API uint32_t namplivi_features() {
    uint32_t result=NAMPLIVI_FEATURE_PARALLEL|NAMPLIVI_FEATURE_NAM_OUTPUT|NAMPLIVI_FEATURE_NAM_METER;
    result|=NAMPLIVI_FEATURE_COMPRESSOR|NAMPLIVI_FEATURE_PEDAL_COMPRESSOR;
    result|=NAMPLIVI_FEATURE_REVERB;
    result|=NAMPLIVI_FEATURE_DELAY;
    result|=NAMPLIVI_FEATURE_NOISE_GATE;
    result|=NAMPLIVI_FEATURE_NAM_TONE_STACK;
    result|=NAMPLIVI_FEATURE_NAM_IR|NAMPLIVI_FEATURE_CONVOLUTION;
#if defined(NAMPLIVI_ASIO) && NAMPLIVI_ASIO
    result|=NAMPLIVI_FEATURE_ASIO;
#elif defined(NAMPLIVI_COREAUDIO) && NAMPLIVI_COREAUDIO
    // The namplivi_asio_* calls list and open these devices too.
    result|=NAMPLIVI_FEATURE_COREAUDIO;
#endif
    return result;
}
NAMPLIVI_API int32_t namplivi_error(char* out,uint32_t cap,uint32_t* needed) { return textResult(error,out,cap,needed); }
NAMPLIVI_API int32_t namplivi_error_reason(char* out,uint32_t cap,uint32_t* needed) {
    try {
        Json values=Json::array();const char* part=reason;
        for(size_t i=1;i<reasonParts;++i) {part+=std::strlen(part)+1;values.push_back(part);}
        return textResult(Json{{"text",reason},{"values",values}}.dump(-1,' ',false,Json::error_handler_t::replace),out,cap,needed);
    } catch(...) {return NAMPLIVI_ERROR;}
}
NAMPLIVI_API int32_t namplivi_create(uint64_t* handle) { return guard([&] { require(handle,npl::tr("Handle pointer missing."));
#if !defined(NAMPLIVI_EMBEDDED) || !NAMPLIVI_EMBEDDED
    static juce::ScopedJuceInitialiser_GUI runtime; // An embedding JUCE program initialises JUCE itself.
#endif
    auto e=std::make_shared<Engine>(); std::lock_guard lock(enginesMutex);require(nextHandle!=0,npl::tr("Handles exhausted."));
    const auto h=nextHandle++;engines.emplace(h,std::move(e));*handle=h; }); }
NAMPLIVI_API int32_t namplivi_destroy(uint64_t handle) { return guard([&] {
    std::shared_ptr<Engine> e;
    { std::lock_guard lock(enginesMutex);auto it=engines.find(handle);require(it!=engines.end(),npl::tr("Stale handle."));e=it->second;engines.erase(it); }
    e->closing=true;e->muted=true;++e->wanted;
    std::lock_guard lock(e->control);e->stop();
}); }
NAMPLIVI_API int32_t namplivi_asio_drivers(uint64_t h,char* out,uint32_t cap,uint32_t* needed) {
    int result=NAMPLIVI_ERROR;int status=guard([&] {
        // The control lock is held only to read the driver that plays: loading the others' DLLs
        // takes as long as each driver wants, and the UI thread takes that lock. Only this thread
        // opens and closes the device, so the one open stays open meanwhile.
        auto e=get(h);auto type=makeType();Json j;
        j["drivers"]=Json::array();
        // The devices that play, then those that only record: Core Audio lists them apart, ASIO
        // gives each driver in both lists.
        const auto outputs=type->getDeviceNames(false),inputs=type->getDeviceNames(true);
        auto all=outputs;
        for(const auto& name:inputs)all.addIfNotAlreadyThere(name);
        for(const auto& name:all) {
            // Core Audio may list a device without a name while one comes or goes: no one could
            // choose it, and it is not a device yet. An ASIO driver always has its name.
            if(name.isEmpty())continue;
            // The driver this handle plays through is read as it is open: a second instance of it
            // would disturb the first.
            // Core Audio: the device is created for its outputs alone, and its inputs are read
            // without it, since a device created with an input asks the user for the microphone.
            const bool separate=type->hasSeparateInputsAndOutputs();
            const bool plays=outputs.contains(name),records=inputs.contains(name);
            const auto withInputs=[&](Json entry) {
                if(separate)entry["inputs"]=names(records ? npl::recordingChannels(name) : juce::StringArray());
                j["drivers"].push_back(std::move(entry));
            };
            {
                std::lock_guard lock(e->control);
                if(e->device && e->asio && e->device->getName()==name) { withInputs(asioDriver(name,e->device.get(),{}));continue; }
            }
            if(!plays) { withInputs(asioDriver(name,nullptr,{}));continue; }
#if defined(NAMPLIVI_TEST_HOOKS) && NAMPLIVI_TEST_HOOKS
            if(e->listing)e->listing(e->listingContext);
#endif
            std::lock_guard drivers(asioDrivers);
            std::unique_ptr<juce::AudioIODevice> device(type->createDevice(name,separate ? juce::String() : name));
            withInputs(asioDriver(name,device.get(),!device ? npl::tr("The device could not be created.") : load(*device)));
        }
        result=textResult(j.dump(),out,cap,needed);
    });return status==NAMPLIVI_OK ? result : status;
}
NAMPLIVI_API int32_t namplivi_device_state(uint64_t h,char* out,uint32_t cap,uint32_t* needed) {
    int result=NAMPLIVI_ERROR;int status=guard([&] {
        auto e=get(h);std::string reason;
        {std::lock_guard lock(e->deviceText);reason=e->deviceReason;}
        Json state{{"faults",e->deviceFaults.load()},{"restarts",e->deviceRestarts.load()},{"replans",e->deviceReplans.load()},
            {"lost",e->deviceLost.load()},{"reason",reason},{"output",nullptr}};
        std::lock_guard lock(e->separateMutex);
        if(const auto* s=e->separate.get()) {
            const auto& f=s->fifo;
            const bool lost=s->device && s->device->lost();
            const double inputRate=e->deviceRate;
            state["output"]={{"simulated",s->device==nullptr},{"name",s->name},{"format",s->format},
                {"rate",s->rate},{"frames",s->frames},{"bufferFrames",s->device ? s->device->bufferFrames() : 0u},
                {"streamLatency",s->device ? s->device->streamLatency() : 0u},{"endpointLatency",s->endpointLatency},
                {"targetFill",f.targetFill()},{"fill",f.fill()},{"meanDelay",f.meanDelay()},{"ratio",f.currentRatio()},
                {"nominalRatio",inputRate/s->rate},{"correctionPpm",f.correction()*1e6},
                {"underruns",f.underruns()},{"overruns",f.overruns()},{"pulls",f.pulls()},
                {"timeouts",s->device ? s->device->timeouts() : 0u},{"allocations",s->device ? s->device->allocations() : 0u},
                {"flushes",s->device ? s->device->flushes() : 0u},{"lost",lost},{"lostCode",s->device ? s->device->lostCode() : 0L}};
            if(lost) {state["lost"]=true;state["reason"]=s->device->reason();}
        }
        result=textResult(state.dump(-1,' ',false,Json::error_handler_t::replace),out,cap,needed);
    });return status==NAMPLIVI_OK ? result : status;
}
NAMPLIVI_API int32_t namplivi_wasapi_outputs(char* out,uint32_t cap,uint32_t* needed) {
    int result=NAMPLIVI_ERROR;int status=guard([&] {
        Json list{{"outputs",Json::array()}};
        for(const auto& name:namplivi::wasapiOutputs())list["outputs"].push_back(name);
        result=textResult(list.dump(-1,' ',false,Json::error_handler_t::replace),out,cap,needed);
    });return status==NAMPLIVI_OK ? result : status;
}
NAMPLIVI_API int32_t namplivi_device_settle(uint64_t h) { return guard([&] {
    auto e=get(h);std::lock_guard lock(e->control);
    const bool reopened=std::exchange(e->settle,false);
    if(!e->device || !e->asio)return;
    // Reopened by the engine first, the device is closed, which stops JUCE's timer: the driver
    // keeps the settings it took.
    if(reopened || resetPending(*e->device))reopen(*e);
}); }
NAMPLIVI_API int32_t namplivi_driver_panel(uint64_t h,const char* name,uint32_t length,uint32_t* reopened) { return guard([&] {
    require(name && length && length<=1024 && reopened,npl::tr("Invalid ASIO driver."));*reopened=0;
    const auto driver=juce::String::fromUTF8(name,static_cast<int>(length));
    auto e=get(h);
    juce::AudioIODevice* open=nullptr;
    {
        std::lock_guard lock(e->control);
        if(e->device && e->asio && e->running && e->device->getName()==driver)open=e->device.get();
    }
    if(open) {
        // Without the control lock: the panel may keep the user for minutes, and the UI thread
        // takes that lock. Only this thread opens and closes the device, so it stays.
        if(!open->showControlPanel())return;
        std::lock_guard lock(e->control);
        if(e->device.get()==open && e->running) {reopen(*e);*reopened=1;}
        return;
    }
    auto type=makeType();
    require(type->getDeviceNames(false).contains(driver),npl::tr("ASIO driver missing."));
    std::unique_ptr<juce::AudioIODevice> device;
    const auto destroy=[&] { std::lock_guard drivers(asioDrivers);device.reset(); };
    {
        std::lock_guard drivers(asioDrivers);
        device.reset(type->createDevice(driver,driver));
        require(bool(device),npl::tr("The device could not be created."));
        if(const auto failure=load(*device);failure.isNotEmpty()) {device.reset();throw Failure(failure.toStdString());}
    }
    // The panel may keep the user for minutes: the lock is not held meanwhile.
    try {device->showControlPanel();} catch(...) {destroy();throw;}
    destroy();
}); }
NAMPLIVI_API int32_t namplivi_cancel(uint64_t h,uint64_t revision) { return guard([&] { auto e=get(h);
    if(e->wanted.exchange(revision)!=revision)e->meter.cancelCurrent(namplivi::MeterReason::StructureChanged); }); }
NAMPLIVI_API int32_t namplivi_mute(uint64_t h,uint32_t value) { return guard([&] { require(value<=1,npl::tr("Invalid mute state."));auto e=get(h);e->suspended=value!=0;e->muted=value!=0;
    if(value)e->outputWake.raise(); }); }
NAMPLIVI_API int32_t namplivi_suspend(uint64_t h,uint32_t value) { return guard([&] { require(value<=1,npl::tr("Invalid suspension state."));auto e=get(h);e->suspended=value!=0; }); }
NAMPLIVI_API int32_t namplivi_stop(uint64_t h) { return guard([&] { auto e=get(h);
    e->meter.cancelCurrent(namplivi::MeterReason::Stopped); // Before control can wait for an in-flight loader.
    e->muted=true;++e->wanted;std::lock_guard lock(e->control);e->stop(); }); }
NAMPLIVI_API int32_t namplivi_collect(uint64_t h) { return guard([&] { auto e=get(h);std::lock_guard lock(e->control);e->reclaim(); }); }
NAMPLIVI_API int32_t namplivi_offline(uint64_t h,double rate,uint32_t block) { return guard([&] {
    auto e=get(h);std::lock_guard lock(e->control);e->stop(namplivi::MeterReason::ConfigurationChanged);e->configure(rate,static_cast<int>(block),static_cast<int>(block));e->offline=true;
}); }
NAMPLIVI_API int32_t namplivi_offline_schedule(uint64_t h,uint32_t enabled) { return guard([&] {
    require(enabled<=1,npl::tr("Invalid bench mode."));auto e=get(h);std::lock_guard lock(e->control);
    require(e->offline && !e->running && !e->pending.load() && !e->retired.load(),npl::tr("Offline bench required with no exchange pending."));
    e->offlineScheduled=enabled!=0;
}); }
NAMPLIVI_API int32_t namplivi_open(uint64_t h,const char* data,uint32_t length) { return guard([&] {
    auto json=parse(data,length);auto e=get(h);std::lock_guard lock(e->control);e->stop(namplivi::MeterReason::ConfigurationChanged);
    try {
        std::lock_guard drivers(asioDrivers);
        e->type=makeType();e->asio=true;
        const auto driver=juce::String::fromUTF8(json.at("driver").get<std::string>().c_str());
        require(e->type->getDeviceNames(false).contains(driver),deviceMissing());
        // The input device, when it is not the output one.
        auto inputDevice=driver;
        if(const auto named=json.find("inputDevice");named!=json.end() && !named->is_null()) {
            inputDevice=juce::String::fromUTF8(named->get<std::string>().c_str());
#if !(defined(NAMPLIVI_COREAUDIO) && NAMPLIVI_COREAUDIO)
            // JUCE's ASIO device takes one driver's inputs and outputs together.
            require(inputDevice==driver,npl::tr("An ASIO driver is its own input."));
#endif
            require(e->type->getDeviceNames(true).contains(inputDevice),deviceMissing());
        }
        e->inputName=inputDevice;
        e->device.reset(e->type->createDevice(driver,inputDevice));require(bool(e->device),npl::tr("The device could not be created."));
        const auto failure=load(*e->device);require(failure.isEmpty(),failure.toStdString());
        // A driver without inputs plays with silence in.
        const bool input=!e->device->getInputChannelNames().isEmpty();
        e->inChannel=json.at("inputChannel");e->outLeft=json.at("outputLeft");e->outRight=json.at("outputRight");
        require(e->inChannel>=0 && e->inChannel<64 && e->outLeft>=0 && e->outLeft<64 && e->outRight>=0 && e->outRight<64,npl::tr("Channels out of range."));
        double requestedRate=json.at("sampleRate");int requestedFrames=json.at("requestedFrames");
        // An ASIO driver whose own settings are asked for keeps them.
        if(requestedRate==0)requestedRate=e->device->getCurrentSampleRate();
        const bool preferred=requestedFrames==0;
        require(std::isfinite(requestedRate) && requestedRate>=8000 && requestedRate<=192000 && (preferred || (requestedFrames>=32 && requestedFrames<=2048)),npl::tr("Audio configuration out of range."));
        require(!input || e->inChannel<e->device->getInputChannelNames().size(),npl::tr("Input channel missing."));
        require(e->outLeft<e->device->getOutputChannelNames().size() && e->outRight<e->device->getOutputChannelNames().size(),npl::tr("Output channel missing."));
        juce::BigInteger ins,outs;if(input) ins.setBit(e->inChannel);outs.setBit(e->outLeft);outs.setBit(e->outRight);
        auto opening=e->device->open(ins,outs,requestedRate,requestedFrames);require(opening.isEmpty(),opening.toStdString());
        // JUCE's ASIO device takes a preferred size that changed since it last read it for one the
        // driver's panel changed, and plays at it: a rate set by the open changes it too (measured:
        // FlexASIO at 44100 Hz played 882 frames for 256 asked). Opened again at that rate, the
        // size asked holds.
        if(!preferred && e->device->getCurrentBufferSizeSamples()!=requestedFrames
            && e->device->getAvailableBufferSizes().contains(requestedFrames)) {
            opening=e->device->open(ins,outs,requestedRate,requestedFrames);require(opening.isEmpty(),opening.toStdString());
        }
        e->preferredAtOpen=e->device->getDefaultBufferSize(); // Read again by the open, at its rate.
        const int physicalLeft=e->outLeft, physicalRight=e->outRight;
        e->inChannel=0;
        e->outLeft=namplivi::outputSlot(physicalLeft,physicalRight);
        e->outRight=namplivi::outputSlot(physicalRight,physicalLeft);
        if(const auto output=json.find("output");output!=json.end() && !output->is_null())openSeparate(*e,output->get<std::string>());
        play(*e);
        require(e->device->isPlaying(),npl::tr("The device did not start."));
    } catch(...) { e->starting=false;e->stop();throw; }
}); }
NAMPLIVI_API int32_t namplivi_plan(uint64_t h,const char* data,uint32_t length,uint64_t revision) { return guard([&] {
    auto e=get(h);std::lock_guard lock(e->control);
    struct FailMuted { Engine& engine;bool committed=false;~FailMuted() { if(!committed && !engine.hosted)engine.latchMute(); } } transaction{*e};
    auto board=parse(data,length);
    require(e->offline || e->running,npl::tr("Configure the audio before loading the chain."));checkRevision(*e,revision);e->reclaim();
    if(!e->hosted && e->pending.load(std::memory_order_acquire))throw Failure(npl::tr("A plan is still waiting for the audio thread."),NAMPLIVI_BUSY);
    require(e->meterPlanPublication!=UINT64_MAX,npl::tr("Plan publication identifiers exhausted."));
    auto next=compile(*e,board,revision);checkRevision(*e,revision);
    auto mailbox=next->parameters;
    mailbox->meterPublication=e->meterPlanPublication+1;
    // Allocate weak-cache entries before publishing. Failure cannot leave a half-committed plan.
    for(size_t i=0;i<next->nodes.size();++i)for(const auto& node:{next->nodes[i].node,next->nodes[i].ir,next->nodes[i].output})if(node) {
        const auto& id=mailbox->ids[i];e->nodeCache.insert_or_assign(std::to_string(id.size())+":"+id+node->signature,node);
    }
    checkRevision(*e,revision);
    // Even an accepted same-revision publication replaces the prepared identity,
    // parameter mailbox and (offline) adapter. End observation before it is visible.
    // All fallible preparation/admission is complete. Control is the only pending
    // writer, and audio only removes it: the empty slot checked above stays empty.
    e->meter.cancelCurrent(namplivi::MeterReason::StructureChanged);
    e->meterPlanPublication=mailbox->meterPublication;
    if(e->offline && !e->offlineScheduled) { delete e->active;e->active=next.release();e->stats.appliedRevision=revision;e->fade=0;e->input.fill(0);e->inputRight.fill(0);e->output.fill(0);e->outputRight.fill(0);e->cursor=0;e->boundary.clear();e->telemetry.store(e->stats); }
    else {
        // Hosted, a plan the audio thread has not taken is replaced: only control writes the slot,
        // and whichever of the two exchanges gets the old plan owns it.
        if(e->hosted)delete e->pending.exchange(nullptr,std::memory_order_acq_rel);
        e->pending.store(next.release(),std::memory_order_release);
    }
    e->parameterControl=std::move(mailbox);++e->planBuilds;
    transaction.committed=true;
}); }
NAMPLIVI_API int32_t namplivi_parameters(uint64_t h,const char* data,uint32_t length,uint64_t revision) { return guard([&] {
    auto updates=parse(data,length);auto e=get(h);std::lock_guard lock(e->control);
    require(e->offline || e->running,npl::tr("Audio not configured."));checkRevision(*e,revision);
    auto& mailbox=e->parameterControl;
    require(mailbox && mailbox->revision==revision,npl::tr("Stale parameter revision."));
    require(updates.is_array() && updates.size()==mailbox->ids.size(),npl::tr("Incomplete parameter state."));
    ParameterFrame frame{};frame.sequence=mailbox->published+1;
    require(frame.sequence!=0,npl::tr("Parameter sequences exhausted."));
    std::array<bool,32> seen{};
    for(const auto& item:updates) {
        require(item.is_object() && item.size()==2 && item.contains("id") && item.contains("parameters"),npl::tr("Invalid parameter shape."));
        const auto id=item.at("id").get<std::string>();
        const auto found=std::find(mailbox->ids.begin(),mailbox->ids.end(),id);
        require(found!=mailbox->ids.end(),npl::tr("Unknown parameter block."));
        const auto index=static_cast<size_t>(found-mailbox->ids.begin());
        require(!seen[index],npl::tr("Duplicate parameters."));seen[index]=true;
        frame.nodes[index]=parameterValues(item.at("parameters"),mailbox->processors[index],mailbox->kinds[index]);
        if(mailbox->kinds[index]==0 && mailbox->processors[index]==2) {
            const auto [input,rendered]=mailbox->delayChannels[index];
            require(namplivi::delayChannels(frame.nodes[index],input)==rendered,npl::tr("This change of delay mode needs a new plan."));
        }
        if(mailbox->kinds[index]==0 && mailbox->processors[index]==0) {
            require(frame.nodes[index][namplivi::IrEnabled]==0 || mailbox->irReady[index],npl::tr("No IR prepared for this block."));
            namplivi::prepareOutputParameters(frame.nodes[index],namplivi::normalizationInfo(mailbox->modelLevels[index]),mailbox->namActive[index]);
        }
    }
    checkRevision(*e,revision);e->meter.cancelCurrent(namplivi::MeterReason::ParametersChanged);mailbox->latest.store(frame);mailbox->published=frame.sequence;
}); }
NAMPLIVI_API int32_t namplivi_parameter_poll(uint64_t h,NampliviParameterTelemetry* out,uint32_t size) { return guard([&] {
    require(out && size==sizeof(NampliviParameterTelemetry),npl::tr("Incompatible parameter telemetry size."));
    auto e=get(h);std::lock_guard lock(e->control);
    NampliviParameterTelemetry value{};value.size=sizeof(value);value.abi=1;value.modelLoads=e->modelLoads;value.planBuilds=e->planBuilds;
    if(auto& mailbox=e->parameterControl) {
        value.structureRevision=mailbox->revision;value.publishedSequence=mailbox->published;value.appliedSequence=mailbox->applied.load(std::memory_order_acquire);
    }
    *out=value;
}); }
NAMPLIVI_API int32_t namplivi_nam_meter_start(uint64_t h,const char* id,uint32_t length,uint64_t revision,uint64_t sequence,uint64_t* requestId) {
    return guard([&] {
        require(id && requestId && length>0 && length<=128,npl::tr("Invalid measurement identity or pointer."));
        const std::string nodeId(id,length);require(nodeId.find('\0')==std::string::npos,npl::tr("Measurement identity contains NUL."));
        (void)Json(nodeId).dump(); // strict UTF-8 validation, outside audio
        auto e=get(h);std::lock_guard lock(e->control);
        require(e->offline || e->running,npl::tr("Configure the audio before a measurement."));
        const auto& mailbox=e->parameterControl;require(bool(mailbox),npl::tr("No plan prepared for the measurement."));
        if(mailbox->revision!=revision || mailbox->published!=sequence || e->wanted.load()!=revision)
            throw Failure(npl::tr("Stale measurement revision."),NAMPLIVI_CANCELLED);
        const auto found=std::find(mailbox->ids.begin(),mailbox->ids.end(),nodeId);
        require(found!=mailbox->ids.end(),npl::tr("Measurement node missing from the plan."));
        const auto index=static_cast<size_t>(found-mailbox->ids.begin());
        require(mailbox->kinds[index]==0 && mailbox->processors[index]==0,npl::tr("The measurement needs a NAM block."));
        require(e->nextMeterId<namplivi::NamMeter::MaximumId && !e->meterFramesExhausted.load(),npl::tr("Measurement identifiers or frames exhausted."));
        Engine::MeterControl next;auto& command=next.command;
        command.id=e->nextMeterId+1;command.configuration=e->configurationRevision;command.revision=revision;command.sequence=sequence;
        command.publication=mailbox->meterPublication;
        command.nodeIndex=static_cast<uint32_t>(index);command.target=static_cast<uint32_t>(std::ceil(2*e->rate));
        command.channels={1,mailbox->namChannels[index][0],mailbox->namChannels[index][1]};
        command.availability={namplivi::MeterAvailability::Available,
            mailbox->namActive[index] ? namplivi::MeterAvailability::Available : namplivi::MeterAvailability::Bypassed,
            mailbox->namActive[index] ? namplivi::MeterAvailability::Available : namplivi::MeterAvailability::Bypassed};
        next.nodeId=nodeId;next.modelHash=mailbox->modelHashes[index];next.rate=e->rate;next.source=e->hosted ? 2u : e->offline ? 1u : 3u;
        next.last.id=command.id;next.last.channels=command.channels;next.last.availability=command.availability;
        checkRevision(*e,revision);
        e->meterControl=std::move(next);e->nextMeterId=e->meterControl.command.id;
        e->meter.request(e->meterControl.command);*requestId=e->nextMeterId;
    });
}
NAMPLIVI_API int32_t namplivi_nam_meter_cancel(uint64_t h,uint64_t requestId) {return guard([&] {
    auto e=get(h);const auto current=namplivi::NamMeter::id(e->meter.status());
    require(requestId && requestId<=current,npl::tr("Invalid measurement identifier."));
    if(!e->meter.cancel(requestId,namplivi::MeterReason::UserCancelled))throw Failure(npl::tr("Measurement replaced."),NAMPLIVI_CANCELLED);
});}
NAMPLIVI_API int32_t namplivi_nam_meter_poll(uint64_t h,char* out,uint32_t capacity,uint32_t* needed) {
    int result=NAMPLIVI_ERROR;const int status=guard([&] {
        auto e=get(h);std::lock_guard lock(e->control);const auto state=e->meterView();
        const auto& description=e->meterControl;const auto& command=description.command;const auto& values=description.last;
        Json snapshot={{"requestId",command.id},{"state",static_cast<uint32_t>(namplivi::NamMeter::state(state))},
            {"reason",static_cast<uint32_t>(namplivi::NamMeter::reason(state))},{"configurationRevision",command.configuration},
            {"structureRevision",command.revision},{"parameterSequence",command.sequence},{"sourceKind",description.source},
            {"nodeId",command.id ? Json(description.nodeId) : Json()},{"modelSha256",description.modelHash.empty() ? Json() : Json(description.modelHash)},
            {"sampleRate",command.id ? Json(description.rate) : Json()},{"targetFrames",command.target},
            {"firstFrame",values.firstFrame==UINT64_MAX ? Json() : Json(values.firstFrame)},{"framesObserved",values.frames},{"taps",Json::array()}};
        for(uint32_t t=0;t<3;++t) {
            Json channels=Json::array();
            for(uint32_t c=0;c<values.channels[t];++c) {
                const auto& v=values.data[t][c];
                channels.push_back({{"count",v.count},{"peak",v.count ? Json(v.peak) : Json()},{"rms",v.count ? Json(v.rms()) : Json()},
                    {"fullScaleCount",v.fullScaleCount},{"nonFiniteCount",v.nonFiniteCount},{"unpairedNonFiniteCount",v.unpairedNonFiniteCount}});
            }
            snapshot["taps"].push_back({{"tapId",t},{"availability",static_cast<uint32_t>(values.availability[t])},{"channels",channels}});
        }
        const auto text=snapshot.dump();require(text.size()<16384,npl::tr("Measurement too large."));result=textResult(text,out,capacity,needed);
    });return status==NAMPLIVI_OK ? result : status;
}
NAMPLIVI_API int32_t namplivi_nam_output_info(uint64_t h,char* out,uint32_t capacity,uint32_t* needed) {
    int result=NAMPLIVI_ERROR;const int status=guard([&] {
        auto e=get(h);std::lock_guard lock(e->control);
        Json snapshot={{"structureRevision",0},{"publishedSequence",0},{"appliedSequence",0},{"nodes",Json::array()}};
        if(const auto& mailbox=e->parameterControl) {
            ParameterFrame frame{};
            if(!mailbox->latest.load(frame))throw Failure(npl::tr("Parameters busy."),NAMPLIVI_BUSY);
            snapshot["structureRevision"]=mailbox->revision;snapshot["publishedSequence"]=mailbox->published;
            snapshot["appliedSequence"]=mailbox->applied.load(std::memory_order_acquire);
            auto number=[](const std::optional<double>& value) {return value ? Json(*value) : Json();};
            for(size_t i=0;i<mailbox->ids.size();++i)if(mailbox->kinds[i]==0 && mailbox->processors[i]==0) {
                const auto& levels=mailbox->modelLevels[i];const auto info=namplivi::normalizationInfo(levels);
                const auto& values=frame.nodes[i];
                Json target;
                if(values[namplivi::OutputMode]==0 || info.correction)target=values[namplivi::OutputGainDb]+(values[namplivi::OutputMode]==1 ? *info.correction : 0);
                snapshot["nodes"].push_back({{"nodeId",mailbox->ids[i]},{"modelSha256",levels ? Json(mailbox->modelHashes[i]) : Json()},
                    {"active",mailbox->namActive[i]},
                    {"normalization",{{"availability",static_cast<uint32_t>(info.availability)},{"loudnessDb",number(info.loudness)},{"correctionDb",number(info.correction)}}},
                    {"inputLevelDbu",levels ? number(levels->inputLevel) : Json()}, {"outputLevelDbu",levels ? number(levels->outputLevel) : Json()},
                    {"requestedMode",static_cast<uint32_t>(values[namplivi::OutputMode])},{"outputGainDb",values[namplivi::OutputGainDb]},{"targetGainDb",target}});
            }
        }
        const auto bytes=snapshot.dump();require(bytes.size()<65536,npl::tr("NAM output state too large."));
        result=textResult(bytes,out,capacity,needed);
    });return status==NAMPLIVI_OK ? result : status;
}
NAMPLIVI_API int32_t namplivi_poll(uint64_t h,NampliviTelemetry* out,uint32_t size) { return guard([&] {
    require(out && size==sizeof(NampliviTelemetry),npl::tr("Incompatible telemetry size."));auto e=get(h);
    NampliviTelemetry copy{};if(!e->telemetry.load(copy)) throw Failure(npl::tr("Telemetry busy."),NAMPLIVI_BUSY);
    copy.running=e->running;copy.muted=e->muted || e->suspended;*out=copy;
}); }
NAMPLIVI_API int32_t namplivi_process(uint64_t h,const float* in,float* out,uint32_t frames) { return guard([&] {
    require(in && out && frames>0 && frames<=namplivi::MaximumDeviceFrames,npl::tr("Invalid buffers or size."));auto e=get(h);std::lock_guard lock(e->control);
    require(e->offline && !e->running,npl::tr("Injection available only without a device."));e->process(in,out,static_cast<int>(frames));
}); }
NAMPLIVI_API int32_t namplivi_process_stereo(uint64_t h,const float* in,float* left,float* right,uint32_t frames) { return guard([&] {
    require(in && left && right && frames>0 && frames<=namplivi::MaximumDeviceFrames,npl::tr("Invalid stereo buffers or size."));
    const auto l=reinterpret_cast<uintptr_t>(left),r=reinterpret_cast<uintptr_t>(right);
    require(l<r ? r-l>=frames*sizeof(float) : l-r>=frames*sizeof(float),npl::tr("The stereo outputs must be distinct."));
    auto e=get(h);std::lock_guard lock(e->control);
    require(e->offline && !e->running,npl::tr("Injection available only without a device."));e->process(in,left,static_cast<int>(frames),right);
}); }
NAMPLIVI_API int32_t namplivi_host_prepare(uint64_t h,double rate,uint32_t block) { return guard([&] {
    auto e=get(h);std::lock_guard lock(e->control);e->stop(namplivi::MeterReason::ConfigurationChanged);
    e->configure(rate,static_cast<int>(block),static_cast<int>(block));
    e->offline=true;e->offlineScheduled=true;e->hosted=true;e->suspended=false;e->muted=false;
}); }
NAMPLIVI_API int32_t namplivi_host_audio(uint64_t h,NampliviHostAudio** out) { return guard([&] {
    require(out!=nullptr,npl::tr("Audio pointer missing."));auto e=get(h);std::lock_guard lock(e->control);
    require(e->hosted,npl::tr("Engine not prepared for a host."));*out=reinterpret_cast<NampliviHostAudio*>(e.get());
}); }
NAMPLIVI_API void namplivi_host_render(NampliviHostAudio* audio,const float* in,const float* inRight,float* left,float* right,uint32_t frames) {
    if(!left || !right || frames==0)return;
    if(!audio || frames>namplivi::BoundaryMaximumFrames) {std::fill_n(left,frames,0.f);std::fill_n(right,frames,0.f);return;}
    reinterpret_cast<Engine*>(audio)->process(in,left,static_cast<int>(frames),right,false,in ? inRight : nullptr);
}
NAMPLIVI_API void namplivi_host_tempo(NampliviHostAudio* audio,double bpm) {
    if(!audio)return;
    reinterpret_cast<Engine*>(audio)->hostTempo.store(std::isfinite(bpm) && bpm>0 ? bpm : 0,std::memory_order_relaxed);
}
NAMPLIVI_API int32_t namplivi_input_channels(uint64_t h,uint32_t channels) { return guard([&] {
    require(channels==1 || channels==2,npl::tr("Invalid number of input channels."));
    auto e=get(h);std::lock_guard lock(e->control);e->inputChannels=channels;
}); }
#if defined(NAMPLIVI_TEST_HOOKS) && NAMPLIVI_TEST_HOOKS
namespace {
// A driver's own settings, which outlive the devices made of it, as an ASIO driver's do.
// resetRequested stands for the timer on which JUCE's ASIO device carries out a reset the driver
// asked for: closing the device stops it.
struct TestDriver {
    double rate;int frames;bool resetRequested=false;
};
// A device that does what a test tells it, as JUCE's devices do by themselves: stop, start again
// with other settings, or fail to. Like JUCE's ASIO device, it keeps the rate it was opened at
// when its driver changes by itself.
struct TestDevice final : juce::AudioIODevice {
    std::shared_ptr<TestDriver> driver;
    double rate;int frames;bool opened=true;juce::String failure;juce::AudioIODeviceCallback* callback=nullptr;
    explicit TestDevice(std::shared_ptr<TestDriver> d):AudioIODevice("Test","Test"),driver(std::move(d)),rate(driver->rate),frames(driver->frames) {}
    juce::StringArray getOutputChannelNames() override { return {"1","2"}; }
    juce::StringArray getInputChannelNames() override { return {"1"}; }
    juce::Array<double> getAvailableSampleRates() override { return {rate}; }
    juce::Array<int> getAvailableBufferSizes() override { return {frames}; }
    int getDefaultBufferSize() override { return frames; }
    juce::String open(const juce::BigInteger&,const juce::BigInteger&,double r,int f) override {
        if(r>0)driver->rate=r;
        rate=driver->rate;frames=f>0 ? f : driver->frames;opened=true;return {};
    }
    void close() override { opened=false;driver->resetRequested=false; }
    bool isOpen() override { return opened; }
    // As JUCE's ASIO device: the callback hears of the start before its first buffer.
    void start(juce::AudioIODeviceCallback* c) override { if(c) {c->audioDeviceAboutToStart(this);callback=c;} }
    void stop() override { auto* last=callback;callback=nullptr;if(last)last->audioDeviceStopped(); }
    bool isPlaying() override { return callback!=nullptr; }
    juce::String getLastError() override { return failure; }
    int getCurrentBufferSizeSamples() override { return frames; }
    double getCurrentSampleRate() override { return rate; }
    int getCurrentBitDepth() override { return 32; }
    juce::BigInteger getActiveOutputChannels() const override { juce::BigInteger b;b.setRange(0,2,true);return b; }
    juce::BigInteger getActiveInputChannels() const override { juce::BigInteger b;b.setBit(0);return b; }
    int getOutputLatencyInSamples() override { return 96; }
    int getInputLatencyInSamples() override { return 64; }
};
// The simulated driver's one device name, made into devices that share its settings.
struct TestDeviceType final : juce::AudioIODeviceType {
    std::shared_ptr<TestDriver> driver;
    explicit TestDeviceType(std::shared_ptr<TestDriver> d):AudioIODeviceType("Test"),driver(std::move(d)) {}
    void scanForDevices() override {}
    juce::StringArray getDeviceNames(bool) const override { return {"Test"}; }
    int getDefaultDeviceIndex(bool) const override { return 0; }
    int getIndexOfDevice(juce::AudioIODevice*,bool) const override { return 0; }
    bool hasSeparateInputsAndOutputs() const override { return false; }
    juce::AudioIODevice* createDevice(const juce::String&,const juce::String&) override { return new TestDevice(driver); }
};
// Empty when `device` is not the test's.
std::optional<bool> testResetPending(juce::AudioIODevice& device) {
    if(auto* test=dynamic_cast<TestDevice*>(&device))return test->driver->resetRequested;
    return std::nullopt;
}
TestDevice* testDevice(Engine& e) {
    std::lock_guard lock(e.control);
    auto* device=dynamic_cast<TestDevice*>(e.device.get());require(device!=nullptr,"No test device open.");
    return device;
}
}
NAMPLIVI_API int32_t namplivi_test_device_open(uint64_t h,double rate,uint32_t frames) { return guard([&] {
    auto e=get(h);std::lock_guard lock(e->control);e->stop(namplivi::MeterReason::ConfigurationChanged);
    require(frames>0 && frames<=namplivi::MaximumDeviceFrames,"Test period out of range.");
    e->device=std::make_unique<TestDevice>(std::make_shared<TestDriver>(TestDriver{rate,static_cast<int>(frames)}));e->asio=false;
    e->inChannel=0;e->outLeft=0;e->outRight=1;
    play(*e);
}); }
NAMPLIVI_API int32_t namplivi_test_separate_open(uint64_t h,double rate,uint32_t frames,double outputRate,uint32_t outputFrames) { return guard([&] {
    auto e=get(h);std::lock_guard lock(e->control);e->stop(namplivi::MeterReason::ConfigurationChanged);
    require(frames>0 && frames<=namplivi::MaximumDeviceFrames && outputFrames>0 && outputFrames<=namplivi::DriftFifo::MaximumPull && outputRate>=8000,"Test period out of range.");
    e->device=std::make_unique<TestDevice>(std::make_shared<TestDriver>(TestDriver{rate,static_cast<int>(frames)}));e->asio=false;
    e->inChannel=0;e->outLeft=0;e->outRight=1;
    auto separate=std::make_unique<Engine::Separate>();
    separate->name="Test";separate->format="float32 2 ch";separate->rate=outputRate;separate->frames=outputFrames;separate->endpointLatency=outputFrames;
    separate->fifo.prepare(rate,outputRate,frames,outputFrames);
    {std::lock_guard text(e->separateMutex);e->separate=std::move(separate);}
    play(*e);
}); }
NAMPLIVI_API int32_t namplivi_test_separate_wasapi(uint64_t h,double rate,uint32_t frames,const char* name,uint32_t length) { return guard([&] {
    auto e=get(h);std::lock_guard lock(e->control);e->stop(namplivi::MeterReason::ConfigurationChanged);
    require(frames>0 && frames<=namplivi::MaximumDeviceFrames && name && length,"Test period out of range.");
    e->device=std::make_unique<TestDevice>(std::make_shared<TestDriver>(TestDriver{rate,static_cast<int>(frames)}));e->asio=false;
    e->inChannel=0;e->outLeft=0;e->outRight=1;
    try {
        openSeparate(*e,std::string(name,length));
        play(*e);
    } catch(...) { e->starting=false;e->stop();throw; }
}); }
NAMPLIVI_API int32_t namplivi_test_output_render(uint64_t h,float* left,float* right,uint32_t frames) { return guard([&] {
    require(left && right && frames>0 && frames<=namplivi::DriftFifo::MaximumPull,"Invalid test buffers.");
    auto e=get(h);std::lock_guard lock(e->control);require(e->separate!=nullptr,"No separate output open.");
    e->separate->fifo.pull(left,right,frames,e->muted.load());
}); }
NAMPLIVI_API int32_t namplivi_test_wasapi_shared(const char* name,uint32_t length,char* out,uint32_t cap,uint32_t* needed) {
    int result=NAMPLIVI_ERROR;int status=guard([&] {
        require(name && length,"Name missing.");
        namplivi::WasapiOutput output(std::string(name,length));
        const Json format{{"rate",output.rate()},{"frames",output.frames()},{"bufferFrames",output.bufferFrames()},
            {"streamLatency",output.streamLatency()},{"latency",output.latency()},{"format",output.format()}};
        result=textResult(format.dump(),out,cap,needed);
    });return status==NAMPLIVI_OK ? result : status;
}
NAMPLIVI_API int32_t namplivi_test_driver_open(uint64_t h,double rate,uint32_t frames) { return guard([&] {
    auto e=get(h);std::lock_guard lock(e->control);e->stop(namplivi::MeterReason::ConfigurationChanged);
    require(frames>0 && frames<=namplivi::MaximumDeviceFrames,"Test period out of range.");
    e->type=std::make_unique<TestDeviceType>(std::make_shared<TestDriver>(TestDriver{rate,static_cast<int>(frames)}));e->asio=true;
    e->device.reset(e->type->createDevice("Test","Test"));
    e->device->open(e->device->getActiveInputChannels(),e->device->getActiveOutputChannels(),rate,static_cast<int>(frames));
    e->preferredAtOpen=e->device->getDefaultBufferSize();
    e->inChannel=0;e->outLeft=0;e->outRight=1;
    play(*e);
}); }
NAMPLIVI_API int32_t namplivi_test_device_render(uint64_t h,const float* input,float* left,float* right,uint32_t frames,uint32_t outputs) { return guard([&] {
    require(input && left && frames>0 && frames<=namplivi::MaximumDeviceFrames && outputs>=1 && outputs<=2 && (outputs==1 || right),"Invalid test buffers.");
    auto e=get(h);auto* device=testDevice(*e);
    float* outs[]{left,right};const float* ins[]{input};
    if(device->callback)device->callback->audioDeviceIOCallbackWithContext(ins,1,outs,static_cast<int>(outputs),static_cast<int>(frames),{});
    else {std::fill_n(left,frames,0.f);if(outputs==2)std::fill_n(right,frames,0.f);}
}); }
NAMPLIVI_API int32_t namplivi_test_device_event(uint64_t h,uint32_t event,double rate,uint32_t frames,const char* text,uint32_t length) { return guard([&] {
    require(event<=4 && (length==0 || text),"Invalid test event.");
    const auto words=juce::String::fromUTF8(text ? text : "",static_cast<int>(length));
    auto e=get(h);auto* device=testDevice(*e);
    switch(event) {
    case 0: // JUCE's reset: stop, open again with the driver's settings, start the same callback.
        device->stop();device->rate=rate;device->frames=static_cast<int>(frames);device->opened=true;device->failure={};
        device->start(e.get());break;
    case 1: // A reset whose reopening fails: JUCE still starts the callback, the device closed.
        device->stop();device->opened=false;device->failure=words;device->start(e.get());break;
    case 2: e->audioDeviceError(words);break;
    case 3: device->stop();device->opened=false;break; // A device gone: JUCE stops it.
    case 4: device->driver->rate=rate;device->driver->frames=static_cast<int>(frames);device->driver->resetRequested=true;break;
    }
}); }
NAMPLIVI_API int32_t namplivi_hold_control(uint64_t h,void (*held)(void*),void* context) { return guard([&] {
    require(held!=nullptr,"Function missing.");
    auto e=get(h);std::lock_guard control(e->control);std::lock_guard table(enginesMutex);
    held(context);
}); }
NAMPLIVI_API int32_t namplivi_test_listing(uint64_t h,void (*listing)(void*),void* context) { return guard([&] {
    auto e=get(h);std::lock_guard control(e->control);e->listing=listing;e->listingContext=context;
}); }
NAMPLIVI_API int32_t namplivi_test_device_tap(uint64_t h,void (*tap)(void*,const float*,float*,float*,int),void* context) { return guard([&] {
    auto e=get(h);std::lock_guard control(e->control);
    require(!e->running && !e->device,"A device is open.");
    e->tap=tap;e->tapContext=context;
}); }
#endif
