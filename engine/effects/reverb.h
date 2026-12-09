#pragma once
#include "../reverb_contract.h"
#include <memory>

namespace namplivi::effects {
// Contract of createReverb, implemented in reverb.cpp.
// No DSP is provided here. Control-only preparation: Fs 8..192 kHz, 32..256
// maximum frames, a mono or stereo input, always two output channels: block.channels counts the
// input's, block.output holds two. Planar double, in-place aliases.
// Return nonnull with latencyFrames()==0, silent state, exact initial targets.
// ReverbDecayPercent/ReverbDampingPercent/ReverbMixPercent/ReverbWidthPercent: 0..100, defaults
// 50/50/25/100. g=.7+.28*decay/100, a=.4*damping/100, m=mix/100, w=width/100. No physical RT60.
// Width acts on the wet pair only, at constant power: with t=w*pi/4, L'=cos(t)(L+R)/sqrt2
// +sin(t)(L-R)/sqrt2, R'=cos(t)(L+R)/sqrt2-sin(t)(L-R)/sqrt2. The dry is untouched, a mono dry
// going to both sides.
// ReverbTypeIndex: Digital 0 (the Freeverb below), Room 1, Plate 2, Spring 3 (reverb_types.h),
// all four allocated at preparation. A change of type clears the new one and crosses the wet
// outputs over ceil(.01*Fs); room, plate and spring take the mono mean of the input.
// Digital: eight parallel combs then four series diffusion cells per channel, two networks
// whatever the input; a mono input excites both as it excited one, so its tail keeps its level.
// Lengths are reverbLineLengths(spec). Stereo excitation .015*L+.015*R shared
// by both networks, mono .015*x. Wet 3*q; y=min(1,2-2m)*x+min(1,2m)*3*q.
// Comb fed by excitation u: read z, h=(1-a)*z+a*h, store u+g*h, add z to q.
// Diffusion cell: read z, store q+.5*z, then q=z-q. L=-R excites nothing new,
// L=R twice the mono level. Theoretical DC gain of q in mono: .12/(1-g).
// Ramp g/a/m/w over ceil(.01*Fs), from attained values; identical target does not
// restart. First sample uses first step; zero frames does not adopt targets.
// Mix=0 copies exact double dry but processes the network; no tail clearing.
// Mix<=50 keeps the dry whole, mix>=50 the wet whole; mix=100 has no dry.
// No allocation/free, locks, Reset, I/O or host callback in process. Detect
// nonfinite intermediates before storing; return false without partial output.
// Engine owns bypass/fades/fault handling/retirement and preserves FTZ/DAZ.
// Factory verifies lines + sizeof(concrete, incl. scratch) + 65536 <= ReverbInstanceMemoryBytes;
// all owned/transient memory within it. Allocation failure must throw safely.
// Retain JUCE notices in the targeted port; no third_party edits or framework.
std::unique_ptr<ProcessingNode> createReverb(const PrepareSpec&,const NodeParameters& initial);
}
