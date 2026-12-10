#pragma once
// The plugin's side of the channel to the application (crates/namplivi-core/src/channel.rs, which
// describes the frames and the first messages; both sides change together). The plugin opens a
// TCP connection on the loopback address to the port the application wrote in the discovery file,
// launching the application first when none answers. One thread of the link does everything: it
// connects, reads the application's requests and has the instance answer them, and sends the
// instance's telemetry.
#include <juce_core/juce_core.h>
#include <json.hpp>
#include <atomic>
#include <cstdint>
#include <functional>
#include <mutex>
#include <optional>
#include <string>
#include <thread>

namespace npl {

// The version of everything after the welcome; the application refuses any other.
inline constexpr uint32_t Protocol=2;
inline constexpr uint32_t FrameMagic=0x434C504Eu; // "NPLC", little-endian

struct Message {
    nlohmann::json body;
    std::string attachment;
};

// Frames over a connected socket. `read` waits at most `milliseconds` for the frame to start;
// false on a timeout with nothing read, throws on a broken or foreign frame.
void writeFrame(juce::StreamingSocket& socket,const Message& message);
bool readFrame(juce::StreamingSocket& socket,Message& message,int milliseconds);

// The application as the installer, or the development script, registers it; none when absent.
// On the Mac: the bundle whose path the preferences domain com.namplivi.app holds as
// ApplicationPath, otherwise the application Launch Services knows as com.namplivi.app.
juce::File registeredApplication();

#if JUCE_MAC
// The application bundle at `recorded` when it is there, otherwise the one Launch Services
// prefers among those of `identifier`; none when neither is found.
juce::File findApplication(const juce::String& recorded,const juce::String& identifier);
#endif

// The user's data folder of the application, where it keeps its settings and the channel's
// discovery file: Namplivi in the local application data.
juce::File dataFolder();

// What the instance gives the link. Called on the link's thread.
struct LinkInstance {
    virtual ~LinkInstance()=default;
    // The plugin's first message (instance, track, host, features), its package as attachment.
    virtual Message hello()=0;
    // The answer to one request of the application, `type` "reply" and the request's `id`;
    // nothing for a message that is no request, which goes unanswered.
    virtual std::optional<nlohmann::json> answer(const Message& request)=0;
    // The instance's counters and the host's current name for its track, a "telemetry" message.
    virtual nlohmann::json telemetry()=0;
    // The application's emergency mute, as its welcome or a "mute" message says it. Called on
    // the link's reader, which takes it even while the link answers a long request.
    virtual void emergencyMute(bool muted)=0;
    // The link's state changed: `text` for the window's state line, empty when no
    // link is made or being made; `error` for its errors field.
    virtual void linkChanged(const juce::String& text,const juce::String& error)=0;
};

class Link {
public:
    explicit Link(LinkInstance& instance);
    ~Link();

    // The window's button. Linked: the application brings the instance's tab to the front.
    // Otherwise: connects, launching the application when none answers. The calling thread is
    // the one the user acted on, which may hand the foreground on to the application.
    void edit();
    bool linked() const { return state==State::Linked; }

    // Where the application is found, for the tests: the discovery file, and the application,
    // none meaning that the link never launches one.
    void setDiscoveryFile(const juce::File& file);
    void setApplication(const juce::File& application);
    // Tests only: the protocol version the plugin says it speaks, to be refused.
    void setProtocolForTests(uint32_t version) { protocol=version; }

    // The texts the window shows.
    static juce::String refusalText(uint32_t theirs,uint32_t ours=Protocol);

private:
    enum class State { Unlinked, Connecting, Linked };
    void run();
    bool connect(juce::StreamingSocket& socket,std::string& token,juce::String& failure);
    void converse(juce::StreamingSocket& socket);
    void changed(State next,const juce::String& error={});

    LinkInstance& instance;
    std::atomic<State> state{State::Unlinked};
    std::atomic<bool> stopping{false},editWanted{false};
    std::atomic<uint32_t> protocol{Protocol};
    std::mutex settings;
    juce::File discovery,application;
    bool launches=true;
    std::thread thread;
};

}
