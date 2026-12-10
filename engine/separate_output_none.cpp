// The separate output on a system without WASAPI (macOS): none is offered, so none is ever opened.
// A device's own outputs carry the sound; on macOS an aggregate device made in Audio MIDI Setup
// joins an input and an output that are separate devices.
#include "wasapi_output.h"
#include "refusal.h"

namespace namplivi {
std::vector<std::string> wasapiOutputs() { return {}; }

OutputWake::OutputWake() {}
OutputWake::~OutputWake() {}
void OutputWake::raise() noexcept { count.fetch_add(1,std::memory_order_release); }

struct WasapiOutput::State {
    std::string name;
};
WasapiOutput::WasapiOutput(const std::string& name) {
    throw Reason(npl::tr("Configured output device absent: {0}. Choose another one in Audio configuration."),{name});
}
WasapiOutput::~WasapiOutput()=default;
void WasapiOutput::start(DriftFifo&,const std::atomic<bool>&,const OutputWake&) {}
double WasapiOutput::rate() const noexcept { return 0; }
uint32_t WasapiOutput::frames() const noexcept { return 0; }
uint32_t WasapiOutput::latency() const noexcept { return 0; }
uint32_t WasapiOutput::bufferFrames() const noexcept { return 0; }
uint32_t WasapiOutput::streamLatency() const noexcept { return 0; }
const std::string& WasapiOutput::name() const noexcept { return state->name; }
const std::string& WasapiOutput::format() const noexcept { return state->name; }
uint64_t WasapiOutput::timeouts() const noexcept { return 0; }
uint64_t WasapiOutput::allocations() const noexcept { return 0; }
uint64_t WasapiOutput::flushes() const noexcept { return 0; }
bool WasapiOutput::lost() const noexcept { return false; }
std::string WasapiOutput::reason() const { return {}; }
long WasapiOutput::lostCode() const noexcept { return 0; }
}
