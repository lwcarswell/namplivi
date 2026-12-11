#pragma once
#include <stdint.h>
#ifdef _WIN32
#define NAMPLIVI_API extern "C" __declspec(dllexport)
#else
// JUCE builds with hidden symbols: the engine's API is made visible explicitly.
#define NAMPLIVI_API extern "C" __attribute__((visibility("default")))
#endif
// Control calls may block: run off UI/audio. cancel/mute stay concurrent.
// Handles never repeat. Strong references held outside audio delay destruction
// until in-flight calls return. Error text is per thread, until its next call.
// Error text is valid UTF-8, bounded to 4095 bytes at a complete code point.
// needed includes NUL; null/0 queries size; undersized output stays untouched.
enum { NAMPLIVI_OK=0, NAMPLIVI_ERROR=1, NAMPLIVI_BUFFER=2, NAMPLIVI_CANCELLED=3, NAMPLIVI_BUSY=4 };
enum { NAMPLIVI_FEATURE_PARALLEL=2u, NAMPLIVI_FEATURE_NAM_TONE_STACK=4u, NAMPLIVI_FEATURE_NAM_IR=8u, NAMPLIVI_FEATURE_NAM_OUTPUT=16u, NAMPLIVI_FEATURE_NAM_METER=32u, NAMPLIVI_FEATURE_DELAY=64u, NAMPLIVI_FEATURE_REVERB=128u, NAMPLIVI_FEATURE_COMPRESSOR=256u, NAMPLIVI_FEATURE_ASIO=512u, NAMPLIVI_FEATURE_NOISE_GATE=1024u, NAMPLIVI_FEATURE_PEDAL_COMPRESSOR=2048u, NAMPLIVI_FEATURE_CONVOLUTION=4096u, NAMPLIVI_FEATURE_COREAUDIO=8192u, NAMPLIVI_FEATURE_TUNER=16384u };
struct NampliviTelemetry {
    uint32_t size, abi;
    uint64_t callbacks, renderedBlocks, appliedRevision, faults, overloads, rtAllocations;
    double sampleRate, cpuLast, cpuMax, inputPeak, outputPeak;
    uint32_t effectiveFrames, blockFrames, inputLatency, outputLatency, adapterLatency, running, muted, reserved;
};
// Additive ABI-1 extension. Sequence is scoped to the published structure revision.
// Control counters measure successful construction, never a claim of audible output.
struct NampliviParameterTelemetry {
    uint32_t size, abi;
    uint64_t structureRevision, publishedSequence, appliedSequence, modelLoads, planBuilds;
};
// Additive ABI-1 extension. The chain always runs at chainRate; at any other device rate a
// resampling boundary stands between the two. Latencies are measured, in device frames:
// boundaryLatency the boundary's own, totalLatency the boundary plus the block adapter.
// Both depend only on the device rate and the block, never on the plan.
struct NampliviRateInfo {
    uint32_t size, abi;
    double deviceRate, chainRate;
    uint32_t boundaryActive, boundaryLatency, totalLatency, reserved;
};
// Additive ABI-1 extension: the tuner (tuner.h). On, it hears the device's input and adds its
// tone to the output, the chain's or, with bypassChain, the dry input's; wave is 0 square,
// 1 sawtooth, 2 sine, 3 triangle. Levels in dB; values out of range are brought within it.
struct NampliviTunerSettings {
    uint32_t size, enabled, bypassChain, wave;
    double referenceHz, thresholdCents, hysteresisMs, toneDb, baseDb, octaveOneDb, octaveTwoDb;
};
// The note last locked (a MIDI number) and the input's distance from it; locks counts the locks,
// so that a reader sees a new lock of the same note.
struct NampliviTunerReading {
    uint32_t size, locked;
    int32_t note, reserved;
    uint64_t locks;
    double cents, frequency;
};
NAMPLIVI_API int32_t namplivi_rate_info(uint64_t handle, NampliviRateInfo* out, uint32_t size);
NAMPLIVI_API uint32_t namplivi_abi_version();
NAMPLIVI_API uint32_t namplivi_features();
NAMPLIVI_API int32_t namplivi_create(uint64_t* handle);
NAMPLIVI_API int32_t namplivi_destroy(uint64_t handle);
NAMPLIVI_API int32_t namplivi_error(char* out, uint32_t capacity, uint32_t* needed);
// The calling thread's last error as JSON {"text","values":[value]}: its sentence, in English in
// this DLL, with {0}, {1}… where namplivi_error has the values, which are given apart for the
// application to translate the sentence and fill it. Additive ABI-1 extension.
NAMPLIVI_API int32_t namplivi_error_reason(char* out, uint32_t capacity, uint32_t* needed);
// The ASIO drivers installed, feature ASIO, or on macOS the Core Audio devices, as JSON
// {"drivers":[{"name","inputs":[name],"outputs":[name],"sampleRates":[hz],"bufferSizes":[frames],
// "currentRate","preferredFrames","error"}]}, each driver loaded to be read unless it is the one
// this handle has open; a driver that fails to load is listed with its error and empty lists. The
// devices that play come first, then those that only record, which list no output. Loads and
// closes drivers: call it on the thread that opens and closes them.
NAMPLIVI_API int32_t namplivi_asio_drivers(uint64_t handle, char* out, uint32_t capacity, uint32_t* needed);
// {"driver","sampleRate","requestedFrames","inputChannel","outputLeft","outputRight"}; channels
// count from 0. driver names the ASIO driver, the input and the output; one without inputs plays
// with silence in. An optional "inputDevice", on macOS, names another device the input comes from:
// JUCE joins the two in a private aggregate, clocked by the output, the input's drift corrected.
// An ASIO driver is refused any input device but itself. A sampleRate of 0 is the driver's current rate and requestedFrames of 0 its
// preferred size. An optional "output", the name of a WASAPI render endpoint, sends the sound to
// that endpoint, opened in shared mode, instead of the driver's outputs, which stay silent: the
// driver's callback stays the clock master, and a buffer with a variable-ratio resampler steered
// by its fill bridges the two clocks. namplivi_device_state then reports it under "output"; outputLatency
// in NampliviTelemetry is the buffer's target plus the endpoint's queue and stream latency, in the
// driver's frames. namplivi_mute(1) also drops what the endpoint queued.
NAMPLIVI_API int32_t namplivi_open(uint64_t handle, const char* json, uint32_t length);
// The WASAPI render endpoints active now, as JSON {"outputs":[name]}, by their friendly names.
// Call it on the thread that opens and closes devices.
NAMPLIVI_API int32_t namplivi_wasapi_outputs(char* out, uint32_t capacity, uint32_t* needed);
NAMPLIVI_API int32_t namplivi_offline(uint64_t handle, double rate, uint32_t block);
// Offline test harness: schedule plan exchanges through the same fade/retirement
// path as the device callback. namplivi_process drives time; no device is touched.
NAMPLIVI_API int32_t namplivi_offline_schedule(uint64_t handle, uint32_t enabled);
NAMPLIVI_API int32_t namplivi_stop(uint64_t handle);
NAMPLIVI_API int32_t namplivi_collect(uint64_t handle);
NAMPLIVI_API int32_t namplivi_cancel(uint64_t handle, uint64_t revision);
NAMPLIVI_API int32_t namplivi_plan(uint64_t handle, const char* json, uint32_t length, uint64_t revision);
// Full [{id,parameters:{"gain.db":dB,...}}] snapshot for the latest plan; omitted
// gain = 0. No plan cancellation, suspension or model loading; an accepted update
// cancels the meter request in flight. Reject the entire update on error.
NAMPLIVI_API int32_t namplivi_parameters(uint64_t handle, const char* json, uint32_t length, uint64_t structureRevision);
NAMPLIVI_API int32_t namplivi_parameter_poll(uint64_t handle, NampliviParameterTelemetry* out, uint32_t size);
// Additive ABI-1, feature NAM_OUTPUT. Control-only JSON snapshot, <=65536 bytes
// including NUL. Prepared model metadata, availability and requested target;
// appliedSequence acknowledges snapshot consumption, not completion of smoothing.
NAMPLIVI_API int32_t namplivi_nam_output_info(uint64_t handle, char* out, uint32_t capacity, uint32_t* needed);
// Descriptive meter: one request, exact 2-second processed window. No device opening.
NAMPLIVI_API int32_t namplivi_nam_meter_start(uint64_t handle, const char* nodeId, uint32_t nodeIdLength,
    uint64_t structureRevision, uint64_t parameterSequence, uint64_t* requestId);
