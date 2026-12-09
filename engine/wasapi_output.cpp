#include "wasapi_output.h"
#include "allocation.h"
#include "refusal.h"
#include <windows.h>
#include <mmdeviceapi.h>
#include <audioclient.h>
#include <avrt.h>
#include <wrl/client.h>
#include <condition_variable>
#include <cstdio>
#include <cstring>
#include <mutex>
#include <optional>
#include <thread>
#pragma comment(lib,"ole32.lib")
#pragma comment(lib,"avrt.lib")

using Microsoft::WRL::ComPtr;

namespace {
// PKEY_Device_FriendlyName, given here rather than through initguid.h.
const PROPERTYKEY FriendlyName{{0xa45c254e,0xdf1c,0x4efd,{0x80,0x20,0x67,0xd1,0x46,0xa8,0x50,0xe0}},14};
const GUID SubtypeFloat{0x00000003,0x0000,0x0010,{0x80,0x00,0x00,0xaa,0x00,0x38,0x9b,0x71}};
const GUID SubtypePcm{0x00000001,0x0000,0x0010,{0x80,0x00,0x00,0xaa,0x00,0x38,0x9b,0x71}};
constexpr HRESULT DeviceInvalidated=static_cast<HRESULT>(0x88890004L);
constexpr HRESULT DeviceInUse=static_cast<HRESULT>(0x8889000AL);
constexpr HRESULT ResourcesInvalidated=static_cast<HRESULT>(0x88890026L);

std::string hex(HRESULT hr) {
    char text[16];std::snprintf(text,sizeof(text),"0x%08lX",static_cast<unsigned long>(hr));return text;
}
// Why the endpoint `name` did not open, from the code a step of its opening returned.
namplivi::Reason openFailure(const std::string& name,HRESULT hr) {
    if(hr==DeviceInUse)return {npl::tr("The Windows output device {0} is held by another application in exclusive mode."),{name}};
    if(hr==DeviceInvalidated || hr==ResourcesInvalidated)return {npl::tr("The Windows output device {0} was removed or disabled."),{name}};
    return {npl::tr("The Windows output device {0} did not open (WASAPI error {1})."),{name,hex(hr)}};
}
std::string utf8(const wchar_t* text) {
    const int size=WideCharToMultiByte(CP_UTF8,0,text,-1,nullptr,0,nullptr,nullptr);
    if(size<=1)return {};
    std::string result(static_cast<size_t>(size-1),'\0');
    WideCharToMultiByte(CP_UTF8,0,text,-1,result.data(),size,nullptr,nullptr);
    return result;
}
// COM for the calling thread, released with it when this call initialised it.
struct Apartment {
    bool owned=false;
    explicit Apartment(DWORD model) { const HRESULT hr=CoInitializeEx(nullptr,model);owned=SUCCEEDED(hr); }
    ~Apartment() { if(owned)CoUninitialize(); }
};
// Each active render endpoint with its friendly name.
template<class F> void endpoints(F&& each) {
    ComPtr<IMMDeviceEnumerator> enumerator;
    HRESULT hr=CoCreateInstance(__uuidof(MMDeviceEnumerator),nullptr,CLSCTX_ALL,IID_PPV_ARGS(&enumerator));
    if(SUCCEEDED(hr)) {
        ComPtr<IMMDeviceCollection> collection;
        hr=enumerator->EnumAudioEndpoints(eRender,DEVICE_STATE_ACTIVE,&collection);
        if(SUCCEEDED(hr)) {
            UINT count=0;collection->GetCount(&count);
            for(UINT i=0;i<count;++i) {
                ComPtr<IMMDevice> device;if(FAILED(collection->Item(i,&device)))continue;
                ComPtr<IPropertyStore> properties;if(FAILED(device->OpenPropertyStore(STGM_READ,&properties)))continue;
                PROPVARIANT value;PropVariantInit(&value);
                if(SUCCEEDED(properties->GetValue(FriendlyName,&value)) && value.vt==VT_LPWSTR && value.pwszVal) {
                    const auto name=utf8(value.pwszVal);
                    PropVariantClear(&value);
                    if(!each(name,device))return;
                } else PropVariantClear(&value);
            }
            return;
        }
    }
    throw namplivi::Reason(npl::tr("Windows did not give its output devices (WASAPI error {0})."),{hex(hr)});
}
using Kind=namplivi::SampleKind;
const char* kindName(Kind kind) {
    switch(kind) { case Kind::Float32: return "float32";case Kind::Int16: return "int16";case Kind::Int24: return "int24";default: return "int32"; }
}
}

