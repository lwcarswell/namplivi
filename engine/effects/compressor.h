#pragma once
#include "../compressor_contract.h"
#include <memory>

namespace namplivi::effects {
// Contract of createCompressor, implemented in compressor.cpp. No DSP here.
// Control-only preparation: finite Fs 8000..192000 (fractional accepted), maximum
// frames 32..256, mono->mono or stereo->stereo, planar double, latencyFrames()==0.
// Physical slots: threshold -60..0 dBFS/default -18, ratio 1..20/default 4,
// attack .1..100 ms/default 10, release 10..2000 ms/default 100,
// output gain -24..24 dB/default 0, mix 0..100 %/default 100. No NAM/input gain or
// automatic makeup.
// Peak detector before reduction: d=abs(x), or max(abs(L),abs(R)) in stereo.
// One envelope E initially zero, shared stereo gain; sidechain ignored.
// T=10^(threshold/20), s=1-1/ratio, aA/aR=exp(-2*pi*1000/(Fs*timeMs)),
// M=10^(outputGain/20), m=mix/100. aA/aR follow JUCE's time convention (99.813% step
// response at displayed time), not a universal time-constant convention.
// At each frame c=aA if d>E else aR; E=d+c*(E-d); g=1 if E<=T or s==0,
// else exp(-s*(ln(E)-ln(T))); w_c=(x_c*g)*M. Hard knee, no lookahead/clipping.
// Balanced mix: y_c=min(1,2-2m)*x_c+min(1,2m)*w_c; m=1 gives w_c exactly, the
// compressor without a mix; m<=.5 keeps the dry whole, m>=.5 the compressed whole.
// Initialize coefficients at exact targets. Ramp each changed coefficient
// T/s/aA/aR/M/m linearly over ceil(.005*Fs), first step on first frame, exact end;
// retarget from attained value, identical physical target does not restart.
// Keep envelope throughout edits, including ratio=1. Zero frames adopt nothing.
// Validate dimensions/parameters and ALL finite inputs before adopting targets.
// Stage the entire output in fixed member double scratch[2][256], then copy only
// on complete success: in-place, partial and cross-channel input/output overlap
// supported; caller's output channel ranges must be separately representable
// (disjoint). Fault returns false with caller buffers unchanged; arithmetic
// failure need not roll back DSP state. No nonfinite substitution or float stage.
// No process allocation/free, locks, Reset, I/O or host callback. Engine owns
// FTZ/DAZ, bypass/fades, faults, shared cache and off-callback retirement.
// Factory checks sizeof(concrete including scratch)+32768<=65536, bounds actual
// preparation memory, throws safely on failure, and returns a nonnull instance.
// Preserve local JUCE notices for any targeted port; no third_party edits.
std::unique_ptr<ProcessingNode> createCompressor(const PrepareSpec&,const NodeParameters& initial);
}