NAMPLIVI_API int32_t namplivi_nam_meter_cancel(uint64_t handle, uint64_t requestId);
// JSON <=16384 bytes including NUL. Terminal result survives stop, until next start.
NAMPLIVI_API int32_t namplivi_nam_meter_poll(uint64_t handle, char* out, uint32_t capacity, uint32_t* needed);
NAMPLIVI_API int32_t namplivi_mute(uint64_t handle, uint32_t muted);
NAMPLIVI_API int32_t namplivi_tuner(uint64_t handle, const NampliviTunerSettings* settings, uint32_t size);
NAMPLIVI_API int32_t namplivi_tuner_poll(uint64_t handle, NampliviTunerReading* out, uint32_t size);
NAMPLIVI_API int32_t namplivi_suspend(uint64_t handle, uint32_t suspended);
NAMPLIVI_API int32_t namplivi_poll(uint64_t handle, NampliviTelemetry* out, uint32_t size);
NAMPLIVI_API int32_t namplivi_process(uint64_t handle, const float* input, float* output, uint32_t frames);
// Offline stereo bus observation. namplivi_process returns the left bus.
// Output planes must not overlap; input may be exactly one output plane.
NAMPLIVI_API int32_t namplivi_process_stereo(uint64_t handle, const float* input, float* left, float* right, uint32_t frames);
NAMPLIVI_API int32_t namplivi_allocation_selftest();
// Additive ABI-1: hosting by a plugin, where the host drives time. namplivi_host_prepare configures the
// engine at the host's rate with a chain block of `block` frames, sounding. Plans go through
// namplivi_cancel and namplivi_plan as on a device: a plan replaces one the audio thread has not taken yet,
// and a failed plan leaves the playing one sounding.
NAMPLIVI_API int32_t namplivi_host_prepare(uint64_t handle, double rate, uint32_t block);
// The audio side of a prepared handle, valid until the next namplivi_host_prepare, namplivi_stop or namplivi_destroy.
typedef struct NampliviHostAudio NampliviHostAudio;
NAMPLIVI_API int32_t namplivi_host_audio(uint64_t handle, NampliviHostAudio** audio);
// Audio thread: no lock, no allocation, no handle lookup. Never concurrent with namplivi_host_prepare,
// namplivi_stop or namplivi_destroy. Input null is silence; inputRight null is input again, and only a plan of
// two input channels hears it; left and right are distinct; frames <= 8192.
NAMPLIVI_API void namplivi_host_render(NampliviHostAudio* audio, const float* input, const float* inputRight, float* left, float* right, uint32_t frames);
// Additive ABI-1: the input channels of the plans published from now on. 1, the default: one
// signal through the chain. 2: each input channel through the chain on its own, every block with
// its own state, a NAM block with one model per channel, so the cost of the chain doubles.
NAMPLIVI_API int32_t namplivi_input_channels(uint64_t handle, uint32_t channels);
// Additive ABI-1: what the open device did by itself, as JSON {"faults","restarts","replans",
// "lost","reason"}. faults counts the buffers the device gave wrong, apart from NampliviTelemetry.faults,
// the engine's own: a device fault silences its buffer only, and the sound comes back by the
// ordinary ramp. restarts counts the times the device started again by itself and the engine took
// its new rate and period and went on; replans, those of them that changed the chain's block: the
// plan is dropped, and plays again once a new one is published and let in. lost: the device stopped
// or failed and plays no more until opened again; reason, the last such event in the driver's
// words, or the engine's when it gave none. A new open clears lost. Concurrent-safe.
NAMPLIVI_API int32_t namplivi_device_state(uint64_t handle, char* out, uint32_t capacity, uint32_t* needed);
// Additive ABI-1: once an ASIO driver asked for a reset, as when its rate changes in its own panel,
// or JUCE reopened it by itself, reopens it with the rate and buffer size the driver has now,
// counted as one restart (namplivi_device_state). JUCE's own reopening, which a reset pending here
// forestalls, keeps the old size and asks the driver for the old rate; after it the engine plays
// nothing until this call. Nothing to do otherwise. Call it on the thread that opens and closes
// drivers and dispatches JUCE's messages, before and after dispatching them.
NAMPLIVI_API int32_t namplivi_device_settle(uint64_t handle);
// Additive ABI-1, feature ASIO: shows the named ASIO driver's own panel, in its modal loop, on the
// calling thread: the thread that opens and closes drivers. On the driver the handle plays through,
// when the panel kept the user, the driver is reopened at once with the rate and size it has now,
// counted as a restart (namplivi_device_state), and *reopened is 1.
NAMPLIVI_API int32_t namplivi_driver_panel(uint64_t handle, const char* name, uint32_t length, uint32_t* reopened);
#if defined(NAMPLIVI_TEST_HOOKS) && NAMPLIVI_TEST_HOOKS
// Test builds only: a device the test drives in place of a driver. namplivi_test_device_open opens it at
// `rate` and `frames`, two outputs and one input, an input latency of 64 and an output latency of 96; namplivi_test_device_render is one buffer of it, with
// `outputs` channels (1: the right one missing). namplivi_test_device_event does what JUCE does by
// itself: 0, a reset reopening at `rate` and `frames`; 1, a reset whose reopening fails with `text`;
// 2, an error of the driver saying `text`; 3, a stop of the device by itself; 4, the driver taking
// `rate` and `frames` by itself, in its panel, and asking for a reset that JUCE has not carried out
// yet. namplivi_test_driver_open opens, as namplivi_open opens an ASIO driver, a simulated driver at `rate` and
// `frames` whose settings outlive its devices, so that the engine can reopen it.
NAMPLIVI_API int32_t namplivi_test_device_open(uint64_t handle, double rate, uint32_t frames);
NAMPLIVI_API int32_t namplivi_test_driver_open(uint64_t handle, double rate, uint32_t frames);
NAMPLIVI_API int32_t namplivi_test_device_render(uint64_t handle, const float* input, float* left, float* right, uint32_t frames, uint32_t outputs);
NAMPLIVI_API int32_t namplivi_test_device_event(uint64_t handle, uint32_t event, double rate, uint32_t frames, const char* text, uint32_t length);
// Test builds only: calls held(context) holding the engine's control lock and its handle table, so
// that a test can show that a path takes neither.
NAMPLIVI_API int32_t namplivi_hold_control(uint64_t handle, void (*held)(void* context), void* context);
// Test builds only: listing(context) is called by namplivi_asio_drivers before it loads each driver, so
// that a test can show what that load holds.
NAMPLIVI_API int32_t namplivi_test_listing(uint64_t handle, void (*listing)(void* context), void* context);
// Test builds only: namplivi_test_device_open with a simulated separate output at `outputRate`, asking
// `outputFrames` at a time, its own delay `outputFrames`; namplivi_test_output_render pulls `frames` from
// it as the endpoint's thread would.
NAMPLIVI_API int32_t namplivi_test_separate_open(uint64_t handle, double rate, uint32_t frames, double outputRate, uint32_t outputFrames);
NAMPLIVI_API int32_t namplivi_test_output_render(uint64_t handle, float* left, float* right, uint32_t frames);
// Test builds only: namplivi_test_device_open with the WASAPI endpoint `name` as the separate output,
// opened as namplivi_open opens it. The test device's callbacks run only when a test renders.
NAMPLIVI_API int32_t namplivi_test_separate_wasapi(uint64_t handle, double rate, uint32_t frames, const char* name, uint32_t length);
// Test builds only: opens the WASAPI endpoint `name` in shared mode, plays nothing, and writes its
// format as JSON {"rate","frames","bufferFrames","streamLatency","latency","format"}.
NAMPLIVI_API int32_t namplivi_test_wasapi_shared(const char* name, uint32_t length, char* out, uint32_t capacity, uint32_t* needed);
// Test builds only: tap(context, input, left, right, frames) is called in each device callback
// after the engine has written its output, to replace it. input is the configured input channel,
// or null; right is null when both outputs are one channel. Set or cleared with no device open.
NAMPLIVI_API int32_t namplivi_test_device_tap(uint64_t handle, void (*tap)(void* context, const float* input, float* left, float* right, int frames), void* context);
#endif
