#include "nam_meter.h"
namespace nammetertest {
Json poll(uint64_t h) {
    uint32_t needed=0;check(namplivi_nam_meter_poll(h,nullptr,0,&needed)==NAMPLIVI_BUFFER && needed<=16384,"meter size query bounded");
    std::vector<char> bytes(needed);ok(namplivi_nam_meter_poll(h,bytes.data(),needed,&needed));return Json::parse(bytes.data());
}
uint64_t start(uint64_t h,const char* id="one") {
    const auto parameters=parameterPoll(h);uint64_t request=0;
    ok(namplivi_nam_meter_start(h,id,static_cast<uint32_t>(std::strlen(id)),parameters.structureRevision,parameters.publishedSequence,&request));return request;
}
namplivi::MeterCommand command(uint64_t id=1) {
    namplivi::MeterCommand c;c.id=id;c.configuration=1;c.revision=7;c.sequence=3;c.publication=1;c.target=32;c.nodeIndex=0;c.channels={1,2,2};return c;
}
void primitives() {
    std::cout<<"TEST NAM meter stable RMS, incomplete stereo frame, source absence and acknowledgement recheck\n";
    namplivi::MeterChannel value;value.add(1e300);value.add(-1e300);value.add(0);
    check(std::abs(value.rms()/1e300-std::sqrt(2.0/3))<1e-14 && value.fullScaleCount==2,"RMS avoids square overflow");
    value={};value.add(1e-300);value.add(-1e-300);check(value.rms()==1e-300,"RMS avoids square underflow");
    value.add(std::numeric_limits<double>::quiet_NaN());check(value.count==2 && value.nonFiniteCount==1,"invalid sample is never finite zero");
    namplivi::NamMeter meter;meter.request(command());std::array<float,32> raw{};raw.fill(1);std::array<bool,32> present;present.fill(true);
    check(!meter.begin(1,7,3,3,0,32,raw.data(),present.data(),2) && namplivi::NamMeter::state(meter.status())==namplivi::MeterState::Waiting,
        "same revision and sequence on another publication cannot start requested observation");
    check(!meter.begin(1,7,4,3,0,32,raw.data(),present.data(),1) && namplivi::NamMeter::state(meter.status())==namplivi::MeterState::Waiting,
        "new loaded sequence after acknowledgement cannot start old requested window");
    check(!meter.begin(1,7,3,2,0,32,raw.data(),present.data(),1),"sequence must have already been acknowledged");
    check(meter.begin(1,7,3,3,0,32,raw.data(),present.data(),1),"matching acknowledged sequence starts window");
    auto* capture=meter.forNode(0);check(capture!=nullptr && meter.forNode(1)==nullptr,"only selected node is observed");
    std::array<double,32> left{},right{},a{},b{},c{},d{};left.fill(1);right.fill(2);left[5]=std::numeric_limits<double>::infinity();
    const double* input[]{left.data(),right.data()};double* output[]{a.data(),b.data()};double* normalOutput[]{c.data(),d.data()};
    capture->copy(1,input,2);a.fill(.77);b.fill(.77);c=a;d=b;
    namplivi::NamOutputStage observed({48000,32,2},1),normal({48000,32,2},1);namplivi::NodeParameters values{};values[namplivi::OutputCoefficient]=2;
    check(!observed.processObserved({input,output,2,32},values,*capture) && !normal.process({input,normalOutput,2,32},values),"both paths fail on same left sample");
    check(a==c && b==d && b[5]==.77,"observation preserves musical buffers including unreached right frame");
    meter.finish(false);namplivi::MeterResult result;check(meter.read(result),"stereo partial published");
    check(result.frames==5 && result.data[2][0].count==5 && result.data[2][1].count==5
        && result.data[2][0].unpairedNonFiniteCount==1 && result.data[2][1].unpairedNonFiniteCount==0
        && result.data[2][0].nonFiniteCount==0 && result.availability[2]==namplivi::MeterAvailability::Incomplete,
        "unpaired nonfinite is diagnosed without invented duration or second channel");
    check(namplivi::NamMeter::state(meter.status())==namplivi::MeterState::Cancelled && namplivi::NamMeter::reason(meter.status())==namplivi::MeterReason::NonFinite,"unpaired fault is terminal NonFinite");
    left.fill(1);check(observed.process({input,output,2,32},values) && normal.process({input,normalOutput,2,32},values)
        && a==c && b==d,"musical ramp state remains identical after failure");
    auto next=command(2);meter.request(next);check(meter.begin(1,7,3,3,32,32,raw.data(),present.data(),1),"new request admitted");
    meter.finish(false);check(meter.read(result) && result.frames==0 && result.data[2][0].unpairedNonFiniteCount==0,"unfilled cells from old block never counted");
    next=command(3);next.availability[1]=next.availability[2]=namplivi::MeterAvailability::Bypassed;meter.request(next);present.fill(false);
    check(meter.begin(1,7,3,3,64,32,raw.data(),present.data(),1),"direct native collector receives actual absent-source flags");meter.finish(true);
    check(meter.read(result) && result.frames==0 && result.data[0][0].count==0 && namplivi::NamMeter::state(meter.status())==namplivi::MeterState::Unavailable,
        "source absence is not fabricated silence (no public null-input bypass)");
    // Bounded CAS proof exercised with its only active progression and with completion.
    for(uint64_t iteration=1;iteration<=300;++iteration) {
        namplivi::NamMeter concurrent;auto request=command(iteration);request.availability[1]=request.availability[2]=namplivi::MeterAvailability::Bypassed;
        concurrent.request(request);present.fill(true);
        std::atomic<bool> go=false;
        std::thread audio([&] {while(!go.load())_mm_pause();concurrent.begin(1,7,3,3,0,32,raw.data(),present.data(),1);concurrent.finish(true);});
        go=true;check(concurrent.cancel(iteration,namplivi::MeterReason::UserCancelled),"bounded cancel resolves the current request");audio.join();
        check(!namplivi::NamMeter::active(concurrent.status()),"two strong CAS attempts never leave same request active");
        const auto final=concurrent.status();concurrent.cancel(iteration,namplivi::MeterReason::Stopped);check(concurrent.status()==final,"terminal cause cannot be overwritten");
    }
    std::cout<<"PASS NAM meter primitives, 300 cancellation races; sizes command="<<sizeof(namplivi::MeterCommand)<<" result="<<sizeof(namplivi::MeterResult)<<" RT="<<sizeof(namplivi::NamMeter)+1280<<" bytes\n";
}
void windows() {
    std::cout<<"TEST NAM meter exact windows, chain-rate windows at every device rate, irregular callers and bypass availability\n";
    // The meter observes the chain, which runs at 48 kHz whatever the device's rate: its window is
    // always 2 s of chain frames. Exact values only at 48 kHz, where no boundary resamples.
    for(double rate:{8000.0,44100.0,48000.0,192000.0})for(uint32_t block:{32u,97u,128u,160u,256u}) {
        Handle engine;ok(namplivi_offline(engine.h,rate,block));auto bypass=node(Json());bypass["bypassed"]=true;
        load(engine.h,Json::array({bypass}),1);render(engine.h,std::vector<float>(block,.25f));const auto request=start(engine.h);
        check(poll(engine.h)["state"]==1,"admitted window waits for callback");
        const uint32_t count=96000;
        const auto deviceFrames=static_cast<size_t>(std::ceil(count*rate/48000))+4*block*static_cast<size_t>(std::ceil(rate/48000))+1000;
        render(engine.h,std::vector<float>(deviceFrames,.25f),{7,511,33,8192});
        const auto result=poll(engine.h);const auto& channel=result["taps"][0]["channels"][0];
        check(result["requestId"]==request && result["state"]==3 && result["framesObserved"]==count && result["targetFrames"]==count
            && channel["count"]==count,"window of 2 s of chain frames");
        if(rate==48000)check(result["firstFrame"]==block && channel["peak"]==.25 && channel["rms"]==.25,"exact ceil window in plan coordinates");
        else {
            const double peakError=std::abs(channel["peak"].get<double>()-.25),rmsError=std::abs(channel["rms"].get<double>()-.25);
            std::cout<<"WINDOW rate="<<rate<<" block="<<block<<" peak error "<<peakError<<" rms error "<<rmsError<<"\n";
            // Measured worst through the boundary: 2.3e-5 on the peak, 1.2e-5 on the RMS.
            check(result["firstFrame"].get<uint64_t>()%block==0 && peakError<1e-4 && rmsError<1e-4,"resampled window starts on a block, its level kept");
        }
        check(result["taps"][1]["availability"]==1 && result["taps"][1]["channels"][0]["peak"].is_null(),"bypassed NAM is unavailable, not silence");
        ok(namplivi_stop(engine.h));check(poll(engine.h)==result,"completed result and identities survive Stop without further callbacks");
    }
    {Handle engine;check(namplivi_offline(engine.h,48000.25,128)==NAMPLIVI_ERROR,"a fractional device rate is refused: the boundary needs a whole rate");}
    Handle e;ok(namplivi_offline(e.h,48000,128));auto bypass=node(Json());bypass["bypassed"]=true;
    load(e.h,Json::array({bypass}),2);render(e.h,std::vector<float>(128,.2f));render(e.h,std::vector<float>(37,.3f));start(e.h);
    render(e.h,std::vector<float>(96000,.2f));auto result=poll(e.h);const auto& channel=result["taps"][0]["channels"][0];
    const double a=.3f,b=.2f,expected=std::sqrt((37*a*a+(96000-37)*b*b)/96000);
    check(result["firstFrame"]==128 && result["framesObserved"]==96000 && std::abs(channel["rms"].get<double>()-expected)<1e-12,
        "Start after 37 received samples includes entire next processed block, not wall acquisition time");
}
void engine(const Json& manifest) {
    std::cout<<"TEST NAM meter ABI, three actual taps, pre-ceiling output, cancellation and unchanged musical rendering\n";
    Handle e;ok(namplivi_offline(e.h,48000,128));check(poll(e.h)["state"]==0,"initial meter Idle");
    auto block=node(asset(manifest,"half-scale"));block["parameters"]={{"gain.db",-6.020599913279624},{"nam.output.gain.db",40}};
    load(e.h,Json::array({block}),1);render(e.h,std::vector<float>(128,.2f));const auto before=parameterPoll(e.h);
    const auto id=start(e.h);const auto waiting=poll(e.h);
    uint64_t intact=987;check(namplivi_nam_meter_start(e.h,"one",3,1,0,&intact)==NAMPLIVI_CANCELLED && intact==987,"stale start preserves output ID");
    check(namplivi_nam_meter_start(e.h,"one",3,1,1,nullptr)==NAMPLIVI_ERROR && namplivi_nam_meter_start(e.h,nullptr,3,1,1,&intact)==NAMPLIVI_ERROR,"start pointers validated");
    const char bad[]{char(0xff)};check(namplivi_nam_meter_start(e.h,bad,1,1,1,&intact)==NAMPLIVI_ERROR && poll(e.h)==waiting,"UTF8 refused without replacing current request");
    ok(namplivi_mute(e.h,0));const auto audio=render(e.h,std::vector<float>(96128,.2f));const auto complete=poll(e.h);
    check(complete["state"]==3 && complete["sourceKind"]==1 && complete["nodeId"]=="one" && complete["modelSha256"]==block["model"]["sha256"],"completed source and prepared identity explicit");
    const double levels[]{double(.2f),double(.2f)*.5,double(.2f)*25};
    for(int t=0;t<3;++t) {
        const auto& value=complete["taps"][t]["channels"][0];
        check(value["count"]==96000 && std::abs(value["rms"].get<double>()-levels[t])<1e-10 && value["fullScaleCount"]==(t==2 ? 96000 : 0),"three tap analytic levels and full-scale counts");
    }
    near(audio.back(),.944060876f,"meter output is before the actual protective ceiling");
    check(parameterPoll(e.h).planBuilds==before.planBuilds && parameterPoll(e.h).modelLoads==before.modelLoads
        && parameterPoll(e.h).publishedSequence==before.publishedSequence,"meter commands never publish parameters or rebuild DSP");
    uint32_t needed=0;check(namplivi_nam_meter_poll(e.h,nullptr,0,&needed)==NAMPLIVI_BUFFER,"meter query");std::vector<char> tiny(needed,'!');
    check(namplivi_nam_meter_poll(e.h,tiny.data(),needed-1,&needed)==NAMPLIVI_BUFFER && std::all_of(tiny.begin(),tiny.end(),[](char c){return c=='!';}),"undersized meter buffer intact");
    auto second=start(e.h);check(second>id && namplivi_nam_meter_cancel(e.h,id)==NAMPLIVI_CANCELLED,"old cancellation cannot cancel new request");
    ok(namplivi_nam_meter_cancel(e.h,second));check(poll(e.h)["reason"]==1,"cancel before callback is immediately visible");
    auto third=start(e.h);render(e.h,std::vector<float>(128,.2f));ok(namplivi_nam_meter_cancel(e.h,third));const auto cancelled=poll(e.h);
    render(e.h,std::vector<float>(1024,.2f));ok(namplivi_stop(e.h));check(poll(e.h)==cancelled,"cancelled partial is frozen, including after late processing and stop");
    ok(namplivi_offline(e.h,48000,128));load(e.h,Json::array({block}),2);start(e.h);ok(namplivi_stop(e.h));
    check(poll(e.h)["state"]==4 && poll(e.h)["reason"]==5 && poll(e.h)["framesObserved"]==0,"Stop before any callback produces terminal zero-observation state");
    ok(namplivi_offline(e.h,48000,128));load(e.h,Json::array({block}),3);render(e.h,std::vector<float>(128,.2f));start(e.h);
    auto updates=Json::array({Json{{"id","one"},{"parameters",{{"gain.db",100}}}}});
    check(parameters(e.h,updates,3)==NAMPLIVI_ERROR && poll(e.h)["state"]==1,"refused parameters do not cancel a valid request");
    updates[0]["parameters"]={{"gain.db",0}};ok(parameters(e.h,updates,3));check(poll(e.h)["reason"]==4,"successful parameter publication cancels before new values");
    start(e.h);ok(namplivi_cancel(e.h,4));check(poll(e.h)["reason"]==3,"structure request invalidates without callback");
    load(e.h,Json::array({block}),4);render(e.h,std::vector<float>(128,.2f));start(e.h);
    auto badInput=std::vector<float>(128,.2f);badInput[11]=std::numeric_limits<float>::quiet_NaN();render(e.h,badInput);auto faulty=poll(e.h);
    check(faulty["state"]==4 && faulty["reason"]==9 && faulty["framesObserved"]==12
        && faulty["taps"][0]["channels"][0]["count"]==11 && faulty["taps"][0]["channels"][0]["nonFiniteCount"]==1,
        "original nonfinite input is observed before protection, with common prefix");
    // The collector does not alter the waveform or state, including initial ramps.
    Handle measured,reference;for(auto h:{measured.h,reference.h}) {ok(namplivi_offline(h,48000,97));load(h,Json::array({block}),1);ok(namplivi_mute(h,0));render(h,std::vector<float>(97,.001f));}
    start(measured.h);std::vector<float> signal(98000);for(size_t i=0;i<signal.size();++i)signal[i]=float(.001*std::sin(i*.017));
    check(render(measured.h,signal,{7,8192,97})==render(reference.h,signal,{7,8192,97}),"musical samples bit-identical with and without an active NAM meter");
    check(::poll(measured.h).rtAllocations==0 && ::poll(reference.h).rtAllocations==0,"zero observed RT allocation with the NAM meter active");
}
void republication(const Json& manifest) {
    std::cout<<"TEST NAM meter same-revision plan publication invalidates before adapter/identity replacement\n";
    for(bool scheduled:{false,true}) {
        // A waiting request has no prior acknowledgement to distinguish the old
        // mailbox from a replacement whose sequence starts again at one.
        {
            Handle waitingEngine;ok(namplivi_offline(waitingEngine.h,48000,128));
            const auto original=node(asset(manifest,"half-scale"));load(waitingEngine.h,Json::array({original}),7);
            render(waitingEngine.h,std::vector<float>(128,.2f));if(scheduled)ok(namplivi_offline_schedule(waitingEngine.h,1));
            const auto id=start(waitingEngine.h);auto other=node(asset(manifest,"bias"),"new-model");
            ok(submit(waitingEngine.h,Json::array({other}),7));const auto cancelled=poll(waitingEngine.h);
            check(cancelled["requestId"]==id && cancelled["state"]==4 && cancelled["reason"]==3
                && cancelled["framesObserved"]==0 && cancelled["modelSha256"]==original["model"]["sha256"],
                "Waiting request cancelled before same-revision NAM/GUID/SHA replacement");
            render(waitingEngine.h,std::vector<float>(96512,.2f));
            check(poll(waitingEngine.h)==cancelled,"reused sequence one cannot start old request on replacement model");
        }
        Handle e;ok(namplivi_offline(e.h,48000,128));auto original=node(asset(manifest,"half-scale"));
        load(e.h,Json::array({original}),7);render(e.h,std::vector<float>(128,.2f));
        if(scheduled)ok(namplivi_offline_schedule(e.h,1));
        const auto request=start(e.h);render(e.h,std::vector<float>(1024+37,.2f));const auto before=poll(e.h);
        check(before["state"]==2 && before["framesObserved"]==1024,"real partial before same-revision replacement, adapter has 37 samples");
        auto invalid=original;invalid["parameters"]={{"gain.db",100}};
        check(submit(e.h,Json::array({invalid}),7)==NAMPLIVI_ERROR && poll(e.h)==before,
            "failed preparation at same revision preserves collecting identity and partial");
        auto replacement=node(asset(manifest,"bias"));ok(submit(e.h,Json::array({replacement}),7));
        const auto terminal=poll(e.h);
        check(terminal["requestId"]==request && terminal["state"]==4 && terminal["reason"]==3
            && terminal["framesObserved"]==1024 && terminal["modelSha256"]==original["model"]["sha256"],
            "successful same-revision publication cancels old prepared description immediately");
        if(scheduled) {
            const auto next=start(e.h);const auto waiting=poll(e.h);
            check(submit(e.h,Json::array({replacement}),7)==NAMPLIVI_BUSY && poll(e.h)==waiting,
                "rejected publication with full pending slot preserves new waiting request");
            ok(namplivi_nam_meter_cancel(e.h,next));
        }
        render(e.h,std::vector<float>(96128,.2f));
        if(!scheduled)check(poll(e.h)==terminal,"old metadata cannot complete on replacement model after adapter reset");
        // With a new waiting request, Stop still wins before its final block.
        start(e.h);render(e.h,std::vector<float>(95872,.2f));ok(namplivi_stop(e.h));const auto stopped=poll(e.h);
        check(stopped["state"]==4 && stopped["reason"]==5 && stopped["framesObserved"]<96000,
            "Stop before final block leaves Stopped partial, never completion");
    }
    std::cout<<"PASS NAM meter same-revision direct/scheduled publications, rejected preparations and Stop prefix\n";
}
void pendingPublication(const Json& manifest) {
    std::cout<<"TEST NAM meter Start on same-revision pending plan waits through old fade and new acknowledgement\n";
    Handle e;ok(namplivi_offline(e.h,48000,128));load(e.h,Json::array({node(asset(manifest,"half-scale"))}),7);
    render(e.h,std::vector<float>(1024,.2f));ok(namplivi_offline_schedule(e.h,1));
    auto replacement=node(asset(manifest,"bias"),"new-model");ok(submit(e.h,Json::array({replacement}),7));
    const auto first=start(e.h,"new-model");render(e.h,std::vector<float>(128,.2f));
    check(poll(e.h)["state"]==1 && poll(e.h)["framesObserved"]==0,
        "new request never observes old plan while it fades with identical R and sequence");
    const auto second=start(e.h,"new-model");check(second>first && namplivi_nam_meter_cancel(e.h,first)==NAMPLIVI_CANCELLED,
        "replacement of pending request leaves latest identity intact");
    render(e.h,std::vector<float>(128,.2f));check(poll(e.h)["state"]==1,"second old fade block still waits");
    render(e.h,std::vector<float>(128,.2f));check(poll(e.h)["state"]==1,"new publication first block must acknowledge before observation");
    render(e.h,std::vector<float>(128,.2f));auto begun=poll(e.h);
    check(begun["state"]==2 && begun["firstFrame"]==1408 && begun["framesObserved"]==128,
        "only correctly published and previously acknowledged plan starts window");
    render(e.h,std::vector<float>(96000,.2f));const auto complete=poll(e.h);
    check(complete["requestId"]==second && complete["state"]==3 && complete["framesObserved"]==96000
        && complete["nodeId"]=="new-model" && complete["modelSha256"]==replacement["model"]["sha256"]
        && std::abs(complete["taps"][2]["channels"][0]["rms"].get<double>()-(double(.2f)+.05))<1e-7,
        "complete pending request contains only new NAM samples and actual new metadata");
    std::cout<<"PASS NAM meter publication identity excludes old fade and unacknowledged new block\n";
}
void ir(const Json& manifest) {
    std::cout<<"TEST NAM meter real delayed IR, changing channel counts, sine and tails without reset\n";
    check(namplivi_features() & NAMPLIVI_FEATURE_NAM_IR,"real IR required by the NAM meter integration test");
    const auto root=repository();
    std::ifstream source(root/"fixtures/levels/nam-meter/manifest.json");check(bool(source),"NAM meter IR fixture manifest");auto ir=Json::parse(source);
    ir["path"]=utf8(root/fromUtf8(ir["path"].get<std::string>()));
    auto first=node(asset(manifest,"half-scale"));first["impulseResponse"]=ir;first["parameters"]={{"nam.ir.enabled",1}};
    Handle e;ok(namplivi_offline(e.h,48000,128));load(e.h,Json::array({first}),1);
    render(e.h,std::vector<float>(2048,.2f));start(e.h);render(e.h,std::vector<float>(96128,.2f));auto result=poll(e.h);
    check(result["state"]==3 && result["taps"][1]["channels"].size()==1 && result["taps"][2]["channels"].size()==2,"mono NAM becomes actual stereo after IR");
    const double cabinet=0.12589254117941673; // 10^(-18/20): an IR plays 18 dB below its file
    const double expected[]{.075*cabinet,.0125*cabinet};
    for(int c=0;c<2;++c)check(std::abs(result["taps"][2]["channels"][c]["rms"].get<double>()-expected[c])<1e-7,"actual IR output has independent analytic L/R RMS");
    auto second=node(asset(manifest,"half-scale"),"two");second["parameters"]={{"gain.db",-6.020599913279624}};
    load(e.h,Json::array({first,second}),2);render(e.h,std::vector<float>(2048,.2f));start(e.h,"two");render(e.h,std::vector<float>(96128,.2f));result=poll(e.h);
    check(result["taps"][0]["channels"].size()==1 && result["taps"][1]["channels"].size()==2,"second NAM receives two distinct real channels");
    for(int c=0;c<2;++c) {
        check(std::abs(result["taps"][1]["channels"][c]["rms"].get<double>()-expected[c]*.5)<1e-7,"NAM input observed after its gain on both channels");
        check(std::abs(result["taps"][2]["channels"][c]["rms"].get<double>()-expected[c]*.25)<1e-7,"second NAM output measured before later mixing");
    }
    ok(namplivi_offline(e.h,48000,128));load(e.h,Json::array({first}),3);std::vector<float> impulse(128);impulse[125]=.4f;render(e.h,impulse);
    start(e.h);render(e.h,std::vector<float>(96128,0));result=poll(e.h);
    check(result["taps"][0]["channels"][0]["rms"]==0 && result["taps"][1]["channels"][0]["rms"]==0,"source and NAM input can be silent while IR tail remains");
    for(int c=0;c<2;++c)check(std::abs(result["taps"][2]["channels"][c]["rms"].get<double>()-(c==0 ? .05 : .025)*cabinet/std::sqrt(96000.0))<1e-8,
        "starting meter retains preexisting delayed IR tail");
    ok(namplivi_offline(e.h,48000,97));auto bypass=node(Json());bypass["bypassed"]=true;load(e.h,Json::array({bypass}),4);
    render(e.h,std::vector<float>(97,0));start(e.h);std::vector<float> sine(96193);
    for(size_t i=0;i<sine.size();++i)sine[i]=float(.125*std::sin(2*3.14159265358979323846*(i%100)/100));render(e.h,sine);result=poll(e.h);
    check(std::abs(result["taps"][0]["channels"][0]["rms"].get<double>()-.125/std::sqrt(2.0))<1e-8,"integer-period sine RMS uses independent analytic expectation");
    check(::poll(e.h).rtAllocations==0,"real IR and sine collection allocate nothing in processing");
    // The same sine at 8 kHz in odd blocks: the chain hears it through the boundary, six times
    // oversampled, and the window of 2 s of chain frames still holds whole periods.
    ok(namplivi_offline(e.h,8000,97));load(e.h,Json::array({bypass}),5);
    render(e.h,std::vector<float>(97,0));start(e.h);std::vector<float> slow(16000+8*97+1000);
    for(size_t i=0;i<slow.size();++i)slow[i]=float(.125*std::sin(2*3.14159265358979323846*(i%100)/100));render(e.h,slow);result=poll(e.h);
    const double slowError=std::abs(result["taps"][0]["channels"][0]["rms"].get<double>()-.125/std::sqrt(2.0));
    std::cout<<"SINE rate=8000 block=97 state="<<result["state"]<<" frames="<<result["framesObserved"]<<" rms error "<<slowError<<"\n";
    // Measured: 1.6e-5.
    check(result["state"]==3 && slowError<1e-4,"the sine's RMS through the boundary at 8 kHz");
    check(::poll(e.h).rtAllocations==0,"sine collection through the boundary allocates nothing in processing");
}
}
void namMeterTests(const Json& manifest) {nammetertest::primitives();nammetertest::windows();nammetertest::engine(manifest);nammetertest::republication(manifest);nammetertest::pendingPublication(manifest);nammetertest::ir(manifest);}
