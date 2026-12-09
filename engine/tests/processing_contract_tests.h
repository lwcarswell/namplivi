#include "gain_node.h"
void processingContractTests(const Json& manifest) {
    std::cout<<"TEST shared processing contract: stereo gain, aliasing, bounded frames and a NAM block without a gate\n";
    namplivi::GainNode stereo({48000,128,2},-6.020599913279624);
    namplivi::NodeParameters parameters{};parameters[namplivi::GainDb]=-6.020599913279624;
    std::array<double,128> left{},right{},outLeft{},outRight{};left.fill(.2);right.fill(-.4);
    const double* input[]{left.data(),right.data()};double* output[]{outLeft.data(),outRight.data()};
    check(stereo.process({input,output,2,128},parameters),"stereo gain renders");
    near(static_cast<float>(outLeft.back()),.1f,"left gain");near(static_cast<float>(outRight.back()),-.2f,"right preserved and scaled independently");
    double* aliased[]{left.data(),right.data()};check(stereo.process({input,aliased,2,128},parameters),"inplace processor input output alias");
    near(static_cast<float>(left.back()),.1f,"left inplace");near(static_cast<float>(right.back()),-.2f,"right inplace");
    outLeft.fill(.77);outRight.fill(.77);
    check(!stereo.process({input,output,2,129},parameters),"oversized block refused before access");
    check(!stereo.process({input,output,1,128},parameters),"unprepared channel count refused");
    parameters[namplivi::GainDb]=std::numeric_limits<double>::quiet_NaN();check(!stereo.process({input,output,2,128},parameters),"nonfinite gain rejected by node");
    check(outLeft.front()==.77 && outRight.back()==.77,"rejected process does not modify output");
    check(stereo.latencyFrames()==0,"gain zero latency");
    bool rejected=false;try {namplivi::GainNode invalid({std::numeric_limits<double>::quiet_NaN(),128,2},0);}catch(const std::invalid_argument&){rejected=true;}
    check(rejected,"invalid preparation rejected before numeric conversion");
    Handle e;ok(namplivi_offline(e.h,48000,128));auto nam=node(asset(manifest,"half-scale"));
    load(e.h,Json::array({nam}),750);ok(namplivi_mute(e.h,0));near(render(e.h,std::vector<float>(1024,.2f)).back(),.1f,"a NAM block plays its model alone");
    for(const char* key:{"nam.gate.enabled","nam.gate.threshold.db"}) {
        auto values=Json::array({Json{{"id","one"},{"parameters",{{key,0}}}}});
        check(::parameters(e.h,values,750)==NAMPLIVI_ERROR,"a NAM block has no gate setting any more");
    }
    ok(::parameters(e.h,Json::array({Json{{"id","one"},{"parameters",{{"gain.db",0}}}}}),750));
    uint64_t revision=750;
    for(const char* key:{"nam.gate.enabled","nam.gate.threshold.db"}) {
        auto gated=nam;gated["parameters"]={{key,0}};
        ok(namplivi_cancel(e.h,++revision));
        check(submit(e.h,Json::array({gated}),revision)==NAMPLIVI_ERROR,"a plan giving a NAM block a gate is refused");
    }
    check(poll(e.h).rtAllocations==0 && poll(e.h).faults==0,"common node contract retains allocation guards");
    std::cout<<"PASS processing contract, a NAM block without a gate; native features report implemented capabilities\n";
}
void toneContractTests(const Json& manifest) {
    std::cout<<"TEST tone stack always on: a band changes a new NAM block, bounds, no switch\n";
    Handle e;ok(namplivi_offline(e.h,48000,128));auto nam=node(asset(manifest,"half-scale"));
    nam["parameters"]={{"gain.db",0},{"nam.tone.bass",5},{"nam.tone.middle",5},{"nam.tone.treble",5}};
    load(e.h,Json::array({nam}),990);ok(namplivi_mute(e.h,0));
    near(render(e.h,std::vector<float>(1024,.2f)).back(),.1f,"bands at their default leave the NAM output unchanged");
    auto values=Json::array({Json{{"id","one"},{"parameters",nam["parameters"]}}});
    values[0]["parameters"]["nam.tone.bass"]=2.5;
    if((namplivi_features()&NAMPLIVI_FEATURE_NAM_TONE_STACK)==0) {
        check(::parameters(e.h,values,990)==NAMPLIVI_ERROR,"a build without the tone stack refuses a band it cannot apply");
    } else {
        ok(::parameters(e.h,values,990));
        // At a constant input only the low shelf acts, by 4 dB per step from 5: -10 dB at 2.5.
        near(render(e.h,std::vector<float>(4096,.2f)).back(),static_cast<float>(.1*std::pow(10.0,-.5)),"a band changed changes a new NAM block's output");
    }
    const auto before=parameterPoll(e.h);check(before.modelLoads==1 && before.planBuilds==1,"tone parameters keep existing NAM and plan");
    for(const char* id:{"nam.tone.bass","nam.tone.middle","nam.tone.treble"})for(double bad:{-.001,10.001}) {
        auto invalid=values;invalid[0]["parameters"][id]=bad;
        check(::parameters(e.h,invalid,990)==NAMPLIVI_ERROR,"tone band range enforced natively");
    }
    for(double state:{0.0,1.0}) {
        auto invalid=values;invalid[0]["parameters"]["nam.tone.enabled"]=state;
        check(::parameters(e.h,invalid,990)==NAMPLIVI_ERROR,"the tone stack has no switch");
    }
    check(parameterPoll(e.h).publishedSequence==before.publishedSequence,"invalid tone snapshot rejected atomically");
    check(poll(e.h).rtAllocations==0 && poll(e.h).faults==0,"tone contract retains render guards");
    std::cout<<"PASS tone stack always on; DSP implementation remains D-owned\n";
}
