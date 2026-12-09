// The separate output: the input device's callback pushes the chain's output into a buffer, the
// output endpoint's thread pulls from it through a variable-ratio interpolator steered by the fill.
#include "drift_fifo.h"
#include "wasapi_output.h"

// This test simulates the two device clocks: the input device's callbacks and the output
// endpoint's wake-ups are events on one time axis, each device's rate off its nominal one by a
// given number of ppm, the output's wake-ups late by a pseudo-random jitter of up to 2 ms. No
// device is opened. Over several simulated minutes the buffer neither drains nor overflows once the
// controller settled, and its ratio ends at the one that matches the two clocks.
void driftControllerTests() {
    std::cout<<"TEST the separate output's buffer follows two drifting clocks (simulated) without underrun or overrun\n";
    struct Case { double inputRate,outputRate,inputPpm,outputPpm;uint32_t inputFrames,outputFrames;double minutes; };
    const Case cases[]{
        {44100,48000,+200,0,128,480,10},    // The input's clock fast.
        {44100,48000,-200,0,128,480,10},    // The input's clock slow.
        {44100,48000,-100,+100,128,480,10}, // Both clocks off, 200 ppm apart.
        {48000,48000,+200,0,64,480,10},     // One rate, a short input period.
    };
    for(const auto& c:cases) {
        auto fifo=std::make_unique<namplivi::DriftFifo>();
        fifo->prepare(c.inputRate,c.outputRate,c.inputFrames,c.outputFrames);
        const double inputActual=c.inputRate*(1+c.inputPpm*1e-6),outputActual=c.outputRate*(1+c.outputPpm*1e-6);
        const double inputPeriod=c.inputFrames/inputActual,outputPeriod=c.outputFrames/outputActual;
        std::vector<float> in(c.inputFrames),left(c.outputFrames),right(c.outputFrames);
        uint64_t produced=0,pulls=0,silentAfterSettling=0,lateUnderruns=0,lateOverruns=0;
        double minimumFill=1e9,maximumFill=0,lastMinute=0,minimumCorrection=1,maximumCorrection=-1;uint64_t lastMinutePulls=0;
        uint32_t seed=12345;
        const auto jitter=[&] {seed=seed*1664525u+1013904223u;return (seed>>8)*(0.002/16777216.0);};
        const double end=c.minutes*60,settled=60;
        double nextInput=0,nextOutputTick=outputPeriod,nextOutput=nextOutputTick+jitter();
        uint64_t underrunsAtSettling=0,overrunsAtSettling=0;bool marked=false;
        while(nextOutput<end || nextInput<end) {
            if(nextInput<=nextOutput) {
                for(uint32_t i=0;i<c.inputFrames;++i)in[i]=.5f*static_cast<float>(std::sin(2*3.14159265358979*440*static_cast<double>(produced+i)/c.inputRate));
                fifo->push(in.data(),in.data(),c.inputFrames);produced+=c.inputFrames;nextInput+=inputPeriod;
            } else {
                fifo->pull(left.data(),right.data(),c.outputFrames,false);++pulls;
                if(nextOutput>=settled) {
                    if(!marked) {marked=true;underrunsAtSettling=fifo->underruns();overrunsAtSettling=fifo->overruns();}
                    const double fill=fifo->fill();minimumFill=std::min(minimumFill,fill);maximumFill=std::max(maximumFill,fill);
                    if(std::all_of(left.begin(),left.end(),[](float v){return v==0;}))++silentAfterSettling;
                    minimumCorrection=std::min(minimumCorrection,fifo->correction());maximumCorrection=std::max(maximumCorrection,fifo->correction());
                    if(nextOutput>=end-60) {lastMinute+=fifo->correction();++lastMinutePulls;}
                }
                nextOutputTick+=outputPeriod;nextOutput=nextOutputTick+jitter();
            }
        }
        lateUnderruns=fifo->underruns()-underrunsAtSettling;lateOverruns=fifo->overruns()-overrunsAtSettling;
        const double expected=(inputActual/outputActual)/(c.inputRate/c.outputRate)-1;
        const double target=fifo->targetFill(),meanCorrection=lastMinute/static_cast<double>(lastMinutePulls);
        std::cout<<"DRIFT rates="<<c.inputRate<<"/"<<c.outputRate<<" ppm="<<c.inputPpm<<"/"<<c.outputPpm<<" frames="<<c.inputFrames<<"/"<<c.outputFrames
                 <<" minutes="<<c.minutes<<" pulls="<<pulls<<" target="<<target<<" fill=["<<minimumFill<<","<<maximumFill<<"]"
                 <<" correctionPpm(last minute mean)="<<meanCorrection*1e6<<" settled range=["<<minimumCorrection*1e6<<","<<maximumCorrection*1e6<<"] expectedPpm="<<expected*1e6
                 <<" underruns="<<fifo->underruns()<<" overruns="<<fifo->overruns()<<" silentAfterSettling="<<silentAfterSettling<<"\n";
        check(fifo->underruns()==0 && fifo->overruns()==0,"no underrun nor overrun, from the start");
        check(lateUnderruns==0 && lateOverruns==0 && silentAfterSettling==0,"nothing lost once settled");
        // The smoothed fill stays within one producer block and a few ms of the target.
        const double bound=c.inputFrames+c.inputRate*0.003;
        check(minimumFill>target-bound && maximumFill<target+bound,"the fill stays bounded around the target");
        check(std::abs(meanCorrection-expected)<5e-6,"over the last minute the ratio is the clocks' own, within 5 ppm on average");
    }
    // The bounds: an output that stops pulling makes the input's blocks overrun, counted, and a
    // pull with too little in the buffer is silent and counted as an underrun.
    auto fifo=std::make_unique<namplivi::DriftFifo>();fifo->prepare(48000,48000,128,480);
    std::vector<float> in(128,.25f),l(480),r(480);
    for(int i=0;i<namplivi::DriftFifo::Capacity/128+4;++i)fifo->push(in.data(),in.data(),128);
    check(fifo->overruns()==4,"a full buffer drops each block that does not fit, counted");
    fifo->pull(l.data(),r.data(),480,false);
    check(fifo->underruns()==0,"a full buffer starts at its target");
    for(int i=0;i<4;++i)fifo->pull(l.data(),r.data(),480,false);
    check(fifo->underruns()==1 && std::all_of(l.begin(),l.end(),[](float v){return v==0;}),"an empty buffer is silent and counted");
    check(fifo->targetFill()>namplivi::DriftFifo::initialTarget(48000,48000,128,480),"an underrun raises the target");
}

