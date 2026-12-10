// JUCE's ASIO device, compiled here, unmodified, rather than by the juce_audio_devices module, which
// the engine builds with JUCE_ASIO=0: only in this file is its class complete, and the engine needs
// it to see a reset the driver asked for. JUCE carries such a reset out on a timer of the device,
// reopening the driver at the rate the device last opened it at: a rate changed in the driver's own
// panel is set back at once. The timer is a private base of the device; a cast reaches it.
#if defined(NAMPLIVI_ASIO) && NAMPLIVI_ASIO
// Before any JUCE header: they bring the Windows headers the ASIO device uses.
#define JUCE_CORE_INCLUDE_COM_SMART_PTR 1
#define JUCE_CORE_INCLUDE_NATIVE_HEADERS 1
#define JUCE_EVENTS_INCLUDE_WIN32_MESSAGE_WINDOW 1
#include "asio_device.h"
#include <juce_audio_devices/audio_io/juce_SampleRateHelpers.cpp>
#include <juce_audio_devices/native/asio/iasiodrv.h>
#include <juce_audio_devices/native/juce_ASIO_windows.cpp>

namespace npl {
juce::AudioIODeviceType* makeAsioType() { return new juce::ASIOAudioIODeviceType(); }
bool asioResetPending(juce::AudioIODevice& device) {
    auto* asio=dynamic_cast<juce::ASIOAudioIODevice*>(&device);
    // The driver's own thread starts the timer: the read races with it, and a reset asked for
    // meanwhile is seen at the next read.
    return asio!=nullptr && ((juce::Timer*)asio)->isTimerRunning();
}
}
#elif defined(NAMPLIVI_COREAUDIO) && NAMPLIVI_COREAUDIO
// macOS: the application's engine plays through Core Audio, JUCE's device type for it standing
// where ASIO's stands on Windows. Each device is opened by its name as input and output, as an
// ASIO driver is; an interface that records and plays is one Core Audio device. Core Audio asks
// for no reset as an ASIO driver does: JUCE follows a rate change by itself.
#include "asio_device.h"
namespace npl {
juce::AudioIODeviceType* makeAsioType() { return juce::AudioIODeviceType::createAudioIODeviceType_CoreAudio(); }
bool asioResetPending(juce::AudioIODevice&) { return false; }
}
#else
#include "asio_device.h"
namespace npl {
juce::AudioIODeviceType* makeAsioType() { return nullptr; }
bool asioResetPending(juce::AudioIODevice&) { return false; }
}
#endif
