#include "compressor_contract.h"
#include "gain_node.h"
namespace compressorcontracttest {
template<class F> void rejects(F action,const char* message) {bool rejected=false;try{action();}catch(const std::exception&){rejected=true;}check(rejected,message);}
struct WrongLatencyDouble final : namplivi::ProcessingNode {
    bool process(const namplivi::ProcessBlock&,const namplivi::NodeParameters&) noexcept override{return false;}
    uint32_t latencyFrames() const noexcept override{return 1;}
};
struct LifetimeTestDouble final : namplivi::ProcessingNode {
    const namplivi::CompressorMemoryBudget& budget;bool& destroyed;bool& reservedAtDestruction;
    LifetimeTestDouble(const namplivi::CompressorMemoryBudget& b,bool& d,bool& r):budget(b),destroyed(d),reservedAtDestruction(r) {}
    ~LifetimeTestDouble() override {destroyed=true;reservedAtDestruction=budget.used==namplivi::CompressorInstanceMemoryBytes;}
    bool process(const namplivi::ProcessBlock&,const namplivi::NodeParameters&) noexcept override{return false;}
};
void admission() {
    std::cout<<"TEST compressor contract, physical parameters and memory admission; GainNode factory TEST DOUBLE, no compressor DSP\n";
    auto values=namplivi::compressorDefaults();
    check(values[0]==-18 && values[1]==4 && values[2]==10 && values[3]==100 && values[4]==0
        && namplivi::validCompressorParameters(values),"five exact compressor defaults");
    const std::array<const char*,5> ids{"compressor.threshold.db","compressor.ratio","compressor.attack.ms","compressor.release.ms","compressor.output.gain.db"};
    const std::array<double,5> targets{-23.567,7.125,4.875,587.125,-2.375},minimum{-60,1,.1,10,-24},maximum{0,20,100,2000,24};
    for(uint32_t slot=0;slot<5;++slot) {
        check(namplivi::compressorParameterSlot(ids[slot])==slot,"public ID maps to expected physical slot");
        values[slot]=targets[slot];
        for(double bad:{minimum[slot]-.001,maximum[slot]+.001,std::numeric_limits<double>::infinity(),
            -std::numeric_limits<double>::infinity(),std::numeric_limits<double>::quiet_NaN()}) {
            auto invalid=namplivi::compressorDefaults();invalid[slot]=bad;
            check(!namplivi::validCompressorParameters(invalid),"compressor physical bounds and nonfinite rejected");
        }
        for(double edge:{minimum[slot],maximum[slot]}) {
            auto valid=namplivi::compressorDefaults();valid[slot]=edge;
            check(namplivi::validCompressorParameters(valid),"all five parameter endpoints admitted");
        }
    }
    check(namplivi::validCompressorParameters(values),"all nondefault physical targets valid");
    for(const char* key:{"gain.db","nam.output.gain.db","lane.delay.ms","delay.time.ms","reverb.mix.percent","compressor.unknown"})
        rejects([&]{namplivi::compressorParameterSlot(key);},"foreign compressor parameter rejected");
    check(namplivi::CompressorInstanceMemoryBytes==65536 && namplivi::CompressorMaximumPlanMemoryBytes==2097152
        && namplivi::CompressorMaximumLiveMemoryBytes==4194304 && namplivi::CompressorScratchBytes==4096
        && namplivi::CompressorPreparationReserveBytes==32768,"compressor budget constants, no actual DSP memory measured");
    auto budget=std::make_shared<namplivi::CompressorMemoryBudget>();unsigned calls=0;
    auto gainTestDouble=[&](const namplivi::PrepareSpec& spec,const namplivi::NodeParameters& initial)->std::unique_ptr<namplivi::ProcessingNode> {
        ++calls;check(budget->used>=namplivi::CompressorInstanceMemoryBytes,"reservation exists before factory");
        check(initial==values,"factory receives all physical targets unchanged");
        return std::make_unique<namplivi::GainNode>(spec,0); // Explicitly a gain, never a compressor implementation.
    };
    for(uint32_t channels:{1u,2u})for(double rate:{8000.0,44100.0,48000.25,192000.0}) {
        auto prepared=namplivi::prepareCompressor({rate,97,channels},values,budget,gainTestDouble);
        check(budget->used==namplivi::CompressorInstanceMemoryBytes && prepared.processor->latencyFrames()==0,"admitted instance reservation and zero algorithmic latency");
        std::array<double,4> left{.25,-.5,0,1},right{-.75,.125,1,0};const auto oldLeft=left,oldRight=right;
        const double* input[]{left.data(),right.data()};double* output[]{left.data(),right.data()};namplivi::NodeParameters gainValues{};
        check(prepared.processor->process({input,output,channels,4},gainValues) && left==oldLeft && right==oldRight,
            "real GainNode test double preserves independent channels and in-place contract");
    }
    check(calls==8 && budget->used==0,"all admitted test double leases reclaimed outside processing");
    for(const namplivi::PrepareSpec invalid:std::array<namplivi::PrepareSpec,5>{{{7999,128,1},{192001,128,1},{48000,31,1},{48000,257,1},{48000,128,3}}})
        rejects([&]{namplivi::prepareCompressor(invalid,values,budget,gainTestDouble);},"bad preparation rejected before factory");
    check(calls==8 && budget->used==0,"invalid preparation never reserves or invokes factory");
    for(double rate:{std::numeric_limits<double>::quiet_NaN(),std::numeric_limits<double>::infinity()})
        rejects([&]{namplivi::prepareCompressor({rate,128,1},values,budget,gainTestDouble);},"nonfinite preparation rejected before arithmetic");
    rejects([&]{namplivi::prepareCompressor({48000,128,0},values,budget,gainTestDouble);},"zero channels rejected");
    rejects([&]{namplivi::prepareCompressor({48000,128,1},values,nullptr,gainTestDouble);},"null reservation owner rejected before factory");
    check(calls==8 && budget->used==0,"invalid spec or budget never invokes factory");
    auto invalid=values;invalid[0]=-60.001;rejects([&]{namplivi::prepareCompressor({48000,128,1},invalid,budget,gainTestDouble);},"invalid initial compressor rejected before factory");
    rejects([&]{namplivi::prepareCompressor({48000,128,1},values,budget,[](auto&,auto&)->std::unique_ptr<namplivi::ProcessingNode>{throw std::bad_alloc();});},"factory allocation failure contained");
    rejects([&]{namplivi::prepareCompressor({48000,128,1},values,budget,[](auto&,auto&)->std::unique_ptr<namplivi::ProcessingNode>{return nullptr;});},"null factory result rejected");
    rejects([&]{namplivi::prepareCompressor({48000,128,1},values,budget,[](auto&,auto&){return std::make_unique<WrongLatencyDouble>();});},"nonzero algorithmic latency rejected");
    check(budget->used==0,"all rejected factory results release reservation");
    bool destroyed=false,reservedAtDestruction=false;
    rejects([&]{
        auto prepared=namplivi::prepareCompressor({48000,128,2},values,budget,[&](auto&,auto&){
            return std::make_unique<LifetimeTestDouble>(*budget,destroyed,reservedAtDestruction);
        });
        throw std::runtime_error("TEST DOUBLE: revision cancelled after successful preparation");
    },"control transaction unwinds a prepared test double on cancellation");
    check(destroyed && reservedAtDestruction && budget->used==0,"processor destroyed before its reservation and full rollback without callback");
    uint64_t planBytes=0;for(int i=0;i<32;++i)namplivi::admitCompressorPlanMemory(planBytes);
    rejects([&]{namplivi::admitCompressorPlanMemory(planBytes);},"per-plan admission rejects 33rd reservation");
    check(planBytes==namplivi::CompressorMaximumPlanMemoryBytes,"failed plan admission leaves count intact");
    std::vector<std::shared_ptr<namplivi::CompressorMemoryLease>> leases;
    for(int i=0;i<64;++i)leases.push_back(std::make_shared<namplivi::CompressorMemoryLease>(budget));
    rejects([&]{auto overflow=std::make_shared<namplivi::CompressorMemoryLease>(budget);},"live admission includes retained plans");
    rejects([&]{namplivi::prepareCompressor({48000,128,1},values,budget,gainTestDouble);},"exhausted live budget prevents factory call");
    check(calls==8,"no allocation factory after failed live admission");
    auto retained=leases.back();leases.pop_back();check(budget->used==namplivi::CompressorMaximumLiveMemoryBytes,"same runtime shared by plans is reserved once and retained");
    retained.reset();check(budget->used==63*namplivi::CompressorInstanceMemoryBytes,"last owner releases one reservation");
    leases.clear();check(budget->used==0,"all compressor reservations recovered without audio callbacks");
    planBytes=std::numeric_limits<uint64_t>::max();
    rejects([&]{namplivi::admitCompressorPlanMemory(planBytes);},"corrupted oversized plan counter cannot wrap");
    check(planBytes==std::numeric_limits<uint64_t>::max(),"oversized plan counter unchanged on rejection");
    budget->used=std::numeric_limits<uint64_t>::max();
    rejects([&]{auto overflow=std::make_shared<namplivi::CompressorMemoryLease>(budget);},"oversized live counter cannot wrap");
    check(budget->used==std::numeric_limits<uint64_t>::max(),"oversized live counter unchanged on rejection");budget->used=0;

    std::cout<<"PASS compressor contract: 8 real GainNode test doubles, 32 plan/64 live reservation bounds; no compressor scratch or response measured\n";
}
void absent(const Json& manifest) {
    if(namplivi_features() & NAMPLIVI_FEATURE_COMPRESSOR) {std::cout<<"SKIP absent-compressor branch: real DSP feature present\n";return;}
    std::cout<<"TEST absent compressor capability refuses active/bypassed blocks and retains actual Gain/NAM; features="<<namplivi_features()<<"\n";
    Handle e;ok(namplivi_offline(e.h,48000,128));Json gain={{"id","gain"},{"kind",0},{"processor",1},{"bypassed",false},{"model",nullptr}};
    const auto nam=node(asset(manifest,"half-scale"));load(e.h,Json::array({gain,nam}),42);ok(namplivi_mute(e.h,0));
    near(render(e.h,std::vector<float>(1024,.2f)).back(),.1f,"Gain and NAM witness before compressor refusal");const auto before=parameterPoll(e.h);
    Json compressor={{"id","echo"},{"kind",0},{"processor",4},{"bypassed",false},{"model",nullptr},
        {"parameters",{{"compressor.threshold.db",-23.567},{"compressor.ratio",7.125},{"compressor.attack.ms",4.875},{"compressor.release.ms",587.125},{"compressor.output.gain.db",-2.375}}}};
    for(bool bypass:{false,true}) {
        compressor["bypassed"]=bypass;check(submit(e.h,Json::array({gain,compressor,nam}),42)==NAMPLIVI_ERROR,"compressor plan refused regardless of bypass");
        check(parameterPoll(e.h).planBuilds==before.planBuilds && parameterPoll(e.h).modelLoads==before.modelLoads
            && parameterPoll(e.h).publishedSequence==before.publishedSequence,"refusal publishes no new plan or parameters");
        ok(namplivi_mute(e.h,0));near(render(e.h,std::vector<float>(1024,.2f)).back(),.1f,"refused compressor never substitutes a passthrough for existing chain");
    }
    Json lane={{"id","lane"},{"kind",2},{"bypassed",false},{"children",Json::array({compressor})}};
    Json split={{"id","split"},{"kind",1},{"bypassed",true},{"children",Json::array({lane})}};
    check(submit(e.h,Json::array({gain,split,nam}),42)==NAMPLIVI_ERROR,"inherited bypass cannot admit absent compressor");
    check(parameterPoll(e.h).planBuilds==before.planBuilds && parameterPoll(e.h).publishedSequence==before.publishedSequence,"nested refusal preserves publication");
    const auto update=Json::array({Json{{"id","gain"},{"parameters",{{"compressor.threshold.db",-18}}}},Json{{"id","one"},{"parameters",Json::object()}}});
    check(::parameters(e.h,update,42)==NAMPLIVI_ERROR && parameterPoll(e.h).publishedSequence==before.publishedSequence,"compressor keys on real gain refused atomically");
    check(::poll(e.h).rtAllocations==0,"existing musical witness retains allocation guard");
    ok(namplivi_stop(e.h));check(::poll(e.h).running==0,"Stop completes after refused compressor with no more render callbacks");
    if(namplivi_features() & NAMPLIVI_FEATURE_DELAY) {
        ok(namplivi_offline(e.h,48000,128));
        Json delay={{"id","actual-delay"},{"kind",0},{"processor",2},{"bypassed",false},
            {"parameters",{{"delay.time.ms",1},{"delay.feedback.percent",0},{"delay.mix.percent",100}}}};
        load(e.h,Json::array({delay}),43);ok(namplivi_mute(e.h,0));render(e.h,std::vector<float>(1024,0));
        check(submit(e.h,Json::array({delay,compressor}),43)==NAMPLIVI_ERROR,"real delay plan survives unsupported compressor request");
        ok(namplivi_mute(e.h,0));render(e.h,std::vector<float>(1024,0));
        std::vector<float> impulse(512,0);impulse[0]=.25f;const auto response=render(e.h,impulse);
        for(size_t i=0;i<response.size();++i)near(response[i],i==176?.25f:0,"prior actual delay exact 48-frame echo plus 128-frame adapter");
    }
    if(namplivi_features() & NAMPLIVI_FEATURE_REVERB) {
        Handle control;
        ok(namplivi_offline(e.h,48000,128));ok(namplivi_offline(control.h,48000,128));
        Json reverb={{"id","actual-reverb"},{"kind",0},{"processor",3},{"bypassed",false},
            {"parameters",{{"reverb.decay.percent",0},{"reverb.damping.percent",50},{"reverb.mix.percent",100}}}};
        load(e.h,Json::array({reverb}),44);load(control.h,Json::array({reverb}),44);
        ok(namplivi_mute(e.h,0));ok(namplivi_mute(control.h,0));
        const std::vector<float> excitation(4096,.005f);
        check(render(e.h,excitation)==render(control.h,excitation),"two real Reverb witnesses reach the same state");
        const auto prior=parameterPoll(e.h);
        check(submit(e.h,Json::array({reverb,compressor}),44)==NAMPLIVI_ERROR,"real Reverb retained on unsupported compressor plan");
        check(parameterPoll(e.h).planBuilds==prior.planBuilds && parameterPoll(e.h).publishedSequence==prior.publishedSequence,
            "Reverb witness unchanged publication on refusal");
        ok(namplivi_mute(e.h,0));const auto tail=render(e.h,std::vector<float>(2048,0));
        check(tail==render(control.h,std::vector<float>(2048,0)),"actual Reverb tail bit-identical after compressor refusal");
        check(std::any_of(tail.begin(),tail.end(),[](float value){return std::abs(value)>1e-10f;}),"preserved Reverb tail is nonzero");
    }
    std::cout<<"PASS unavailable compressor: no production capability or DSP substituted; prior NAM/Gain/Delay/Reverb retained\n";
}
}
void compressorContractTests(const Json& manifest) {compressorcontracttest::admission();compressorcontracttest::absent(manifest);}