// The engine with a separate output, through the test device and a simulated endpoint that the test
// pulls from as the endpoint's thread would.
void separateOutputTests() {
    std::cout<<"TEST a separate output plays the chain, the driver's outputs silent; the emergency mute cuts it at once\n";
    Handle e;ok(namplivi_test_separate_open(e.h,48000,128,48000,480));
    const auto target=namplivi::DriftFifo::initialTarget(48000,48000,128,480);
    check(poll(e.h).outputLatency==target+480,"the output latency is the buffer's target and the endpoint's delay");
    deviceChain(e.h,1,128);
    // Interleaved as the two devices would: 15 input buffers of 128 for 4 pulls of 480.
    std::vector<float> in(128,.2f),l(128),r(128),ol(480),orr(480);
    bool driverSilent=true;
    const auto run=[&](int rounds) {
        std::vector<float> heard;
        for(int k=0;k<rounds;++k) {
            for(int i=0,pulled=0;i<15;++i) {
                ok(namplivi_test_device_render(e.h,in.data(),l.data(),r.data(),128,2));
                driverSilent=driverSilent && silent(l) && silent(r);
                if((i+1)*128>=(pulled+1)*480) {
                    ok(namplivi_test_output_render(e.h,ol.data(),orr.data(),480));heard.insert(heard.end(),ol.begin(),ol.end());++pulled;
                }
            }
        }
        return heard;
    };
    auto heard=run(40);
    check(driverSilent,"the driver's own outputs stay silent");
    check(std::abs(heard.back()-.2f)<1e-4f,"the chain is heard on the separate output");
    auto state=deviceState(e.h);
    const auto output=state.at("output");
    std::cout<<"SEPARATE "<<output.dump()<<"\n";
    check(output.at("underruns")==0 && output.at("overruns")==0 && output.at("targetFill")==target,"no underrun, the target as computed");
    check(output.at("ratio").get<double>()>0.999 && output.at("ratio").get<double>()<1.001,"the ratio near one for one clock");
    check(output.at("name")=="Test" && output.at("simulated")==true && output.at("rate")==48000 && output.at("frames")==480
          && output.at("pulls").get<uint64_t>()>0 && output.at("lost")==false && !output.contains("exclusive"),"the separate output's state");
    // The emergency mute: the next pull is silent, though the buffer holds sound.
    ok(namplivi_mute(e.h,1));
    ok(namplivi_test_output_render(e.h,ol.data(),orr.data(),480));
    check(silent(ol) && silent(orr),"the emergency mute silences the separate output at once");
    heard=run(10);check(silent(heard),"muted until lifted");
    ok(namplivi_mute(e.h,0));heard=run(20);
    check(std::abs(heard.back()-.2f)<1e-4f,"lifted, it plays again");
    // An underrun raises the target, and the latency announced with it.
    ok(namplivi_test_separate_open(e.h,48000,128,48000,480));
    for(int i=0;i<7;++i)ok(namplivi_test_device_render(e.h,in.data(),l.data(),r.data(),128,2));
    for(int i=0;i<2;++i)ok(namplivi_test_output_render(e.h,ol.data(),orr.data(),480));
    ok(namplivi_test_device_render(e.h,in.data(),l.data(),r.data(),128,2));
    const auto raised=deviceState(e.h).at("output");
    check(raised.at("underruns")==1 && raised.at("targetFill").get<uint32_t>()==target+96,"an underrun raises the target by 2 ms");
    check(poll(e.h).outputLatency==target+96+480,"the latency announced follows the raised target");
    // The input device stopped, then its callbacks back without the chain (a driver's error): the
    // pulls meanwhile are silent, count no underrun and leave the target where it was.
    for(const uint32_t event:{3u,2u}) {
        ok(namplivi_test_separate_open(e.h,48000,128,48000,480));
        for(int i=0;i<7;++i)ok(namplivi_test_device_render(e.h,in.data(),l.data(),r.data(),128,2));
        ok(namplivi_test_output_render(e.h,ol.data(),orr.data(),480));
        const std::string why="test";
        ok(namplivi_test_device_event(e.h,event,48000,128,why.data(),static_cast<uint32_t>(why.size())));
        for(int i=0;i<4;++i) {
            if(event==2)ok(namplivi_test_device_render(e.h,in.data(),l.data(),r.data(),128,2));
            ok(namplivi_test_output_render(e.h,ol.data(),orr.data(),480));
        }
        const auto stopped=deviceState(e.h).at("output");
        std::cout<<"STOPPED "<<event<<" "<<stopped.dump()<<"\n";
        check(silent(ol) && silent(orr),"a stopped input gives silence");
        check(stopped.at("underruns")==0 && stopped.at("targetFill").get<uint32_t>()==target,"a stopped input does not raise the target");
    }
    ok(namplivi_stop(e.h));
    check(deviceState(e.h).at("output").is_null(),"a stopped engine has no separate output");
    // Without a separate output the driver's outputs play as before.
    ok(namplivi_test_device_open(e.h,48000,128));
    check(deviceState(e.h).at("output").is_null(),"the driver's outputs alone");
}

