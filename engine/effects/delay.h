#pragma once
#include "../delay_contract.h"
#include <memory>

namespace namplivi::effects {
// The factory is implemented in effects/delay.cpp. No DSP is provided
// by this declaration. Control-only preparation; spec is 8..192 kHz, 32..256
// frames, 1/2 independent channels. Return a nonnull fully prepared processor,
// latencyFrames()==0, initially silent line at the exact initial parameters.
// DelayTimeMs 1..2000 (default 400), DelayFeedbackPercent 0..95 (25),
// DelayMixPercent 0..100 (25), DelayModeIndex Normal/Ping-pong/Offset (Normal),
// DelayWidthPercent 0..100 (100), DelaySpreadMs whole 0..1000 (20), DelayRightFirst and
// DelayRightAhead 0/1 (0). Ring capacity ceil(3*Fs)+2 doubles per channel.
// All owned and transient factory memory <= DelayInstanceMemoryBytes.
// In-place planar double processing, sidechain ignored; zero frames advances
// nothing. No allocation, destruction, lock, I/O or host callback in process.
// Normal: read delayed d, store x+f*d, output min(1,2-2m)*x+min(1,2m)*d; f/m are percentages /100.
// Ping-pong and Offset need two lines; a mono preparation plays them as Normal. Prepared with
// two, a delay also takes a mono block, which feeds both sides, and writes two channels. Ping-pong
// stores (L+R)/2 in the first side only, and each side f times the other's delayed sample.
// Offset delays the lagging side (right, or left when DelayRightAhead) by time+spread.
// Both then narrow the delayed pair to its middle by width before the mix; the dry stays as is.
// Fractional linear read; smooth time and spread in frames, f, m and width linearly over ceil(.005*Fs)
// from the reached values. Never clear history on parameter changes or mix=0.
// Creative echo duration is not algorithmic latency. The engine owns bypass,
// structural transitions, faults and retirement. Contain render exceptions.
// The repeats' EQ (DelayLowCutHz to DelayHighShelfDb) shapes what enters the line, so each repeat
// passes it once more; at its defaults it is out of the path, to the bit. Shaped, what enters the
// line saturates softly above full scale. Synced (DelaySync), the time is DelayDivision's note value
// at ProcessBlock::tempoBpm, or at DelayTempoBpm when the host gives none, within 1..2000 ms.
// `loop`, optional, plays what enters the line, each side on its own, in blocks of the caller's
// frames: every repeat passes through it. DelayModelInputDb drives it, DelayModelOutputDb brings it
// back. With it, the time is at least maxBlockFrames, and loop latency must be zero.
std::unique_ptr<ProcessingNode> createDelay(const PrepareSpec&,const NodeParameters& initial,
    std::unique_ptr<ProcessingNode> loop=nullptr);
}
