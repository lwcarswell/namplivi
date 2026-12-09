#pragma once
#include "processing_node.h"
#include "rt/seqlock.h"
#include <algorithm>
#include <cmath>
#include <limits>

namespace namplivi {
enum class MeterState : uint32_t { Idle,Waiting,Measuring,Completed,Cancelled,Unavailable };
enum class MeterReason : uint32_t { None,UserCancelled,Replaced,StructureChanged,ParametersChanged,Stopped,
    ConfigurationChanged,DeviceChanged,DeviceFault,NonFinite,ProcessingFault,InputUnavailable,FrameCounterOverflow };
enum class MeterAvailability : uint32_t { Available,Bypassed,ModelNotPrepared,InputUnavailable,NotObserved,Incomplete };
struct MeterChannel {
    uint64_t count=0,fullScaleCount=0,nonFiniteCount=0,unpairedNonFiniteCount=0;
    double peak=0,scale=0,squares=0;
    void add(double value) noexcept {
        if(!std::isfinite(value)) {++nonFiniteCount;return;}
        ++count;const double a=std::abs(value);peak=std::max(peak,a);if(a>=1)++fullScaleCount;
        if(a==0)return;
        if(a>scale) {const double r=scale/a;squares=1+squares*r*r;scale=a;}
        else {const double r=a/scale;squares+=r*r;}
    }
    double rms() const noexcept {return count ? scale*std::sqrt(std::clamp(squares/double(count),0.0,1.0)) : 0;}
};
struct MeterCommand {
    uint64_t id=0,configuration=0,revision=0,sequence=0,publication=0;
    uint32_t nodeIndex=0,target=0;
    std::array<uint32_t,3> channels{};
    std::array<MeterAvailability,3> availability{};
};
struct MeterResult {
    uint64_t id=0,firstFrame=UINT64_MAX,frames=0;
    std::array<uint32_t,3> channels{};
    std::array<MeterAvailability,3> availability{};
    std::array<std::array<MeterChannel,2>,3> data{};
};
// One block only. Counts describe filled prefixes, not the contents of old cells.
struct MeterBlock {
    uint32_t limit=0;
    std::array<std::array<std::array<double,MaxBlockFrames>,2>,3> samples{};
    std::array<std::array<uint32_t,2>,3> seen{};
    std::array<bool,MaxBlockFrames> sourcePresent{};
    void sample(uint32_t tap,uint32_t channel,uint32_t frame,double value) noexcept {
        if(frame<limit) {samples[tap][channel][frame]=value;seen[tap][channel]=frame+1;}
    }
    void copy(uint32_t tap,const double* const* input,uint32_t channels) noexcept {
        for(uint32_t c=0;c<channels;++c) {std::copy_n(input[c],limit,samples[tap][c].data());seen[tap][c]=limit;}
    }
};
class NamMeter {
    nam::rt::Seqlock<MeterCommand> command;
    nam::rt::Seqlock<MeterResult> published;
    std::atomic<uint64_t> gate{0};
    MeterCommand current{}; // audio owned
    MeterResult accumulated{}; // audio owned
    MeterBlock block{}; // audio owned
    bool observing=false;
public:
    static constexpr uint64_t MaximumId=UINT64_MAX>>8;
    static uint64_t token(uint64_t id,MeterState state,MeterReason reason=MeterReason::None) noexcept {
        return (id<<8)|(uint64_t(reason)<<3)|uint64_t(state);
    }
    static uint64_t id(uint64_t token) noexcept {return token>>8;}
    static MeterState state(uint64_t token) noexcept {return MeterState(token&7);}
    static MeterReason reason(uint64_t token) noexcept {return MeterReason((token>>3)&31);}
    static bool active(uint64_t token) noexcept {return state(token)==MeterState::Waiting || state(token)==MeterState::Measuring;}
    uint64_t status() const noexcept {return gate.load();}
    // Control writer only, under Engine::control. All fallible preparation precedes this.
    void request(const MeterCommand& next) noexcept {command.store(next);gate.store(token(next.id,MeterState::Waiting));}
    bool read(MeterResult& out) const noexcept {return published.load(out,8);}
    bool cancel(uint64_t requestId,MeterReason why,MeterState terminal=MeterState::Cancelled) noexcept {
        auto expected=gate.load();
        for(int attempt=0;attempt<2;++attempt) {
            if(id(expected)!=requestId || requestId==0)return false;
            if(!active(expected))return true;
            if(gate.compare_exchange_strong(expected,token(requestId,terminal,why)))return true;
            // The only progression which remains active is Waiting -> Measuring.
            // A second failed strong CAS is therefore terminal or a different ID.
        }
        return id(expected)==requestId && !active(expected);
    }
    void cancelCurrent(MeterReason why) noexcept {const auto value=gate.load();cancel(id(value),why);}
    bool begin(uint64_t configuration,uint64_t revision,uint64_t sequence,uint64_t acknowledged,
        uint64_t firstFrame,uint32_t frames,const float* raw,const bool* present,uint64_t publication) noexcept {
        observing=false;auto status=gate.load();if(!active(status))return false;
        MeterCommand next{};if(!command.load(next,2) || next.id!=id(status))return false;
        if(next.configuration!=configuration) {cancel(next.id,MeterReason::ConfigurationChanged);return false;}
        // Revision/sequence may be reused by an accepted replacement plan. Its
        // pending request must wait while the old plan is still fading out.
        if(next.publication!=publication) {
            if(state(status)==MeterState::Measuring)cancel(next.id,MeterReason::StructureChanged);
            return false;
        }
        if(next.revision!=revision || next.sequence!=sequence || next.sequence!=acknowledged) {
            if(state(status)==MeterState::Measuring)cancel(next.id,next.revision!=revision ? MeterReason::StructureChanged : MeterReason::ParametersChanged);
            return false;
        }
        if(state(status)==MeterState::Waiting && !gate.compare_exchange_strong(status,token(next.id,MeterState::Measuring)))return false;
        if(next.id!=current.id) {
            current=next;accumulated={};accumulated.id=next.id;accumulated.firstFrame=firstFrame;
            accumulated.channels=next.channels;accumulated.availability=next.availability;
        }
        block.limit=std::min<uint32_t>(frames,current.target-static_cast<uint32_t>(accumulated.frames));block.seen={};
        for(uint32_t f=0;f<block.limit;++f) {block.samples[0][0][f]=raw[f];block.sourcePresent[f]=present[f];}
        block.seen[0][0]=block.limit;observing=true;return true;
    }
    MeterBlock* forNode(size_t index) noexcept {return observing && current.nodeIndex==index ? &block : nullptr;}
    void finish(bool musicalOk) noexcept {
        if(!observing)return;observing=false;
        uint32_t common=block.limit,firstNonFinite=block.limit,firstMissing=block.limit;
        bool nonFinite=false,incomplete=false;
        for(uint32_t f=0;f<block.limit;++f)if(!block.sourcePresent[f]) {firstMissing=f;break;}
        for(uint32_t t=0;t<3;++t)if(current.availability[t]==MeterAvailability::Available)
            for(uint32_t c=0;c<current.channels[t];++c) {
                const auto seen=block.seen[t][c];common=std::min(common,seen);
                if(seen<block.limit) {accumulated.availability[t]=MeterAvailability::Incomplete;incomplete=true;}
                for(uint32_t f=0;f<seen;++f)if(!std::isfinite(block.samples[t][c][f])) {firstNonFinite=std::min(firstNonFinite,f);nonFinite=true;}
            }
        common=std::min(common,firstMissing);
        if(nonFinite)common=std::min(common,firstNonFinite+1);
        // Never read the right channel of a frame where left failed before right.
        // A nonfinite value in that unpaired frame is diagnosed separately from duration.
        for(uint32_t t=0;t<3;++t)if(current.availability[t]==MeterAvailability::Available)
            for(uint32_t c=0;c<current.channels[t];++c) {
                auto& channel=accumulated.data[t][c];
                for(uint32_t f=0;f<common;++f)channel.add(block.samples[t][c][f]);
                for(uint32_t f=common;f<block.seen[t][c];++f)
                    if(!std::isfinite(block.samples[t][c][f]))++channel.unpairedNonFiniteCount;
            }
        accumulated.frames+=common;
        if(firstMissing<block.limit)accumulated.availability[0]=MeterAvailability::InputUnavailable;
        published.store(accumulated);
        if(nonFinite)cancel(current.id,MeterReason::NonFinite);
        else if(firstMissing<block.limit)cancel(current.id,MeterReason::InputUnavailable,
            accumulated.frames ? MeterState::Cancelled : MeterState::Unavailable);
        else if(!musicalOk || incomplete)cancel(current.id,MeterReason::ProcessingFault);
        else if(accumulated.frames==current.target) {
            auto expected=token(current.id,MeterState::Measuring);
            gate.compare_exchange_strong(expected,token(current.id,MeterState::Completed));
        }
    }
};
static_assert(sizeof(MeterCommand)<=128 && sizeof(MeterResult)<=512);
static_assert(sizeof(NamMeter)+sizeof(float)*MaxBlockFrames+sizeof(bool)*MaxBlockFrames<=16*1024);
}
