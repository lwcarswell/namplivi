#include "delay_contract.h"
#include "gain_node.h"
namespace delaycontracttest {
template<class F> void rejects(F action,const char* message) {bool rejected=false;try{action();}catch(const std::exception&){rejected=true;}check(rejected,message);}
struct WrongLatencyDouble final : namplivi::ProcessingNode {
    bool process(const namplivi::ProcessBlock&,const namplivi::NodeParameters&) noexcept override{return false;}
    uint32_t latencyFrames() const noexcept override{return 1;}
};
void admission() {
    std::cout<<"TEST delay contract, physical parameters and memory admission; GainNode factory TEST DOUBLE, no delay DSP\n";
    auto values=namplivi::delayDefaults();check(values[0]==400 && values[1]==25 && values[2]==25 && namplivi::validDelayParameters(values),"three exact delay defaults");
    values[namplivi::delayParameterSlot("delay.time.ms")]=1234.567;values[namplivi::delayParameterSlot("delay.feedback.percent")]=94.875;
    values[namplivi::delayParameterSlot("delay.mix.percent")]=37.125;
    check(values[0]==1234.567 && values[1]==94.875 && values[2]==37.125,"public IDs map to exact physical slots");
    for(const char* key:{"gain.db","nam.output.gain.db","lane.delay.ms","delay.unknown"})rejects([&]{namplivi::delayParameterSlot(key);},"foreign delay parameter rejected");
    for(uint32_t slot=0;slot<3;++slot)for(double bad:{-1.0,std::numeric_limits<double>::infinity(),std::numeric_limits<double>::quiet_NaN(),2001.0}) {
        auto invalid=values;invalid[slot]=bad;check(!namplivi::validDelayParameters(invalid),"delay physical boundary/nonfinite rejected");
    }
    auto budget=std::make_shared<namplivi::DelayMemoryBudget>();unsigned calls=0;
    auto gainTestDouble=[&](const namplivi::PrepareSpec& spec,const namplivi::NodeParameters& initial)->std::unique_ptr<namplivi::ProcessingNode> {
        ++calls;check(budget->used>=namplivi::DelayInstanceMemoryBytes,"reservation exists before factory");
        check(initial==values,"factory receives all physical targets unchanged");
        return std::make_unique<namplivi::GainNode>(spec,0); // Explicitly a gain, never a delay implementation.
    };
    for(uint32_t channels:{1u,2u})for(double rate:{8000.0,44100.0,48000.25,192000.0}) {
        auto prepared=namplivi::prepareDelay({rate,97,channels},values,budget,gainTestDouble);
        check(budget->used==namplivi::DelayInstanceMemoryBytes && prepared.processor->latencyFrames()==0,"admitted instance reservation and zero algorithmic latency");
        std::array<double,4> left{.25,-.5,0,1},right{-.75,.125,1,0};const auto oldLeft=left,oldRight=right;
        const double* input[]{left.data(),right.data()};double* output[]{left.data(),right.data()};namplivi::NodeParameters gainValues{};
        check(prepared.processor->process({input,output,channels,4},gainValues) && left==oldLeft && right==oldRight,
            "real GainNode test double preserves independent channels and in-place contract");
    }
    check(calls==8 && budget->used==0,"all admitted test double leases reclaimed outside processing");
    check(namplivi::delayLineBytes({192000,256,2})==9216032,"two lines of maximum time plus spread fit declared instance budget");
    for(const namplivi::PrepareSpec invalid:std::array<namplivi::PrepareSpec,5>{{{7999,128,1},{192001,128,1},{48000,31,1},{48000,257,1},{48000,128,3}}})
        rejects([&]{namplivi::prepareDelay(invalid,values,budget,gainTestDouble);},"bad preparation rejected before factory");
    check(calls==8 && budget->used==0,"invalid preparation never reserves or invokes factory");
    auto invalid=values;invalid[0]=0;rejects([&]{namplivi::prepareDelay({48000,128,1},invalid,budget,gainTestDouble);},"invalid initial delay rejected before factory");
    rejects([&]{namplivi::prepareDelay({48000,128,1},values,budget,[](auto&,auto&)->std::unique_ptr<namplivi::ProcessingNode>{throw std::bad_alloc();});},"factory allocation failure contained");
    rejects([&]{namplivi::prepareDelay({48000,128,1},values,budget,[](auto&,auto&)->std::unique_ptr<namplivi::ProcessingNode>{return nullptr;});},"null factory result rejected");
    rejects([&]{namplivi::prepareDelay({48000,128,1},values,budget,[](auto&,auto&){return std::make_unique<WrongLatencyDouble>();});},"nonzero algorithmic latency rejected");
    check(budget->used==0,"all rejected factory results release reservation");
    uint64_t planBytes=0;for(int i=0;i<32;++i)namplivi::admitDelayPlanMemory(planBytes);
    rejects([&]{namplivi::admitDelayPlanMemory(planBytes);},"per-plan admission rejects 33rd reservation");
    check(planBytes==namplivi::DelayMaximumPlanMemoryBytes,"failed plan admission leaves count intact");
    std::vector<std::shared_ptr<namplivi::DelayMemoryLease>> leases;
    for(int i=0;i<64;++i)leases.push_back(std::make_shared<namplivi::DelayMemoryLease>(budget));
    rejects([&]{auto overflow=std::make_shared<namplivi::DelayMemoryLease>(budget);},"live admission includes retained plans");
    auto retained=leases.back();leases.pop_back();check(budget->used==namplivi::DelayMaximumLiveMemoryBytes,"same runtime shared by plans is reserved once and retained");
    retained.reset();check(budget->used==63*namplivi::DelayInstanceMemoryBytes,"last owner releases one reservation");
    leases.clear();check(budget->used==0,"all delay reservations recovered without audio callbacks");
    std::cout<<"PASS delay contract: 8 real GainNode test doubles, 32 plan/64 live reservation bounds; no delay buffers or response measured\n";
}
void absent(const Json& manifest) {
    if(namplivi_features() & NAMPLIVI_FEATURE_DELAY) {std::cout<<"SKIP absent-delay branch: real DSP feature present\n";return;}
    std::cout<<"TEST absent delay capability refuses active/bypassed blocks and retains actual Gain/NAM\n";
    Handle e;ok(namplivi_offline(e.h,48000,128));Json gain={{"id","gain"},{"kind",0},{"processor",1},{"bypassed",false},{"model",nullptr}};
    const auto nam=node(asset(manifest,"half-scale"));load(e.h,Json::array({gain,nam}),42);ok(namplivi_mute(e.h,0));
    near(render(e.h,std::vector<float>(1024,.2f)).back(),.1f,"Gain and NAM witness before delay refusal");const auto before=parameterPoll(e.h);
    Json delay={{"id","echo"},{"kind",0},{"processor",2},{"bypassed",false},{"model",nullptr},
        {"parameters",{{"delay.time.ms",2000},{"delay.feedback.percent",95},{"delay.mix.percent",100}}}};
    for(bool bypass:{false,true}) {
        delay["bypassed"]=bypass;check(submit(e.h,Json::array({gain,delay,nam}),42)==NAMPLIVI_ERROR,"delay plan refused regardless of bypass");
        check(parameterPoll(e.h).planBuilds==before.planBuilds && parameterPoll(e.h).modelLoads==before.modelLoads
            && parameterPoll(e.h).publishedSequence==before.publishedSequence,"refusal publishes no new plan or parameters");
        ok(namplivi_mute(e.h,0));near(render(e.h,std::vector<float>(1024,.2f)).back(),.1f,"refused delay never substitutes a passthrough for existing chain");
    }
    const auto update=Json::array({Json{{"id","gain"},{"parameters",{{"delay.time.ms",400}}}},Json{{"id","one"},{"parameters",Json::object()}}});
    check(::parameters(e.h,update,42)==NAMPLIVI_ERROR && parameterPoll(e.h).publishedSequence==before.publishedSequence,"delay keys on real gain refused atomically");
    check(::poll(e.h).rtAllocations==0,"existing musical witness retains allocation guard");
    std::cout<<"PASS unavailable delay: no production capability or DSP substituted; prior NAM/Gain retained\n";
}
}
void delayContractTests(const Json& manifest) {delaycontracttest::admission();delaycontracttest::absent(manifest);}