namespace namplivi {
std::vector<std::string> wasapiOutputs() {
    Apartment com(COINIT_APARTMENTTHREADED);
    std::vector<std::string> names;
    endpoints([&](const std::string& name,const ComPtr<IMMDevice>&) {names.push_back(name);return true;});
    return names;
}

OutputWake::OutputWake():event(CreateEventW(nullptr,FALSE,FALSE,nullptr)) {
    if(!event)throw Reason(npl::tr("The Windows output device's events could not be created."),{});
}
OutputWake::~OutputWake() { CloseHandle(event); }
void OutputWake::raise() noexcept { count.fetch_add(1,std::memory_order_release);SetEvent(event); }

struct WasapiOutput::State {
    std::string name,formatText;
    std::optional<Reason> failure;
    double rate=0;uint32_t period=0,buffer=0,limit=0,stream=0;
    Kind kind=Kind::Float32;int channels=2,frameBytes=8;
    std::thread thread;
    std::mutex m;std::condition_variable changed;
    enum class Phase { Opening,Opened,Running,Failed } phase=Phase::Opening;
    bool go=false,quit=false;
    HANDLE stop=nullptr,render=nullptr;
    DriftFifo* fifo=nullptr;const std::atomic<bool>* muted=nullptr;const OutputWake* wake=nullptr;
    std::atomic<bool> lostFlag{false};std::atomic<long> lostCode{0};
    std::atomic<uint64_t> timeoutCount{0},allocationCount{0},flushCount{0};

