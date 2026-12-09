#pragma once
// A WASAPI render endpoint, opened in shared mode, that plays what a DriftFifo gives, on a thread
// of its own, the whole COM life of its client on that thread. The input device's callback stays
// the clock master.
#include "drift_fifo.h"
#include <atomic>
#include <cstdint>
#include <memory>
#include <optional>
#include <string>
#include <vector>

namespace namplivi {
// How a sample of an endpoint's shared format is written.
enum class SampleKind { Float32,Int16,Int24,Int32 };
// The kind of a shared format's samples, or none when Namplivi does not write that format:
// 32-bit float, or 16, 24 or 32-bit integer, each frame `channels` samples of `bits` bits packed.
// Anything else would make the writer step past the endpoint's buffer.
inline std::optional<SampleKind> sampleKind(bool isFloat,bool isInteger,uint32_t bits,uint32_t channels,uint32_t blockAlign) noexcept {
    if(channels==0 || blockAlign!=channels*bits/8)return std::nullopt;
    if(isFloat)return bits==32 ? std::optional(SampleKind::Float32) : std::nullopt;
    if(!isInteger)return std::nullopt;
    switch(bits) {
    case 16: return SampleKind::Int16;
    case 24: return SampleKind::Int24;
    case 32: return SampleKind::Int32;
    default: return std::nullopt;
    }
}

// The render endpoints active now, by their friendly names, as Windows' sound settings show them.
std::vector<std::string> wasapiOutputs();

// An event that wakes an endpoint's thread at once, outside its device's period: raised by every
// mute, the emergency one or one the engine latches on a fault, so that the endpoint drops the
// sound it already queued. Each raise is counted: a mute lifted and set again before the thread
// wakes is still one drop. It outlives every endpoint it is given to.
class OutputWake {
public:
    OutputWake();
    ~OutputWake();
    OutputWake(const OutputWake&)=delete;
    OutputWake& operator=(const OutputWake&)=delete;
    void raise() noexcept;
    uint64_t raised() const noexcept { return count.load(std::memory_order_acquire); }
    void* handle() const noexcept { return event; }
private:
    void* event=nullptr;
    std::atomic<uint64_t> count{0};
};

class WasapiOutput {
public:
    // Opens the endpoint named `name` in shared mode and reads its format; nothing plays until
    // start(). Throws a namplivi::Reason.
    explicit WasapiOutput(const std::string& name);
    ~WasapiOutput();
    WasapiOutput(const WasapiOutput&)=delete;
    WasapiOutput& operator=(const WasapiOutput&)=delete;

    // Starts the thread pulling from `fifo`, prepared for rate() and frames(). `muted` silences
    // at once; when it turns on, `wake` raised, the endpoint also drops what it queued. Throws a
    // namplivi::Reason when the endpoint does not start.
    void start(DriftFifo& fifo,const std::atomic<bool>& muted,const OutputWake& wake);

    double rate() const noexcept;
    // The frames one wake-up writes, usually: the device period.
    uint32_t frames() const noexcept;
    // The frames kept queued in the endpoint at most, after a write, plus its stream latency: what
    // the endpoint adds to the delay, at its rate.
    uint32_t latency() const noexcept;
    uint32_t bufferFrames() const noexcept;
    uint32_t streamLatency() const noexcept;
    const std::string& name() const noexcept;
    // The format the endpoint plays, as text: "float32 2 ch", "int16 2 ch"…
    const std::string& format() const noexcept;
    // Wake-ups that found no event within their wait, and allocations seen on the render thread.
    uint64_t timeouts() const noexcept;
    uint64_t allocations() const noexcept;
    // The times the endpoint dropped its queue for the emergency mute.
    uint64_t flushes() const noexcept;
    // The endpoint stopped playing by itself: removed, disabled, taken by another application.
    // Its reason, a whole English tr() sentence, empty while it plays; its WASAPI code.
    bool lost() const noexcept;
    std::string reason() const;
    long lostCode() const noexcept;

    struct State;
private:
    std::unique_ptr<State> state;
};
}
