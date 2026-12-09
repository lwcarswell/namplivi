#pragma once
#include "../processing_node.h"
#include <memory>

namespace namplivi::effects {
// Implemented in effects/tone_stack.cpp. No fallback impersonates the effect.
// Input is post-NAM; output may alias input.
// Channels1/2 have independent filter histories; latency must remain zero.
// ToneEnabled3 (default0) and Bass4/Middle5/Treble6 (0..10,default5).
// The GainDb slot belongs to a preceding processor and must not be reapplied.
std::unique_ptr<ProcessingNode> createNamToneStack(const PrepareSpec&,const NodeParameters& initial);
}