// The shared formats the endpoint's writer takes: Windows chooses the mix format, so no test reaches
// a refused one through a real endpoint.
void sampleKindTests() {
    std::cout<<"TEST the WASAPI writer takes 32-bit float and 16, 24 or 32-bit integers, and refuses the rest\n";
    check(namplivi::sampleKind(true,false,32,2,8)==namplivi::SampleKind::Float32,"32-bit float");
    check(namplivi::sampleKind(false,true,16,2,4)==namplivi::SampleKind::Int16,"16-bit integer");
    check(namplivi::sampleKind(false,true,24,2,6)==namplivi::SampleKind::Int24,"24-bit integer");
    check(namplivi::sampleKind(false,true,32,8,32)==namplivi::SampleKind::Int32,"32-bit integer, eight channels");
    check(!namplivi::sampleKind(false,true,8,2,2),"8-bit integer refused");
    check(!namplivi::sampleKind(true,false,64,2,16),"64-bit float refused");
    check(!namplivi::sampleKind(false,false,16,2,4),"another subformat refused");
    check(!namplivi::sampleKind(false,true,16,0,0),"no channel refused");
    check(!namplivi::sampleKind(false,true,24,2,8),"24-bit samples in 32-bit containers announced as 24 bits refused");
}

// The endpoints Windows lists, each opened in shared mode and closed without playing: what the
// latency accounting reads of a real device.
void wasapiListingTests() {
    std::cout<<"TEST the WASAPI render endpoints are listed and open in shared mode, nothing played\n";
    uint32_t needed=0;check(namplivi_wasapi_outputs(nullptr,0,&needed)==NAMPLIVI_BUFFER,lastError().c_str());
    std::string text(needed,'\0');ok(namplivi_wasapi_outputs(text.data(),needed,&needed));text.resize(needed-1);
    const auto outputs=Json::parse(text).at("outputs");
    check(outputs.is_array(),"a list of endpoints");
    if(outputs.empty()) {std::cout<<"SKIP no active render endpoint on this machine\n";return;}
    for(const auto& output:outputs) {
        const auto name=output.get<std::string>();
        std::string format(4096,'\0');uint32_t size=0;
        const auto status=namplivi_test_wasapi_shared(name.data(),static_cast<uint32_t>(name.size()),format.data(),4096,&size);
        if(status!=NAMPLIVI_OK) {std::cout<<"WASAPI "<<name<<" not opened: "<<lastError()<<"\n";check(false,"each listed endpoint opens in shared mode");continue;}
        format.resize(size-1);std::cout<<"WASAPI "<<name<<" "<<format<<"\n";
        const auto read=Json::parse(format);
        check(read.at("rate").get<double>()>=8000 && read.at("frames").get<uint32_t>()>0 && read.at("bufferFrames").get<uint32_t>()>=read.at("frames").get<uint32_t>(),"a shared endpoint's format");
    }
}

