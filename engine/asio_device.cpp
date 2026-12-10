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
juce::StringArray recordingChannels(const juce::String&) { return {}; }
}
#elif defined(NAMPLIVI_COREAUDIO) && NAMPLIVI_COREAUDIO
// macOS: the application's engine plays through Core Audio, JUCE's device type for it standing
// where ASIO's stands on Windows. An input device and an output device are opened by their names,
// the same one or two; JUCE joins them in a private aggregate either way. Core Audio asks for no
// reset as an ASIO driver does: JUCE follows a rate change by itself.
#include "asio_device.h"
#include <CoreAudio/CoreAudio.h>
#include <vector>
namespace npl {
juce::AudioIODeviceType* makeAsioType() { return juce::AudioIODeviceType::createAudioIODeviceType_CoreAudio(); }
bool asioResetPending(juce::AudioIODevice&) { return false; }
namespace {
juce::String text(AudioObjectID object,AudioObjectPropertySelector selector,AudioObjectPropertyScope scope,AudioObjectPropertyElement element) {
    const AudioObjectPropertyAddress address{selector,scope,element};
    CFStringRef value=nullptr;UInt32 size=sizeof(value);
    if(AudioObjectGetPropertyData(object,&address,0,nullptr,&size,&value)!=noErr || value==nullptr)return {};
    const auto result=juce::String::fromCFString(value);CFRelease(value);return result;
}
int inputChannels(AudioObjectID device) {
    const AudioObjectPropertyAddress address{kAudioDevicePropertyStreamConfiguration,kAudioObjectPropertyScopeInput,kAudioObjectPropertyElementMain};
    UInt32 size=0;
    if(AudioObjectGetPropertyDataSize(device,&address,0,nullptr,&size)!=noErr || size==0)return 0;
    juce::HeapBlock<char> data(size);
    if(AudioObjectGetPropertyData(device,&address,0,nullptr,&size,data.get())!=noErr)return 0;
    const auto* list=reinterpret_cast<const AudioBufferList*>(data.get());int channels=0;
    for(UInt32 i=0;i<list->mNumberBuffers;++i)channels+=static_cast<int>(list->mBuffers[i].mNumberChannels);
    return channels;
}
}
// As JUCE's CoreAudioIODeviceType::scanForDevices lists the devices that record, and as its
// CoreAudioIODevice::getChannelNames names their channels.
juce::StringArray recordingChannels(const juce::String& name) {
    const AudioObjectPropertyAddress address{kAudioHardwarePropertyDevices,kAudioObjectPropertyScopeGlobal,kAudioObjectPropertyElementMain};
    UInt32 size=0;
    if(AudioObjectGetPropertyDataSize(kAudioObjectSystemObject,&address,0,nullptr,&size)!=noErr)return {};
    std::vector<AudioObjectID> all(size/sizeof(AudioObjectID));
    if(AudioObjectGetPropertyData(kAudioObjectSystemObject,&address,0,nullptr,&size,all.data())!=noErr)return {};
    juce::StringArray names;std::vector<AudioObjectID> devices;
    for(const auto device:all) {
        const auto deviceName=text(device,kAudioObjectPropertyName,kAudioObjectPropertyScopeGlobal,kAudioObjectPropertyElementMain);
        if(deviceName.startsWith("_JucePrivateAggregateDevice_") || inputChannels(device)==0)continue;
        names.add(deviceName);devices.push_back(device);
    }
    names.appendNumbersToDuplicates(false,true);
    const int at=names.indexOf(name);
    if(at<0)return {};
    const auto device=devices[static_cast<size_t>(at)];
    juce::StringArray channels;
    for(int i=0,count=inputChannels(device);i<count;++i) {
        auto channel=text(device,kAudioObjectPropertyElementName,kAudioObjectPropertyScopeInput,static_cast<AudioObjectPropertyElement>(i+1));
        channels.add(channel.isEmpty() ? "Input "+juce::String(i+1) : channel);
    }
    return channels;
}
}
#else
#include "asio_device.h"
namespace npl {
juce::AudioIODeviceType* makeAsioType() { return nullptr; }
bool asioResetPending(juce::AudioIODevice&) { return false; }
juce::StringArray recordingChannels(const juce::String&) { return {}; }
}
#endif
