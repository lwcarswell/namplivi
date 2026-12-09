#pragma once
namespace namplivi {
// The device's callback receives only the enabled channels, packed in ascending physical order:
// JUCE's ASIO device does so. A mono input is always slot zero.
// Equal L/R outputs use one shared slot.
constexpr int outputSlot(int physical,int other) noexcept { return physical>other ? 1 : 0; }
}
