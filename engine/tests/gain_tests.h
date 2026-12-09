// Included by the native harness; uses its independently checked fixture helpers.
NampliviParameterTelemetry parameterPoll(uint64_t h) {
    NampliviParameterTelemetry value{};ok(namplivi_parameter_poll(h,&value,sizeof(value)));return value;
}
int parameters(uint64_t h,const Json& values,uint64_t revision) {
    const auto text=values.dump();return namplivi_parameters(h,text.data(),static_cast<uint32_t>(text.size()),revision);
}
Json gainParameter(const std::string& id,double db) { return {{"id",id},{"parameters",{{"gain.db",db}}}}; }
void gainTests(const Json& manifest) {
    std::cout<<"TEST gain: smoothing onset, retarget, batch rejection, stable NAM and shutdown\n";
    Handle e;ok(namplivi_offline(e.h,48000,128));
    auto gain=node(nullptr,"gain");gain["processor"]=1;
    load(e.h,Json::array({gain}),600);ok(namplivi_mute(e.h,0));
    near(render(e.h,std::vector<float>(2048,.2f)).back(),.2f,"initial standalone gain unity");
    auto before=parameterPoll(e.h);
    check(before.planBuilds==1 && before.modelLoads==0 && before.appliedSequence==1,"initial gain counters");
    // Gain x0.5 specified independently in decibels, exact transition onset at adapter latency.
    ok(parameters(e.h,Json::array({gainParameter("gain",-6.020599913279624)}),600));
    auto queued=parameterPoll(e.h);check(queued.publishedSequence==2 && queued.appliedSequence==1,"publication differs from application");
    auto ramp=render(e.h,std::vector<float>(512,.2f),{1,31,97,13});
    for(int i=0;i<128;++i)near(ramp[i],.2f,"already buffered output remains unchanged");
    check(ramp[128]<.2f && ramp[128]>.199f,"first changed sample ramps from preceding value");
    for(int i=129;i<368;++i)check(ramp[i]<=ramp[i-1] && std::abs(ramp[i]-ramp[i-1])<.00042f,"bounded monotone 240-sample gain ramp");
    near(ramp[367],.1f,"target reached after exactly 240 render samples");
    near(ramp.back(),.1f,"half-amplitude gain target");
    auto applied=parameterPoll(e.h);check(applied.appliedSequence==2 && applied.modelLoads==0 && applied.planBuilds==1,"parameters never rebuild plan");
    // Dense pending updates are a latest-value mailbox rather than an unbounded queue.
    for(int i=0;i<2000;++i)ok(parameters(e.h,Json::array({gainParameter("gain",i==1999 ? 0.0 : -20.0)}),600));
    near(render(e.h,std::vector<float>(1024,.2f)).back(),.2f,"latest of 2000 updates wins");
    const auto serial=parameterPoll(e.h).publishedSequence;
    check(parameters(e.h,Json::array({gainParameter("missing",0)}),600)==NAMPLIVI_ERROR,"unknown identity refused");
    check(parameters(e.h,Json::array({gainParameter("gain",24.01)}),600)==NAMPLIVI_ERROR,"range refused");
    check(parameters(e.h,Json::array(),600)==NAMPLIVI_ERROR,"incomplete batch refused");
    auto invalid=gainParameter("gain",0);invalid["parameters"]["bogus"]=2;
    check(parameters(e.h,Json::array({invalid}),600)==NAMPLIVI_ERROR,"unknown parameter refused");
    check(parameters(e.h,Json::array({gainParameter("gain",0)}),599)==NAMPLIVI_CANCELLED,"stale structure refused");
    check(parameterPoll(e.h).publishedSequence==serial,"all rejected writes retain sequence");
    near(render(e.h,std::vector<float>(1024,.2f)).back(),.2f,"invalid writes preserve signal and gain");
    // Retarget halfway through an upward ramp; no reset to either earlier endpoint.
    ok(parameters(e.h,Json::array({gainParameter("gain",6.020599913279624)}),600));
    auto up=render(e.h,std::vector<float>(128,.1f));
    ok(parameters(e.h,Json::array({gainParameter("gain",-6.020599913279624)}),600));
    auto turn=render(e.h,std::vector<float>(512,.1f));
    check(turn[127]>.15f && turn[128]<turn[127] && turn[128]>.15f,"mid-ramp retarget preserves reached coefficient");
    near(turn.back(),.05f,"retarget reaches half gain");
    // Existing NAM fixture plus gain verifies actual model path, no reload and no adapter flush.
    ok(namplivi_offline(e.h,48000,97));auto nam=node(asset(manifest,"fir"),"nam");
    load(e.h,Json::array({nam}),601);ok(namplivi_mute(e.h,0));render(e.h,std::vector<float>(1940,.2f));
    const auto loaded=parameterPoll(e.h);
    ok(parameters(e.h,Json::array({gainParameter("nam",-6.020599913279624)}),601));
    auto wet=render(e.h,std::vector<float>(970,.2f),{1,97,13});
    near(wet.front(),.075f,"NAM buffered output not flushed by parameter");
    near(wet.back(),.0375f,"gain is applied before real FIR NAM");
    check(parameterPoll(e.h).modelLoads==loaded.modelLoads && parameterPoll(e.h).planBuilds==loaded.planBuilds,"NAM no Reset/load/plan build on parameter");
    // Reuse must retain the exact prepared NAM even when adding a neighboring gain.
    load(e.h,Json::array({nam,gain}),602);ok(namplivi_mute(e.h,0));render(e.h,std::vector<float>(970,.2f));
    check(parameterPoll(e.h).modelLoads==loaded.modelLoads,"surviving NAM retained across structural edit");
    // Invalid second value must not publish the valid first half of a transaction.
    const auto prior=parameterPoll(e.h).publishedSequence;
    check(parameters(e.h,Json::array({gainParameter("nam",-20),gainParameter("gain",25)}),602)==NAMPLIVI_ERROR,"batch atomic rejection");
    check(parameters(e.h,Json::array({gainParameter("nam",-20),gainParameter("nam",0)}),602)==NAMPLIVI_ERROR,"duplicate block refused");
    check(parameterPoll(e.h).publishedSequence==prior,"rejected full batch never visible");
    ok(parameters(e.h,Json::array({gainParameter("nam",24),gainParameter("gain",24)}),602));
    auto limited=render(e.h,std::vector<float>(970,.9f));near(limited.back(),.944060876f,"final ceiling survives positive gains");
    ok(namplivi_mute(e.h,1));auto silent=render(e.h,std::vector<float>(1,.9f));near(silent[0],0,"emergency mute still immediate");
    check(poll(e.h).rtAllocations==0 && poll(e.h).faults==0,"gain paths allocate/free nothing in render");
    ok(namplivi_stop(e.h));ok(namplivi_collect(e.h));
    check(parameterPoll(e.h).structureRevision==0,"stop without another audio block releases parameter state");
    check(parameters(e.h,Json::array(),602)==NAMPLIVI_ERROR,"updates after stop refused");
    NampliviParameterTelemetry intact{};std::memset(&intact,0xa5,sizeof(intact));const auto copy=intact;
    check(namplivi_parameter_poll(e.h,&intact,sizeof(intact)-1)==NAMPLIVI_ERROR && std::memcmp(&intact,&copy,sizeof(intact))==0,"invalid parameter telemetry buffer unchanged");
    ok(namplivi_offline(e.h,48000,128));ok(namplivi_cancel(e.h,603));
    auto badProcessor=gain;badProcessor["processor"]=1.5;
    check(submit(e.h,Json::array({badProcessor}),603)==NAMPLIVI_ERROR,"fractional processor cannot be truncated to enum");
    for(const auto& tooLarge:Json::array({4294967297ULL,-4294967296LL,18446744073709551615ULL})) {
        badProcessor["processor"]=tooLarge;
        check(submit(e.h,Json::array({badProcessor}),603)==NAMPLIVI_ERROR,"wide integer processor cannot be narrowed to enum");
    }
    std::cout<<"PASS gain 5ms ramps, transactional mailbox, persistent NAM, limits, emergency and stop\n";
}
void scheduledGainTests(const Json& manifest) {
    std::cout<<"TEST scheduled offline uses live fade/exchange/retirement path without device\n";
    Handle e;ok(namplivi_offline(e.h,48000,128));ok(namplivi_offline_schedule(e.h,1));
    auto half=node(asset(manifest,"half-scale"),"nam");
    load(e.h,Json::array({half}),700);
    check(poll(e.h).appliedRevision==0,"scheduled publication not prematurely acknowledged");
    ok(namplivi_mute(e.h,0));near(render(e.h,std::vector<float>(2048,.2f)).back(),.1f,"scheduled baseline");
    auto gain=node(nullptr,"gain");gain["processor"]=1;gain["parameters"]={{"gain.db",-6.020599913279624}};
    load(e.h,Json::array({half,gain}),701);
    const auto early=render(e.h,std::vector<float>(256,.2f),{1,7,31});
    check(poll(e.h).appliedRevision==700,"plan not replaced before fade reaches zero");
    near(early.front(),.1f,"queued swap preserves already buffered sample");
    const auto later=render(e.h,std::vector<float>(768,.2f),{13,97,1});
    std::vector<float> joined=early;joined.insert(joined.end(),later.begin(),later.end());
    float previous=.1f,largest=0;for(float value:joined) {largest=std::max(largest,std::abs(value-previous));previous=value;}
    check(largest<.00042f,"no initial or swap-boundary jump beyond ramp bound");
    near(joined[367],0,"fade has reached zero before exchange");
    check(poll(e.h).appliedRevision==701,"swap acknowledged after fade");
    near(joined.back(),.05f,"new structure gain rendered after exchange");
    check(parameterPoll(e.h).modelLoads==1,"shared NAM processed by one plan and not reloaded");
    // A pending slot is bounded and rejects immediately; old valid graph survives.
    load(e.h,Json::array({half}),702);
    check(submit(e.h,Json::array({half}),702)==NAMPLIVI_BUSY,"second pending plan rejected");
    ok(namplivi_mute(e.h,0));render(e.h,std::vector<float>(1024,.2f));
    check(poll(e.h).appliedRevision==702,"first pending plan remains intact after saturation");
    // Cancel a model replacement, then restore the still-active prior signature.
    auto replacement=node(asset(manifest,"bias"),"nam");
    load(e.h,Json::array({replacement}),703);const auto prepared=parameterPoll(e.h).modelLoads;
    ok(namplivi_cancel(e.h,704));render(e.h,std::vector<float>(1024,.2f));
    check(poll(e.h).appliedRevision==702,"cancelled pending model never applied");
    ok(namplivi_collect(e.h));load(e.h,Json::array({half}),704);
    check(parameterPoll(e.h).modelLoads==prepared,"cancelled replacement does not evict surviving active NAM");
    near(render(e.h,std::vector<float>(1024,.2f)).back(),.1f,"active original signal survives cancellation and republish");
    // Duplicate textual parameter keys must not be silently overwritten by JSON parsing.
    const std::string duplicate="[{\"id\":\"nam\",\"parameters\":{\"gain.db\":0,\"gain.db\":-20}}]";
    check(namplivi_parameters(e.h,duplicate.data(),static_cast<uint32_t>(duplicate.size()),704)==NAMPLIVI_ERROR,"duplicate JSON parameter keys refused");
    // All three plan positions may be occupied; stop owns and reclaims them without another block.
    load(e.h,Json::array({half,gain}),705);render(e.h,std::vector<float>(1024,.2f));
    load(e.h,Json::array({half}),706);
    ok(namplivi_stop(e.h));ok(namplivi_collect(e.h));
    check(parameterPoll(e.h).structureRevision==0 && poll(e.h).muted,"scheduled stop reclaims active pending retired without callback");
    check(poll(e.h).rtAllocations==0 && poll(e.h).faults==0,"scheduled transitions have no audio allocation/free/fault");
    std::cout<<"SCHEDULED maximum adjacent delta="<<largest<<" constant input=.2 rate=48000 block=128\n";
    std::cout<<"PASS scheduled gain transitions saturation cancellation ownership and stop\n";
}
