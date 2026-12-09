#include "reverb_contract.h"
#include "gain_node.h"
namespace reverbcontracttest {
template<class F> void rejects(F action,const char* message) {bool rejected=false;try{action();}catch(const std::exception&){rejected=true;}check(rejected,message);}
struct WrongLatencyDouble final : namplivi::ProcessingNode {
    bool process(const namplivi::ProcessBlock&,const namplivi::NodeParameters&) noexcept override{return false;}
    uint32_t latencyFrames() const noexcept override{return 1;}
};
struct LifetimeTestDouble final : namplivi::ProcessingNode {
    const namplivi::ReverbMemoryBudget& budget;bool& destroyed;bool& reservedAtDestruction;
    LifetimeTestDouble(const namplivi::ReverbMemoryBudget& b,bool& d,bool& r):budget(b),destroyed(d),reservedAtDestruction(r) {}
    ~LifetimeTestDouble() override {destroyed=true;reservedAtDestruction=budget.used==namplivi::ReverbInstanceMemoryBytes;}
    bool process(const namplivi::ProcessBlock&,const namplivi::NodeParameters&) noexcept override{return false;}
};
void admission() {
    std::cout<<"TEST reverb contract, physical parameters and memory admission; GainNode factory TEST DOUBLE, no reverb DSP\n";
    auto values=namplivi::reverbDefaults();check(values[0]==50 && values[1]==50 && values[2]==25 && values[4]==100 && namplivi::validReverbParameters(values),"four exact reverb defaults");
    values[namplivi::reverbParameterSlot("reverb.decay.percent")]=83.567;values[namplivi::reverbParameterSlot("reverb.damping.percent")]=94.875;
    values[namplivi::reverbParameterSlot("reverb.mix.percent")]=37.125;
    check(values[0]==83.567 && values[1]==94.875 && values[2]==37.125,"public IDs map to exact physical slots");
    check(values[3]==namplivi::ReverbDigital && namplivi::reverbParameterSlot("reverb.type")==namplivi::ReverbTypeIndex,"the type defaults to digital");
    check(namplivi::reverbParameterSlot("reverb.width.percent")==namplivi::ReverbWidthPercent,"the width has its slot");
    for(double type:{0.,1.,2.,3.}) {auto typed=values;typed[3]=type;check(namplivi::validReverbParameters(typed),"the four types admitted");}
    for(double type:{-1.,.5,4.,std::numeric_limits<double>::quiet_NaN()}) {auto typed=values;typed[3]=type;check(!namplivi::validReverbParameters(typed),"an unknown type rejected");}
    for(const char* key:{"gain.db","nam.output.gain.db","lane.delay.ms","delay.time.ms","reverb.unknown"})rejects([&]{namplivi::reverbParameterSlot(key);},"foreign reverb parameter rejected");
    for(uint32_t slot:{0u,1u,2u,4u})for(double bad:{-1.0,std::numeric_limits<double>::infinity(),std::numeric_limits<double>::quiet_NaN(),100.1}) {
        auto invalid=values;invalid[slot]=bad;check(!namplivi::validReverbParameters(invalid),"reverb physical boundary/nonfinite rejected");
    }
    auto budget=std::make_shared<namplivi::ReverbMemoryBudget>();unsigned calls=0;
    auto gainTestDouble=[&](const namplivi::PrepareSpec& spec,const namplivi::NodeParameters& initial)->std::unique_ptr<namplivi::ProcessingNode> {
        ++calls;check(budget->used>=namplivi::ReverbInstanceMemoryBytes,"reservation exists before factory");
        check(initial==values,"factory receives all physical targets unchanged");
        return std::make_unique<namplivi::GainNode>(spec,0); // Explicitly a gain, never a reverb implementation.
    };
    for(uint32_t channels:{1u,2u})for(double rate:{8000.0,44100.0,48000.25,192000.0}) {
        auto prepared=namplivi::prepareReverb({rate,97,channels},values,budget,gainTestDouble);
        check(budget->used==namplivi::ReverbInstanceMemoryBytes && prepared.processor->latencyFrames()==0,"admitted instance reservation and zero algorithmic latency");
        std::array<double,4> left{.25,-.5,0,1},right{-.75,.125,1,0};const auto oldLeft=left,oldRight=right;
        const double* input[]{left.data(),right.data()};double* output[]{left.data(),right.data()};namplivi::NodeParameters gainValues{};
        check(prepared.processor->process({input,output,channels,4},gainValues) && left==oldLeft && right==oldRight,
            "real GainNode test double preserves independent channels and in-place contract");
    }
    check(calls==8 && budget->used==0,"all admitted test double leases reclaimed outside processing");
    check(namplivi::reverbDigitalBytes({192000,256,2})==886320,"maximum digital topology lines");
    check(namplivi::reverbDigitalBytes({192000,32,1})==886320 && namplivi::reverbDigitalBytes({8000,256,2})==36832,
        "mono and minimum-rate digital byte bounds are topology calculations, not DSP measurements");
    check(namplivi::reverbLineBytes({192000,256,2})+namplivi::ReverbPreparationReserveBytes<=namplivi::ReverbInstanceMemoryBytes,
        "the four types' lines at the highest rate fit the instance budget");
    check(namplivi::reverbLineBytes({192000,256,2})>namplivi::reverbDigitalBytes({192000,256,2})+1024*1024,
        "room, plate and spring hold lines of their own");
    const auto lengths=namplivi::reverbLineLengths({192000,256,2});
    check(lengths[0]==std::array<uint32_t,12>{4858,5172,5559,5903,6191,6491,6778,7040,2420,1920,1484,979}
        && lengths[1]==std::array<uint32_t,12>{4958,5272,5659,6003,6291,6591,6878,7140,2520,2020,1584,1079},"exact maximum lengths in line order");
    check(namplivi::reverbLineLengths({48000.25,97,2})==namplivi::reverbLineLengths({48000,128,2}),"fractional Fs truncates lengths, not PrepareSpec passed to factory");
    check(namplivi::reverbLineLengths({44100,128,1})==namplivi::reverbLineLengths({44100,128,2}),"a mono input renders both networks");
    for(uint32_t slot:{0u,1u,2u,4u})for(double endpoint:{0.0,100.0}) {
        auto edge=values;edge[slot]=endpoint;check(namplivi::validReverbParameters(edge),"all reverb parameter endpoints admitted");
    }
    for(const namplivi::PrepareSpec invalid:std::array<namplivi::PrepareSpec,5>{{{7999,128,1},{192001,128,1},{48000,31,1},{48000,257,1},{48000,128,3}}})
        rejects([&]{namplivi::prepareReverb(invalid,values,budget,gainTestDouble);},"bad preparation rejected before factory");
    check(calls==8 && budget->used==0,"invalid preparation never reserves or invokes factory");
    for(double rate:{std::numeric_limits<double>::quiet_NaN(),std::numeric_limits<double>::infinity()})
        rejects([&]{namplivi::prepareReverb({rate,128,1},values,budget,gainTestDouble);},"nonfinite preparation rejected before arithmetic");
    rejects([&]{namplivi::prepareReverb({48000,128,0},values,budget,gainTestDouble);},"zero channels rejected");
    rejects([&]{namplivi::prepareReverb({48000,128,1},values,nullptr,gainTestDouble);},"null reservation owner rejected before factory");
    check(calls==8 && budget->used==0,"invalid spec or budget never invokes factory");
    auto invalid=values;invalid[0]=-1;rejects([&]{namplivi::prepareReverb({48000,128,1},invalid,budget,gainTestDouble);},"invalid initial reverb rejected before factory");
    rejects([&]{namplivi::prepareReverb({48000,128,1},values,budget,[](auto&,auto&)->std::unique_ptr<namplivi::ProcessingNode>{throw std::bad_alloc();});},"factory allocation failure contained");
    rejects([&]{namplivi::prepareReverb({48000,128,1},values,budget,[](auto&,auto&)->std::unique_ptr<namplivi::ProcessingNode>{return nullptr;});},"null factory result rejected");
    rejects([&]{namplivi::prepareReverb({48000,128,1},values,budget,[](auto&,auto&){return std::make_unique<WrongLatencyDouble>();});},"nonzero algorithmic latency rejected");
    check(budget->used==0,"all rejected factory results release reservation");
    bool destroyed=false,reservedAtDestruction=false;
    rejects([&]{
        auto prepared=namplivi::prepareReverb({48000,128,2},values,budget,[&](auto&,auto&){
            return std::make_unique<LifetimeTestDouble>(*budget,destroyed,reservedAtDestruction);
        });
        throw std::runtime_error("TEST DOUBLE: revision cancelled after successful preparation");
    },"control transaction unwinds a prepared test double on cancellation");
    check(destroyed && reservedAtDestruction && budget->used==0,"processor destroyed before its reservation and full rollback without callback");
    uint64_t planBytes=0;for(int i=0;i<32;++i)namplivi::admitReverbPlanMemory(planBytes);
    rejects([&]{namplivi::admitReverbPlanMemory(planBytes);},"per-plan admission rejects 33rd reservation");
    check(planBytes==namplivi::ReverbMaximumPlanMemoryBytes,"failed plan admission leaves count intact");
    std::vector<std::shared_ptr<namplivi::ReverbMemoryLease>> leases;
    for(int i=0;i<64;++i)leases.push_back(std::make_shared<namplivi::ReverbMemoryLease>(budget));
    rejects([&]{auto overflow=std::make_shared<namplivi::ReverbMemoryLease>(budget);},"live admission includes retained plans");
    rejects([&]{namplivi::prepareReverb({48000,128,1},values,budget,gainTestDouble);},"exhausted live budget prevents factory call");
    check(calls==8,"no allocation factory after failed live admission");
    auto retained=leases.back();leases.pop_back();check(budget->used==namplivi::ReverbMaximumLiveMemoryBytes,"same runtime shared by plans is reserved once and retained");
    retained.reset();check(budget->used==63*namplivi::ReverbInstanceMemoryBytes,"last owner releases one reservation");
    leases.clear();check(budget->used==0,"all reverb reservations recovered without audio callbacks");
    std::cout<<"PASS reverb contract: 8 real GainNode test doubles, 32 plan/64 live reservation bounds; no reverb buffers or response measured\n";
}
void absent(const Json& manifest) {
    if(namplivi_features() & NAMPLIVI_FEATURE_REVERB) {std::cout<<"SKIP absent-reverb branch: real DSP feature present\n";return;}
    std::cout<<"TEST absent reverb capability refuses active/bypassed blocks and retains actual Gain/NAM\n";
    Handle e;ok(namplivi_offline(e.h,48000,128));Json gain={{"id","gain"},{"kind",0},{"processor",1},{"bypassed",false},{"model",nullptr}};
    const auto nam=node(asset(manifest,"half-scale"));load(e.h,Json::array({gain,nam}),42);ok(namplivi_mute(e.h,0));
    near(render(e.h,std::vector<float>(1024,.2f)).back(),.1f,"Gain and NAM witness before reverb refusal");const auto before=parameterPoll(e.h);
    Json reverb={{"id","echo"},{"kind",0},{"processor",3},{"bypassed",false},{"model",nullptr},
        {"parameters",{{"reverb.decay.percent",100},{"reverb.damping.percent",95},{"reverb.mix.percent",100}}}};
    for(bool bypass:{false,true}) {
        reverb["bypassed"]=bypass;check(submit(e.h,Json::array({gain,reverb,nam}),42)==NAMPLIVI_ERROR,"reverb plan refused regardless of bypass");
        check(parameterPoll(e.h).planBuilds==before.planBuilds && parameterPoll(e.h).modelLoads==before.modelLoads
            && parameterPoll(e.h).publishedSequence==before.publishedSequence,"refusal publishes no new plan or parameters");
        ok(namplivi_mute(e.h,0));near(render(e.h,std::vector<float>(1024,.2f)).back(),.1f,"refused reverb never substitutes a passthrough for existing chain");
    }
    Json lane={{"id","lane"},{"kind",2},{"bypassed",false},{"children",Json::array({reverb})}};
    Json split={{"id","split"},{"kind",1},{"bypassed",true},{"children",Json::array({lane})}};
    check(submit(e.h,Json::array({gain,split,nam}),42)==NAMPLIVI_ERROR,"inherited bypass cannot admit absent reverb");
    check(parameterPoll(e.h).planBuilds==before.planBuilds && parameterPoll(e.h).publishedSequence==before.publishedSequence,"nested refusal preserves publication");
    const auto update=Json::array({Json{{"id","gain"},{"parameters",{{"reverb.decay.percent",50}}}},Json{{"id","one"},{"parameters",Json::object()}}});
    check(::parameters(e.h,update,42)==NAMPLIVI_ERROR && parameterPoll(e.h).publishedSequence==before.publishedSequence,"reverb keys on real gain refused atomically");
    check(::poll(e.h).rtAllocations==0,"existing musical witness retains allocation guard");
    ok(namplivi_stop(e.h));check(::poll(e.h).running==0,"Stop completes after refused reverb with no more render callbacks");
    if(namplivi_features() & NAMPLIVI_FEATURE_DELAY) {
        ok(namplivi_offline(e.h,48000,128));
        Json delay={{"id","actual-delay"},{"kind",0},{"processor",2},{"bypassed",false},
            {"parameters",{{"delay.time.ms",1},{"delay.feedback.percent",0},{"delay.mix.percent",100}}}};
        load(e.h,Json::array({delay}),43);ok(namplivi_mute(e.h,0));render(e.h,std::vector<float>(1024,0));
        check(submit(e.h,Json::array({delay,reverb}),43)==NAMPLIVI_ERROR,"real delay plan survives unsupported reverb request");
        ok(namplivi_mute(e.h,0));render(e.h,std::vector<float>(1024,0));
        std::vector<float> impulse(512,0);impulse[0]=.25f;const auto response=render(e.h,impulse);
        for(size_t i=0;i<response.size();++i)near(response[i],i==176?.25f:0,"prior actual delay exact 48-frame echo plus 128-frame adapter");
    }
    std::cout<<"PASS unavailable reverb: no production capability or DSP substituted; prior NAM/Gain retained\n";
}
}
void reverbContractTests(const Json& manifest) {reverbcontracttest::admission();reverbcontracttest::absent(manifest);}
