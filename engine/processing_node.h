#pragma once
#include <array>
#include <cstdint>

namespace namplivi {
inline constexpr uint32_t MaxBlockFrames=256, MaxNodeParameters=32;
struct PrepareSpec { double sampleRate=48000;uint32_t maxBlockFrames=128,channels=1; };
using NodeParameters=std::array<double,MaxNodeParameters>;
// Stable built-in slots, in physical units. Other processor types may define
// their own slots; externally only string IDs are persisted, never these slots.
enum NamParameterSlot : uint32_t { GainDb=0,
    ToneEnabled=3,ToneBass=4,ToneMiddle=5,ToneTreble=6,IrEnabled=7,OutputMode=8,OutputGainDb=9,
    OutputCoefficient=10 }; // Derived by control from verified model metadata; never public/persisted.
enum LaneParameterSlot : uint32_t { LaneGainDb=0,LanePan=1,LaneInvert=2,LaneMute=3,LaneSolo=4,LaneDelayMs=5,
    LaneCompensationFrames=6 }; // Last slot is supplied by the plan, never persisted.
enum ParallelParameterSlot : uint32_t { ParallelCompensate=0 };
enum DelayParameterSlot : uint32_t { DelayTimeMs=0,DelayFeedbackPercent=1,DelayMixPercent=2,DelayModeIndex=3,DelayWidthPercent=4,
    DelayRightFirst=5,DelaySpreadMs=6,DelayRightAhead=7,
    // Tempo sync: the time is a note value at the host's tempo, or at the block's own without one.
    DelaySync=8,DelayDivision=9,DelayTempoBpm=10,
    // The repeats' EQ, in the write path: each repeat passes it once more.
    DelayLowCutHz=11,DelayHighCutHz=12,DelayLowShelfHz=13,DelayLowShelfDb=14,DelayMidHz=15,DelayMidDb=16,DelayMidQ=17,
    DelayHighShelfHz=18,DelayHighShelfDb=19,
    // The loop model's drive and level, when the delay has one.
    DelayModelInputDb=20,DelayModelOutputDb=21 };
enum ReverbParameterSlot : uint32_t { ReverbDecayPercent=0,ReverbDampingPercent=1,ReverbMixPercent=2,ReverbTypeIndex=3,ReverbWidthPercent=4 };
enum NoiseGateParameterSlot : uint32_t { NoiseGateThresholdDb=0,NoiseGateReleaseMs=1,NoiseGateHoldMs=2,NoiseGateRangeDb=3 };
enum ConvolutionParameterSlot : uint32_t { ConvolutionLevelDb=0,ConvolutionMixPercent=1 };
enum CompressorParameterSlot : uint32_t { CompressorThresholdDb=0,CompressorRatio=1,CompressorAttackMs=2,CompressorReleaseMs=3,CompressorOutputGainDb=4,CompressorMixPercent=5 };
struct ProcessBlock {
    const double* const* input=nullptr;
    double* const* output=nullptr;
    uint32_t channels=1,frames=0;
    // Optional detector input with the same channels/frames. The engine supplies none; the
    // effects' own test harnesses pass one to show it is ignored.
    const double* const* sidechain=nullptr;
    // The host's tempo in beats per minute, 0 when it gives none: a synced delay follows it.
    double tempoBpm=0;
};
// Construction/preparation/destruction belong to the control thread. No reset,
// buffer growth, allocation, lock, I/O or host callback is allowed in process.
// A processor must contain any third-party exceptions and return false on fault.
// Inputs and outputs may alias. Each surviving instance is rendered once only.
class ProcessingNode {
public:
    virtual ~ProcessingNode()=default;
    virtual bool process(const ProcessBlock&,const NodeParameters&) noexcept=0;
    virtual uint32_t latencyFrames() const noexcept { return 0; }
};
}
