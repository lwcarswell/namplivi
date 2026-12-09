// What a device does by itself, through the test device that stands for a driver: JUCE's reset of
// an ASIO driver (stop, reopen, start the same callback), its failed reopening, a driver's error, a
// device stopped by itself, and buffers given wrong. The reset's sequences are those of JUCE's ASIO
// device (timerCallback), read in its code.
Json deviceState(uint64_t handle) {
    uint32_t needed=0;check(namplivi_device_state(handle,nullptr,0,&needed)==NAMPLIVI_BUFFER,"device state size");
    std::string text(needed,'\0');ok(namplivi_device_state(handle,text.data(),needed,&needed));
    text.resize(needed-1);return Json::parse(text);
}
// `frames` of the device's left output for a steady input of .2, in buffers of `period`.
std::vector<float> devicePlay(uint64_t handle,size_t frames,uint32_t period,uint32_t outputs=2) {
    std::vector<float> left;std::vector<float> in(period,.2f),l(period),r(period);
    while(left.size()<frames) {
        ok(namplivi_test_device_render(handle,in.data(),l.data(),r.data(),period,outputs));
        left.insert(left.end(),l.begin(),l.end());
    }
    return left;
}
bool silent(const std::vector<float>& samples) { return std::all_of(samples.begin(),samples.end(),[](float f){return f==0;}); }
// The empty chain at `revision`, published as the application does, then let in.
void deviceChain(uint64_t handle,uint64_t revision,uint32_t period) {
    ok(namplivi_suspend(handle,1));load(handle,Json::array(),revision);
    for(int i=0;i<64 && poll(handle).appliedRevision!=revision;++i)devicePlay(handle,period,period);
    check(poll(handle).appliedRevision==revision,"the device applies the chain");
    ok(namplivi_mute(handle,0));
}
void deviceEventTests() {
    std::cout<<"TEST a device that restarts by itself is set again and plays; its faults are apart from the engine's\n";
    Handle e;ok(namplivi_test_device_open(e.h,48000,128));
    // The driver's latencies are known before the first buffer.
    auto opened=poll(e.h);check(opened.inputLatency==64 && opened.outputLatency==96,"the first telemetry has the driver's latencies");
    deviceChain(e.h,1,128);
    check(devicePlay(e.h,2048,128).back()==.2f,"the chain plays before any event");
    auto state=deviceState(e.h);
    check(state.at("restarts")==0 && state.at("replans")==0 && state.at("faults")==0 && !state.at("lost").get<bool>(),"a quiet device");

    // A reset with nothing changed: no command, the sound back by the ordinary ramp.
    ok(namplivi_test_device_event(e.h,0,48000,128,nullptr,0));
    state=deviceState(e.h);
    check(state.at("restarts")==1 && state.at("replans")==0 && !state.at("lost").get<bool>(),"a reset is a restart, the plan kept");
    auto t=poll(e.h);check(t.running && !t.muted && t.faults==0,"running again, neither muted nor faulted");
    auto back=devicePlay(e.h,2048,128);
    check(back.front()<.2f && back.back()==.2f,"the sound comes back by a ramp, without a command");

    // Another rate, the same block: the boundary follows, the plan stays.
    ok(namplivi_test_device_event(e.h,0,44100,128,nullptr,0));
    NampliviRateInfo rate{};ok(namplivi_rate_info(e.h,&rate,sizeof(rate)));
    check(rate.deviceRate==44100 && rate.boundaryActive==1,"the boundary takes the device's new rate");
    check(deviceState(e.h).at("replans")==0,"the same block keeps the plan");
    back=devicePlay(e.h,44100,128);
    check(std::abs(back.back()-.2f)<1e-3f,"plays at the new rate without a command");

    // Another period, another block: the plan is dropped and silent until a new one is let in.
    ok(namplivi_test_device_event(e.h,0,48000,256,nullptr,0));
    state=deviceState(e.h);check(state.at("restarts")==3 && state.at("replans")==1,"a new block is a restart that drops the plan");
    t=poll(e.h);check(t.running && t.blockFrames==256 && t.effectiveFrames==256,"the chain's block follows the period");
    check(silent(devicePlay(e.h,2048,256)),"silent until a new plan");
    deviceChain(e.h,2,256);
    check(devicePlay(e.h,2048,256).back()==.2f,"the new plan plays");

    // A buffer without its right output: a device fault, that buffer silent, then the ramp.
    const auto engineFaults=poll(e.h).faults;
    check(silent(devicePlay(e.h,256,256,1)),"a buffer the device gave wrong is silent");
    state=deviceState(e.h);t=poll(e.h);
    check(state.at("faults")==1 && t.faults==engineFaults && !t.muted,"counted as the device's, never latched as a mute");
    back=devicePlay(e.h,2048,256);check(back.front()<.2f && back.back()==.2f,"the next buffers ramp back in");

    // The engine's own fault keeps its mute until it is lifted.
    {
        std::vector<float> in(256,.2f),l(256),r(256);in[0]=std::numeric_limits<float>::quiet_NaN();
        ok(namplivi_test_device_render(e.h,in.data(),l.data(),r.data(),256,2));
    }
    t=poll(e.h);check(t.faults==engineFaults+1 && t.muted && deviceState(e.h).at("faults")==1,"an engine fault is the engine's and mutes");
    check(silent(devicePlay(e.h,2048,256)),"muted until lifted");
    ok(namplivi_mute(e.h,0));check(devicePlay(e.h,2048,256).back()==.2f,"lifted, it plays");

    // The emergency mute survives a reset.
    ok(namplivi_mute(e.h,1));ok(namplivi_test_device_event(e.h,0,48000,256,nullptr,0));
    check(poll(e.h).muted && silent(devicePlay(e.h,2048,256)),"a reset never lifts the emergency mute");
    ok(namplivi_mute(e.h,0));

    // The driver's words reach the application.
    const std::string error="Sample clock lost.";
    ok(namplivi_test_device_event(e.h,2,0,0,error.data(),static_cast<uint32_t>(error.size())));
    state=deviceState(e.h);
    check(state.at("lost").get<bool>() && state.at("reason")==error && !poll(e.h).running,"a driver's error, in its words");
    check(silent(devicePlay(e.h,256,256)),"a lost device plays nothing");

    ok(namplivi_test_device_open(e.h,48000,128));check(!deviceState(e.h).at("lost").get<bool>(),"a new open clears the loss");
    const std::string unplugged="No device is connected to the PC.";
    ok(namplivi_test_device_event(e.h,1,0,0,unplugged.data(),static_cast<uint32_t>(unplugged.size())));
    state=deviceState(e.h);check(state.at("lost").get<bool>() && state.at("reason")==unplugged,"a failed reopening, in the driver's words");

    ok(namplivi_test_device_open(e.h,48000,128));ok(namplivi_test_device_event(e.h,3,0,0,nullptr,0));
    state=deviceState(e.h);
    check(state.at("lost").get<bool>() && state.at("reason")=="The device stopped.","a device gone without words, in the engine's");
    ok(namplivi_stop(e.h));check(!deviceState(e.h).at("lost").get<bool>(),"a stop clears the loss");
    std::cout<<"PASS device restarts, faults and losses\n";
}
// A rate changed in the driver's own panel. The simulated driver stands for an ASIO driver that
// keeps its settings across the devices made of it and asks for a reset when its rate changes;
// JUCE's device would carry the reset out on its timer, asking the driver for its old rate again
// (its timerCallback, read in its code), which namplivi_device_settle forestalls.
void driverRateTests() {
    std::cout<<"TEST a rate changed in the driver's panel is the one that plays\n";
    Handle e;ok(namplivi_test_driver_open(e.h,48000,64));
    deviceChain(e.h,1,64);
    check(devicePlay(e.h,2048,64).back()==.2f,"the chain plays at the driver's first rate");
    ok(namplivi_device_settle(e.h));
    check(deviceState(e.h).at("restarts")==0,"with no reset asked for, settling reopens nothing");

    ok(namplivi_test_device_event(e.h,4,44100,64,nullptr,0));
    ok(namplivi_device_settle(e.h));
    NampliviRateInfo rate{};ok(namplivi_rate_info(e.h,&rate,sizeof(rate)));
    check(rate.deviceRate==44100 && rate.chainRate==48000 && rate.boundaryActive==1,
        "the chain resumes at the driver's new rate, behind the resampling boundary");
    auto state=deviceState(e.h);
    check(state.at("restarts")==1 && state.at("replans")==0 && !state.at("lost").get<bool>(),"one restart, the plan kept");
    auto back=devicePlay(e.h,44100,64);
    check(back.front()<.2f && std::abs(back.back()-.2f)<1e-3f,"the sound comes back by a ramp, at the new rate");

    ok(namplivi_device_settle(e.h));
    ok(namplivi_rate_info(e.h,&rate,sizeof(rate)));
    check(rate.deviceRate==44100 && deviceState(e.h).at("restarts")==1,"the reset carried out, the new rate stays");
    std::cout<<"PASS a driver's new rate\n";
}
