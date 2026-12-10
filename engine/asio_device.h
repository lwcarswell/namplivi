#pragma once
#include <juce_audio_devices/juce_audio_devices.h>

namespace npl {
// JUCE's ASIO device type, or nullptr in a build without ASIO (the plugin's).
juce::AudioIODeviceType* makeAsioType();
// Whether `device`, one of JUCE's ASIO devices, holds a reset its driver asked for and JUCE has not
// carried out yet. Read on the thread that dispatches JUCE's messages.
bool asioResetPending(juce::AudioIODevice& device);
// macOS: the input channels of the device Core Audio lists as `name` among those that record,
// named as JUCE names them, read without creating JUCE's device: one created with an input asks the
// user for the microphone, and waits for the answer (measured). Empty elsewhere, and for a name
// absent.
juce::StringArray recordingChannels(const juce::String& name);
}