// A real endpoint as the separate output, fed by the test device, whose callbacks run only when a
// test renders: none does, so the endpoint plays silence alone. The emergency mute wakes the
// endpoint's thread at once, and the endpoint drops its queue. A configured endpoint absent fails
// the open with its name.
void wasapiSeparateTests() {
    std::cout<<"TEST a WASAPI separate output drops its queue at the emergency mute; an absent one does not open\n";
    Handle e;
    const std::string absent="Namplivi absent test endpoint";
    check(namplivi_test_separate_wasapi(e.h,48000,128,absent.data(),static_cast<uint32_t>(absent.size()))!=NAMPLIVI_OK,"an absent endpoint does not open");
    check(std::string(lastError().c_str())=="Configured output device absent: "+absent+". Choose another one in Audio configuration.",lastError().c_str());
    check(deviceState(e.h).at("output").is_null(),"no separate output after a failed open");
    uint32_t needed=0;check(namplivi_wasapi_outputs(nullptr,0,&needed)==NAMPLIVI_BUFFER,lastError().c_str());
    std::string text(needed,'\0');ok(namplivi_wasapi_outputs(text.data(),needed,&needed));text.resize(needed-1);
    const auto outputs=Json::parse(text).at("outputs");
    if(outputs.empty()) {std::cout<<"SKIP no active render endpoint on this machine\n";return;}
    const auto name=outputs.at(0).get<std::string>();
    ok(namplivi_test_separate_wasapi(e.h,48000,128,name.data(),static_cast<uint32_t>(name.size())));
    const auto waitOutput=[&](const char* what,auto&& done) {
        const auto until=std::chrono::steady_clock::now()+std::chrono::seconds(5);
        for(;;) {
            const auto output=deviceState(e.h).at("output");
            if(done(output))return output;
            if(std::chrono::steady_clock::now()>until) {std::cout<<"OUTPUT "<<output.dump()<<"\n";check(false,what);return output;}
            std::this_thread::sleep_for(std::chrono::milliseconds(10));
        }
    };
    ok(namplivi_mute(e.h,0));
    const auto opened=waitOutput("the endpoint pulls",[](const Json& o){return o.at("pulls").get<uint64_t>()>0;});
    check(opened.at("simulated")==false && opened.at("name")==name && opened.at("flushes")==0 && opened.at("lost")==false,"the endpoint's state");
    const double rate=opened.at("rate").get<double>();
    check(poll(e.h).outputLatency==namplivi::DriftFifo::initialTarget(48000,rate,128,opened.at("frames").get<uint32_t>())
          +static_cast<uint32_t>(std::lround(opened.at("endpointLatency").get<double>()*48000/rate)),
          "the latency announced is the buffer's target and the endpoint's queue");
    ok(namplivi_mute(e.h,1));
    const auto muted=waitOutput("the emergency mute drops the endpoint's queue",[](const Json& o){return o.at("flushes").get<uint64_t>()==1;});
    check(muted.at("lost")==false,"the endpoint plays on after the drop");
    // A non-finite input latches the engine's own mute, which drops the queue too. The block
    // pushed is silent: the faulty sample is replaced by zero, and the output is muted.
    ok(namplivi_mute(e.h,0));
    std::vector<float> nan(128,0.f),l(128),r(128);nan[0]=std::numeric_limits<float>::quiet_NaN();
    ok(namplivi_test_device_render(e.h,nan.data(),l.data(),r.data(),128,2));
    waitOutput("a fault's mute drops the endpoint's queue",[](const Json& o){return o.at("flushes").get<uint64_t>()==2;});
    check(poll(e.h).muted==1,"the fault latched the mute");
    ok(namplivi_stop(e.h));
    check(deviceState(e.h).at("output").is_null(),"a stopped engine has no separate output");
}
