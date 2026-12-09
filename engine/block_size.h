#pragma once
namespace namplivi {
// The chain's block for a device's effective period. The chain's buffers hold 256 frames, and the
// block adapter delays by one block: a period from 32 to 256 is the block itself, any other gets 128.
constexpr int blockFrames(int period) noexcept { return period>=32 && period<=256 ? period : 128; }
// The most frames a device passes at once, the input device's period or the output endpoint's
// pull: the engine's device-side buffers hold this many.
constexpr int MaximumDeviceFrames=8192;
}
