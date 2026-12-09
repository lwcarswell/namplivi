#pragma once
#include <juce_audio_devices/juce_audio_devices.h>

namespace npl {
// JUCE's ASIO device type, or nullptr in a build without ASIO (the plugin's).
juce::AudioIODeviceType* makeAsioType();
// Whether `device`, one of JUCE's ASIO devices, holds a reset its driver asked for and JUCE has not
// carried out yet. Read on the thread that dispatches JUCE's messages.
bool asioResetPending(juce::AudioIODevice& device);
}
