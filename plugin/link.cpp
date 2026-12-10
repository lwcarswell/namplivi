#include "link.h"
#include "text.h"
#include <chrono>
#include <condition_variable>
#include <deque>

#if JUCE_MAC
#include <CoreServices/CoreServices.h>
#endif
#if JUCE_WINDOWS
extern "C" __declspec(dllimport) int __stdcall AllowSetForegroundWindow(unsigned long processId);
#endif

namespace npl {
namespace {
using Json=nlohmann::json;
using Clock=std::chrono::steady_clock;
// How long the link waits for an application it launched to answer, and for the answer to its
// first message.
constexpr auto LaunchWait=std::chrono::seconds(20);
constexpr int AnswerMilliseconds=10000;
// How often the instance's telemetry goes out while nothing else does.
constexpr auto TelemetryPeriod=std::chrono::milliseconds(250);
constexpr uint64_t MaximumPayload=(512ull+16)*1024*1024;
constexpr uint32_t MaximumBody=16u*1024*1024;

juce::String utf8(const std::string& text) { return juce::String::fromUTF8(text.c_str()); }
void put32(std::string& out,uint32_t value) { for(int i=0;i<4;++i)out.push_back(static_cast<char>((value>>(8*i))&0xff)); }
uint32_t get32(const unsigned char* p) { return uint32_t(p[0])|uint32_t(p[1])<<8|uint32_t(p[2])<<16|uint32_t(p[3])<<24; }

void readExactly(juce::StreamingSocket& socket,void* into,size_t size) {
    auto* bytes=static_cast<char*>(into);
    while(size>0) {
        const int chunk=static_cast<int>(std::min<size_t>(size,1<<20));
        const int read=socket.read(bytes,chunk,true);
        if(read<=0)throw std::runtime_error("connection closed");
        bytes+=read;size-=static_cast<size_t>(read);
    }
}

void writeExactly(juce::StreamingSocket& socket,const char* bytes,size_t size) {
    while(size>0) {
        const int chunk=static_cast<int>(std::min<size_t>(size,1<<20));
        const int written=socket.write(bytes,chunk);
        if(written<=0)throw std::runtime_error("connection closed");
        bytes+=written;size-=static_cast<size_t>(written);
    }
}

juce::File defaultDiscovery() { return dataFolder().getChildFile("channel.json"); }

}

juce::File dataFolder() {
#if JUCE_WINDOWS
    const auto base=juce::File::getSpecialLocation(juce::File::windowsLocalAppData);
#else
    const auto base=juce::File::getSpecialLocation(juce::File::userHomeDirectory).getChildFile("Library/Application Support");
#endif
    return base.getChildFile("Namplivi");
}

#if JUCE_MAC
namespace {
juce::String fromCF(CFStringRef text) {
    if(text==nullptr)return {};
    const auto length=CFStringGetMaximumSizeOfFileSystemRepresentation(text);
    std::string bytes(static_cast<size_t>(length),'\0');
    if(!CFStringGetFileSystemRepresentation(text,bytes.data(),length))return {};
    return juce::String::fromUTF8(bytes.c_str());
}
}

juce::File findApplication(const juce::String& recorded,const juce::String& identifier) {
    if(juce::File::isAbsolutePath(recorded) && juce::File(recorded).isDirectory())return juce::File(recorded);
    const auto id=CFStringCreateWithCString(nullptr,identifier.toRawUTF8(),kCFStringEncodingUTF8);
    const auto urls=LSCopyApplicationURLsForBundleIdentifier(id,nullptr);
    CFRelease(id);
    juce::File found;
    if(urls!=nullptr) {
        if(CFArrayGetCount(urls)>0) {
            const auto path=CFURLCopyFileSystemPath(static_cast<CFURLRef>(CFArrayGetValueAtIndex(urls,0)),kCFURLPOSIXPathStyle);
            found=juce::File(fromCF(path));
            if(path!=nullptr)CFRelease(path);
        }
        CFRelease(urls);
    }
    return found;
}
#endif

juce::File registeredApplication() {
#if JUCE_WINDOWS
    const auto path=juce::WindowsRegistry::getValue("HKEY_CURRENT_USER\\Software\\Namplivi\\ApplicationPath");
    return path.isEmpty() ? juce::File() : juce::File(path);
#elif JUCE_MAC
    const auto value=CFPreferencesCopyAppValue(CFSTR("ApplicationPath"),CFSTR("com.namplivi.app"));
    juce::String recorded;
    if(value!=nullptr) {
        if(CFGetTypeID(value)==CFStringGetTypeID())recorded=fromCF(static_cast<CFStringRef>(value));
        CFRelease(value);
    }
    return findApplication(recorded,"com.namplivi.app");
#else
    return {};
#endif
}

void writeFrame(juce::StreamingSocket& socket,const Message& message) {
    const auto body=message.body.dump();
    const uint64_t payload=4+body.size()+message.attachment.size();
    if(body.size()>MaximumBody || payload>MaximumPayload)throw std::runtime_error("message too large");
    std::string head;head.reserve(12+body.size());
    put32(head,FrameMagic);put32(head,static_cast<uint32_t>(payload));put32(head,static_cast<uint32_t>(body.size()));
    head+=body;
    writeExactly(socket,head.data(),head.size());
    writeExactly(socket,message.attachment.data(),message.attachment.size());
}

bool readFrame(juce::StreamingSocket& socket,Message& message,int milliseconds) {
    const int ready=socket.waitUntilReady(true,milliseconds);
    if(ready<0)throw std::runtime_error("connection broken");
    if(ready==0)return false;
    unsigned char head[12];
    readExactly(socket,head,sizeof(head));
    const auto payload=uint64_t(get32(head+4)),length=uint64_t(get32(head+8));
    if(get32(head)!=FrameMagic || payload<4 || payload>MaximumPayload || length>payload-4 || length>MaximumBody)
        throw std::runtime_error("not a frame of the channel");
    std::string body(static_cast<size_t>(length),'\0');readExactly(socket,body.data(),body.size());
    message.attachment.assign(static_cast<size_t>(payload-4-length),'\0');
    readExactly(socket,message.attachment.data(),message.attachment.size());
    message.body=Json::parse(body);
    return true;
}

Link::Link(LinkInstance& owner) : instance(owner),discovery(defaultDiscovery()) {}

Link::~Link() {
    stopping=true;
    if(thread.joinable())thread.join();
}

void Link::setDiscoveryFile(const juce::File& file) { std::lock_guard lock(settings);discovery=file; }

void Link::setApplication(const juce::File& file) { std::lock_guard lock(settings);application=file;launches=file!=juce::File(); }

juce::String Link::refusalText(uint32_t theirs,uint32_t ours) {
    return utf8(fill(tr("The Namplivi application (protocol {0}) cannot link to this plugin (protocol {1}): install the plugin and the application at the same version."),
        {std::to_string(theirs),std::to_string(ours)}));
}

void Link::edit() {
#if JUCE_WINDOWS
    // The host has the foreground, as the user just pressed the button: it lets the application
    // take it.
    AllowSetForegroundWindow(static_cast<unsigned long>(-1));
#endif
    if(state==State::Linked) {editWanted=true;return;}
    if(state==State::Connecting)return;
    if(thread.joinable())thread.join();
    state=State::Connecting;
    thread=std::thread([this] {run();});
}

void Link::changed(State next,const juce::String& error) {
    state=next;
    const auto text=next==State::Linked ? utf8(tr("Application linked."))
        : next==State::Connecting ? utf8(tr("Connecting to the application…")) : juce::String();
    instance.linkChanged(text,error);
}

bool Link::connect(juce::StreamingSocket& socket,std::string& token,juce::String& failure) {
    juce::File file,app;bool launch=false;
    {
        std::lock_guard lock(settings);file=discovery;app=launches ? (application!=juce::File() ? application : registeredApplication()) : juce::File();
        launch=launches;
    }
    auto attempt=[&] {
        const auto found=Json::parse(file.loadFileAsString().toStdString(),nullptr,false);
        if(!found.is_object() || !found.contains("port") || !found["port"].is_number_unsigned() || !found.contains("token") || !found["token"].is_string())return false;
        token=found["token"].get<std::string>();
        return socket.connect("127.0.0.1",found["port"].get<int>(),1000);
    };
    if(attempt())return true;
    if(!launch) {failure=utf8(tr("The Namplivi application does not answer."));return false;}
#if JUCE_MAC
    // An application bundle, which Launch Services opens.
    const bool present=app.isDirectory();
#else
    const bool present=app.existsAsFile();
#endif
    if(app==juce::File() || !present || !app.startAsProcess()) {
        failure=utf8(tr("Namplivi application not found: reinstall Namplivi."));return false;
    }
    const auto deadline=Clock::now()+LaunchWait;
    while(!stopping && Clock::now()<deadline) {
        std::this_thread::sleep_for(std::chrono::milliseconds(250));
        if(attempt())return true;
    }
    failure=utf8(tr("The Namplivi application does not answer."));
    return false;
}

void Link::run() {
    changed(State::Connecting);
    juce::StreamingSocket socket;
    std::string token;juce::String failure;
    try {
        if(!connect(socket,token,failure)) {changed(State::Unlinked,failure);return;}
        auto hello=instance.hello();
        hello.body["type"]="hello";hello.body["protocol"]=protocol.load();hello.body["token"]=token;
        writeFrame(socket,hello);
        Message answer;bool answered=false;
        for(int waited=0;!answered && !stopping && waited<AnswerMilliseconds;waited+=100)answered=readFrame(socket,answer,100);
        if(!answered)throw std::runtime_error("no answer");
        const auto type=answer.body.value("type",std::string());
        const auto theirs=answer.body.contains("protocol") && answer.body["protocol"].is_number_unsigned() ? answer.body["protocol"].get<uint32_t>() : 0u;
        if(type=="refused" || (type=="welcome" && theirs!=protocol)) {
            changed(State::Unlinked,refusalText(theirs,protocol));return;
        }
        if(type!="welcome")throw std::runtime_error("unexpected answer");
        // Before anything else: an instance linked during the emergency mute starts cut.
        instance.emergencyMute(answer.body.value("muted",false));
        changed(State::Linked);
        converse(socket);
        changed(State::Unlinked);
    } catch(const std::exception&) {
        changed(State::Unlinked,state==State::Linked ? juce::String() : utf8(tr("The Namplivi application does not answer.")));
    }
}

void Link::converse(juce::StreamingSocket& socket) {
    // The frames are read on a thread of their own, which applies the emergency mute as it comes:
    // a publication keeps this thread answering while the plugin's engine loads its models.
    std::mutex queueLock;
    std::condition_variable queued;
    std::deque<Message> requests;
    std::atomic<bool> broken{false};
    std::thread reader([&] {
        try {
            while(!stopping && !broken) {
                Message message;
                if(!readFrame(socket,message,50))continue;
                // Applied here alone: it asks for no reply.
                if(message.body.value("type",std::string())=="mute") {instance.emergencyMute(message.body.value("muted",false));continue;}
                {std::lock_guard lock(queueLock);requests.push_back(std::move(message));}
                queued.notify_one();
            }
        } catch(const std::exception&) {}
        broken=true;
        queued.notify_one();
    });
    try {
        auto sent=Clock::now()-TelemetryPeriod;
        while(!stopping && !broken) {
            if(editWanted.exchange(false))writeFrame(socket,{Json{{"type","edit"}},{}});
            std::optional<Message> request;
            {
                std::unique_lock lock(queueLock);
                queued.wait_for(lock,std::chrono::milliseconds(50),[&] {return !requests.empty() || broken;});
                if(!requests.empty()) {request=std::move(requests.front());requests.pop_front();}
            }
            if(request) {
                if(const auto reply=instance.answer(*request)) {
                    // Before the reply: whoever waits for the reply finds the counters of that moment.
                    writeFrame(socket,{instance.telemetry(),{}});
                    writeFrame(socket,{*reply,{}});
                    sent=Clock::now();
                }
            }
            if(Clock::now()-sent>=TelemetryPeriod) {writeFrame(socket,{instance.telemetry(),{}});sent=Clock::now();}
        }
    } catch(...) {
        broken=true;reader.join();throw;
    }
    const bool lost=broken;
    broken=true;reader.join();
    if(lost && !stopping)throw std::runtime_error("connection closed");
}

}
