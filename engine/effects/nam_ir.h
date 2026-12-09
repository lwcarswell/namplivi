#pragma once
#include "../processing_node.h"
#include "../ir_asset.h"
#include <memory>
#include <functional>

namespace namplivi::effects {
// Implemented in effects/ir.cpp. This factory runs on control, never audio.
// source contains unnormalised finite samples, cut by the decoder only.
// Prepare at spec.sampleRate (including rate conversion); keep the duration, with
// the conversion kernel's ringing after the last source frame, and
// use source/target gain correction for the IR coefficients. Source bounds are
// enforced by the caller. Scratch + owned memory must fit IrDspMemoryBytes,
// checked before allocating, leaving the rest of IrInstanceMemoryBytes for the
// caller's file and decoded samples.
// spec.channels is max(input channels, source.channels), 1 or 2. The engine
// duplicates mono input before this stage; mono IR uses the same kernel with
// independent L/R state.
// Return a fully prepared, immutable-kernel processor with latencyFrames()==0,
// initial silent histories, no async loader, allocation, destruction or lock in
// process. Parameters and sidechain are ignored; IrStage owns enable and its
// 5 ms mix.
// Source ownership ends at factory return. Copy/transform needed coefficients on
// control. No retained reference to source, no I/O or hash validation here.
// Check cancellation between conversion chunks and FFT partitions, then before
// return; exceptions propagate to the caller's transaction. Never retain this
// callback.
std::unique_ptr<ProcessingNode> createNamIr(const PrepareSpec&,const ImpulseResponseData& source,
    const std::function<void()>& checkCancelled);
}