    void set(Phase next,std::optional<Reason> why={}) {
        {std::lock_guard lock(m);phase=next;if(why)failure=std::move(why);}
        changed.notify_all();
    }
    void run();
    // Opens the client and reads its format; why it did not otherwise.
    std::optional<Reason> open(ComPtr<IAudioClient>& client,ComPtr<IAudioRenderClient>& renderer);
    void play(IAudioClient& client,IAudioRenderClient& renderer);
    // Fills the whole queue the thread keeps with silence.
    HRESULT prime(IAudioRenderClient& renderer) noexcept;
    // Drops what the endpoint queued and starts it again on silence.
    HRESULT flush(IAudioClient& client,IAudioRenderClient& renderer) noexcept;
    void write(BYTE* data,const float* left,const float* right,uint32_t frames) const noexcept;
    void lose(HRESULT hr) noexcept { lostCode=static_cast<long>(hr);lostFlag=true; }
};

std::optional<Reason> WasapiOutput::State::open(ComPtr<IAudioClient>& client,ComPtr<IAudioRenderClient>& renderer) {
    ComPtr<IMMDevice> device;
    try {
        endpoints([&](const std::string& found,const ComPtr<IMMDevice>& d) {if(found!=name)return true;device=d;return false;});
    } catch(const Reason& failure) {return failure;}
    if(!device)return Reason(npl::tr("Configured output device absent: {0}. Choose another one in Audio configuration."),{name});
    HRESULT hr=device->Activate(__uuidof(IAudioClient),CLSCTX_ALL,nullptr,reinterpret_cast<void**>(client.GetAddressOf()));
    if(FAILED(hr))return openFailure(name,hr);
    REFERENCE_TIME defaultPeriod=0,minimumPeriod=0;
    hr=client->GetDevicePeriod(&defaultPeriod,&minimumPeriod);
    if(FAILED(hr))return openFailure(name,hr);
    WAVEFORMATEXTENSIBLE format{};
    WAVEFORMATEX* mix=nullptr;
    hr=client->GetMixFormat(&mix);
    if(FAILED(hr) || !mix)return openFailure(name,hr);
    std::memcpy(&format,mix,std::min<size_t>(sizeof(format),sizeof(WAVEFORMATEX)+mix->cbSize));
    CoTaskMemFree(mix);
    const bool extensible=format.Format.wFormatTag==WAVE_FORMAT_EXTENSIBLE;
    const bool isFloat=format.Format.wFormatTag==WAVE_FORMAT_IEEE_FLOAT || (extensible && format.SubFormat==SubtypeFloat);
    const bool isInteger=format.Format.wFormatTag==WAVE_FORMAT_PCM || (extensible && format.SubFormat==SubtypePcm);
    const auto written=sampleKind(isFloat,isInteger,format.Format.wBitsPerSample,format.Format.nChannels,format.Format.nBlockAlign);
    if(!written)return Reason(npl::tr("The Windows output device {0} plays a format Namplivi does not write."),{name});
    kind=*written;
    channels=format.Format.nChannels;
    hr=client->Initialize(AUDCLNT_SHAREMODE_SHARED,AUDCLNT_STREAMFLAGS_EVENTCALLBACK,0,0,&format.Format,nullptr);
    if(FAILED(hr))return openFailure(name,hr);
    frameBytes=format.Format.nBlockAlign;rate=format.Format.nSamplesPerSec;
    formatText=std::string(kindName(kind))+" "+std::to_string(channels)+" ch";
    UINT32 frames=0;hr=client->GetBufferSize(&frames);
    if(FAILED(hr) || frames==0)return openFailure(name,hr);
    buffer=frames;
    REFERENCE_TIME latency=0;
    if(SUCCEEDED(client->GetStreamLatency(&latency)))stream=static_cast<uint32_t>(latency*rate/1e7+0.5);
    // The engine takes one period at each of its passes: two queued leave one period of margin
    // for this thread's wake-up, and no more delay than that.
    period=std::max<uint32_t>(1,static_cast<uint32_t>(defaultPeriod*rate/1e7+0.5));
    limit=std::min(buffer,2*period);
    if(period>DriftFifo::MaximumPull || limit>DriftFifo::MaximumPull)
        return Reason(npl::tr("The Windows output device {0} asks for a buffer too large."),{name});
    hr=client->SetEventHandle(render);
    if(FAILED(hr))return openFailure(name,hr);
    hr=client->GetService(IID_PPV_ARGS(&renderer));
    if(FAILED(hr))return openFailure(name,hr);
    return std::nullopt;
}

void WasapiOutput::State::write(BYTE* data,const float* left,const float* right,uint32_t frames) const noexcept {
    for(uint32_t i=0;i<frames;++i) {
        BYTE* frame=data+static_cast<size_t>(i)*frameBytes;
        const int bytes=frameBytes/channels;
        for(int c=0;c<channels;++c) {
            float v=channels==1 ? (left[i]+right[i])*.5f : c==0 ? left[i] : c==1 ? right[i] : 0.f;
            v=std::clamp(v,-1.f,1.f);
            BYTE* at=frame+c*bytes;
            switch(kind) {
            case Kind::Float32: std::memcpy(at,&v,4);break;
            case Kind::Int16: {const auto s=static_cast<int16_t>(std::lrint(v*32767.f));std::memcpy(at,&s,2);break;}
            case Kind::Int24: {const auto s=static_cast<int32_t>(std::lrint(v*8388607.f));at[0]=BYTE(s);at[1]=BYTE(s>>8);at[2]=BYTE(s>>16);break;}
            case Kind::Int32: {const auto s=static_cast<int32_t>(std::lrint(static_cast<double>(v)*2147483647.0));std::memcpy(at,&s,4);break;}
            }
        }
    }
}

HRESULT WasapiOutput::State::prime(IAudioRenderClient& renderer) noexcept {
    BYTE* data=nullptr;
    HRESULT hr=renderer.GetBuffer(limit,&data);
    if(SUCCEEDED(hr))hr=renderer.ReleaseBuffer(limit,AUDCLNT_BUFFERFLAGS_SILENT);
    return hr;
}

HRESULT WasapiOutput::State::flush(IAudioClient& client,IAudioRenderClient& renderer) noexcept {
    HRESULT hr=client.Stop();
    if(SUCCEEDED(hr))hr=client.Reset();
    if(SUCCEEDED(hr))hr=prime(renderer);
    if(SUCCEEDED(hr))hr=client.Start();
    if(SUCCEEDED(hr))flushCount.fetch_add(1,std::memory_order_relaxed);
    return hr;
}

void WasapiOutput::State::play(IAudioClient& client,IAudioRenderClient& renderer) {
    std::vector<float> left(DriftFifo::MaximumPull,0.f),right(DriftFifo::MaximumPull,0.f);
    // Silence first, the whole queue, so that the first wake-up finds the device playing.
    HRESULT hr=prime(renderer);
    if(SUCCEEDED(hr))hr=client.Start();
    if(FAILED(hr)) {set(Phase::Failed,openFailure(name,hr));return;}
    set(Phase::Running);
    DWORD task=0;HANDLE mmcss=AvSetMmThreadCharacteristicsW(L"Pro Audio",&task);
    const HANDLE events[]{stop,static_cast<HANDLE>(wake->handle()),render};
    uint64_t dropped=wake->raised();
    for(;;) {
        const DWORD woke=WaitForMultipleObjects(3,events,FALSE,1000);
        if(woke==WAIT_OBJECT_0)break;
        if(woke==WAIT_TIMEOUT) {timeoutCount.fetch_add(1,std::memory_order_relaxed);continue;}
        if(woke!=WAIT_OBJECT_0+1 && woke!=WAIT_OBJECT_0+2) {lose(HRESULT_FROM_WIN32(GetLastError()));break;}
        if(const uint64_t raised=wake->raised();raised!=dropped) {
            dropped=raised;
            hr=flush(client,renderer);
            if(FAILED(hr)) {lose(hr);break;}
        }
        if(woke==WAIT_OBJECT_0+1)continue;
        const bool nowMuted=muted->load();
        UINT32 padding=0;hr=client.GetCurrentPadding(&padding);
        if(FAILED(hr)) {lose(hr);break;}
        const uint32_t frames=padding>=limit ? 0 : limit-padding;
        if(frames==0)continue;
        BYTE* data=nullptr;
        hr=renderer.GetBuffer(frames,&data);
        if(FAILED(hr)) {lose(hr);break;}
        {
            AllocationScope scope;
            fifo->pull(left.data(),right.data(),frames,nowMuted);
            write(data,left.data(),right.data(),frames);
            if(namplivi::allocations || namplivi::deallocations)allocationCount.fetch_add(namplivi::allocations+namplivi::deallocations,std::memory_order_relaxed);
        }
        hr=renderer.ReleaseBuffer(frames,0);
        if(FAILED(hr)) {lose(hr);break;}
    }
    if(mmcss)AvRevertMmThreadCharacteristics(mmcss);
    client.Stop();
}

void WasapiOutput::State::run() {
    Apartment com(COINIT_MULTITHREADED);
    ComPtr<IAudioClient> client;ComPtr<IAudioRenderClient> renderer;
    if(auto failure=open(client,renderer)) {set(Phase::Failed,std::move(failure));return;}
    set(Phase::Opened);
    {
        std::unique_lock lock(m);changed.wait(lock,[&] {return go || quit;});
        if(quit)return;
    }
    play(*client.Get(),*renderer.Get());
}

WasapiOutput::WasapiOutput(const std::string& name):state(std::make_unique<State>()) {
    auto& s=*state;
    s.name=name;
    s.stop=CreateEventW(nullptr,TRUE,FALSE,nullptr);s.render=CreateEventW(nullptr,FALSE,FALSE,nullptr);
    if(!s.stop || !s.render) {
        if(s.stop)CloseHandle(s.stop);
        if(s.render)CloseHandle(s.render);
        throw Reason(npl::tr("The Windows output device's events could not be created."),{});
    }
    s.thread=std::thread([&s] {s.run();});
    std::unique_lock lock(s.m);s.changed.wait(lock,[&] {return s.phase!=State::Phase::Opening;});
    if(s.phase==State::Phase::Failed) {
        const auto why=*s.failure;lock.unlock();
        s.thread.join();CloseHandle(s.stop);CloseHandle(s.render);
        throw why;
    }
}
WasapiOutput::~WasapiOutput() {
    auto& s=*state;
    {std::lock_guard lock(s.m);s.quit=true;}
    s.changed.notify_all();SetEvent(s.stop);
    if(s.thread.joinable())s.thread.join();
    CloseHandle(s.stop);CloseHandle(s.render);
}
void WasapiOutput::start(DriftFifo& fifo,const std::atomic<bool>& muted,const OutputWake& wake) {
    auto& s=*state;
    std::unique_lock lock(s.m);
    s.fifo=&fifo;s.muted=&muted;s.wake=&wake;s.go=true;
    s.changed.notify_all();
    s.changed.wait(lock,[&] {return s.phase!=State::Phase::Opened;});
    if(s.phase==State::Phase::Failed)throw *s.failure;
}
double WasapiOutput::rate() const noexcept { return state->rate; }
uint32_t WasapiOutput::frames() const noexcept { return state->period; }
uint32_t WasapiOutput::latency() const noexcept { return state->limit+state->stream; }
uint32_t WasapiOutput::bufferFrames() const noexcept { return state->buffer; }
uint32_t WasapiOutput::streamLatency() const noexcept { return state->stream; }
const std::string& WasapiOutput::name() const noexcept { return state->name; }
const std::string& WasapiOutput::format() const noexcept { return state->formatText; }
uint64_t WasapiOutput::timeouts() const noexcept { return state->timeoutCount.load(std::memory_order_relaxed); }
uint64_t WasapiOutput::allocations() const noexcept { return state->allocationCount.load(std::memory_order_relaxed); }
uint64_t WasapiOutput::flushes() const noexcept { return state->flushCount.load(std::memory_order_relaxed); }
bool WasapiOutput::lost() const noexcept { return state->lostFlag.load(); }
long WasapiOutput::lostCode() const noexcept { return state->lostCode.load(); }
std::string WasapiOutput::reason() const {
    if(!lost())return {};
    const auto code=static_cast<HRESULT>(state->lostCode.load());
    if(code==DeviceInvalidated || code==ResourcesInvalidated)return npl::tr("The Windows output device was removed or disabled.");
    if(code==DeviceInUse)return npl::tr("The Windows output device was taken by another application.");
    return npl::tr("The Windows output device stopped.");
}
}
