#include "api.h"
#include "rt/seqlock.h"
#include "block_size.h"
#include <json.hpp>
#include <algorithm>
#include <array>
#include <atomic>
#include <chrono>
#include <condition_variable>
#include <cmath>
#include <filesystem>
#include <fstream>
#include <functional>
#include <future>
#include <iomanip>
#include <iostream>
#include <mutex>
#include <thread>
#include <vector>
#include <stdexcept>
#include <limits>
#include <cstring>
#include <climits>
#include <complex>
#include "tests/float_csr.h"
using Json=nlohmann::json;
void check(bool ok,const char* message) { if(!ok) throw std::runtime_error(message); }
std::string lastError() { uint32_t n=0;namplivi_error(nullptr,0,&n);std::string s(n,'\0');namplivi_error(s.data(),n,&n);return s; }
Json lastReason() {
    uint32_t n=0;namplivi_error_reason(nullptr,0,&n);std::string s(n,'\0');namplivi_error_reason(s.data(),n,&n);
    s.resize(n ? n-1 : 0);return Json::parse(s);
}
void ok(int status) { if(status!=NAMPLIVI_OK) throw std::runtime_error(lastError()); }
struct Handle { uint64_t h=0;Handle(){ok(namplivi_create(&h));}~Handle(){namplivi_destroy(h);} };

std::string utf8(const std::filesystem::path& path) {
    auto bytes=path.u8string();return {reinterpret_cast<const char*>(bytes.data()),bytes.size()};
}
std::filesystem::path fromUtf8(const std::string& text) {
    return std::filesystem::path(std::u8string(reinterpret_cast<const char8_t*>(text.data()),text.size()));
}
std::filesystem::path repository() { return std::filesystem::path(__FILE__).parent_path().parent_path().parent_path(); }
Json fixtures() {
    std::ifstream file(repository()/"fixtures/models/manifest.json");
    check(bool(file),"fixture manifest missing: run scripts/generate_model_fixtures.py");
    return Json::parse(file);
}
Json asset(const Json& manifest,const char* name) {
    auto value=manifest.at(name);
    value["path"]=utf8(repository()/fromUtf8(value.at("path").get<std::string>()));
    return value;
}
Json node(Json model,const std::string& id="one") { return Json{{"id",id},{"kind",0},{"bypassed",false},{"model",model}}; }
int submit(uint64_t handle,const Json& plan,uint64_t revision) {
    const auto text=plan.dump();return namplivi_plan(handle,text.data(),static_cast<uint32_t>(text.size()),revision);
}
void load(uint64_t handle,const Json& plan,uint64_t revision) { ok(namplivi_cancel(handle,revision));ok(submit(handle,plan,revision)); }
NampliviTelemetry poll(uint64_t handle) { NampliviTelemetry value{};ok(namplivi_poll(handle,&value,sizeof(value)));return value; }
std::vector<float> render(uint64_t handle,const std::vector<float>& input,const std::vector<int>& chunks={8192}) {
    std::vector<float> output(input.size());size_t offset=0,index=0;
    while(offset<input.size()) {
        const auto frames=std::min(input.size()-offset,static_cast<size_t>(chunks[index++%chunks.size()]));
        ok(namplivi_process(handle,input.data()+offset,output.data()+offset,static_cast<uint32_t>(frames)));offset+=frames;
    }
    return output;
}
void near(float actual,float expected,const char* label) {
    if(std::abs(actual-expected)>2e-6f) throw std::runtime_error(std::string(label)+": actual="+std::to_string(actual)+" expected="+std::to_string(expected));
}

void contractTests(const Json& manifest) {
    std::cout<<"TEST strict ABI, intact rejected buffers and thread-local UTF-8 errors\n";
    Handle e;
    NampliviTelemetry original{};std::memset(&original,0xa5,sizeof(original));auto snapshot=original;
    check(namplivi_poll(e.h,&snapshot,sizeof(snapshot)-1)==NAMPLIVI_ERROR,"wrong telemetry size");
    check(std::memcmp(&snapshot,&original,sizeof(snapshot))==0,"rejected telemetry unchanged");
    check(namplivi_poll(e.h,nullptr,sizeof(snapshot))==NAMPLIVI_ERROR,"null telemetry");
    check(namplivi_mute(e.h,2)==NAMPLIVI_ERROR,"invalid mute flag");
    uint32_t needed=0;check(namplivi_error(nullptr,0,&needed)==NAMPLIVI_BUFFER && needed>1,"error size includes NUL");
    std::vector<char> tooSmall(needed,'!');uint32_t again=0;
    check(namplivi_error(tooSmall.data(),needed-1,&again)==NAMPLIVI_BUFFER && again==needed,"error small capacity");
    check(std::all_of(tooSmall.begin(),tooSmall.end(),[](char c){return c=='!';}),"undersized error untouched");
    check(namplivi_error(nullptr,1,&again)==NAMPLIVI_ERROR,"error null inconsistent capacity");
    check(namplivi_error(tooSmall.data(),needed,nullptr)==NAMPLIVI_ERROR,"error null needed");
    const auto ownError=lastError();
    check(ownError==std::string("Invalid mute state.")+'\0',"diagnostic in English");
    std::thread other([]{namplivi_destroy(0);});other.join();check(lastError()==ownError,"errors per thread");
    check(namplivi_error(tooSmall.data(),needed,&again)==NAMPLIVI_OK && tooSmall.back()=='\0',"exact error capacity");
    for(double rate:{0.0,7999.0,192001.0,std::numeric_limits<double>::infinity(),std::numeric_limits<double>::quiet_NaN()})
        check(namplivi_offline(e.h,rate,160)==NAMPLIVI_ERROR,"invalid sample rate");
    for(uint32_t block:{0u,31u,257u,std::numeric_limits<uint32_t>::max()})
        check(namplivi_offline(e.h,48000,block)==NAMPLIVI_ERROR,"invalid block size");
    ok(namplivi_offline(e.h,48000,160));
    std::array<float,8193> in{},out{};out.fill(.731f);
    for(uint32_t frames:{0u,8193u,std::numeric_limits<uint32_t>::max()})
        check(namplivi_process(e.h,in.data(),out.data(),frames)==NAMPLIVI_ERROR,"invalid process frames");
    check(namplivi_process(e.h,nullptr,out.data(),1)==NAMPLIVI_ERROR,"null process input");
    check(namplivi_process(e.h,in.data(),nullptr,1)==NAMPLIVI_ERROR,"null process output");
    check(namplivi_process(0,in.data(),out.data(),1)==NAMPLIVI_ERROR,"invalid process handle");
    check(std::all_of(out.begin(),out.end(),[](float value){return value==.731f;}),"all rejected output buffers unchanged");
    ok(namplivi_cancel(e.h,1));
    check(namplivi_plan(e.h,nullptr,2,1)==NAMPLIVI_ERROR,"null JSON");
    check(namplivi_plan(e.h,"[]",0,1)==NAMPLIVI_ERROR,"zero JSON length");
    check(namplivi_plan(e.h,"[]",1024*1024+1,1)==NAMPLIVI_ERROR,"JSON length bounded before read");
    check(namplivi_plan(e.h,"[",1,1)==NAMPLIVI_ERROR,"malformed JSON");
    check(namplivi_plan(e.h,"[]trailing",10,1)==NAMPLIVI_ERROR,"no JSON trailing content");
    check(namplivi_plan(e.h,"[]trailing",2,1)==NAMPLIVI_OK,"JSON explicit length honored");
    std::string deep(70,'[');deep+=std::string(70,']');
    check(namplivi_plan(e.h,deep.data(),static_cast<uint32_t>(deep.size()),1)==NAMPLIVI_ERROR,"JSON depth bounded");
    auto half=asset(manifest,"half-scale");
    for(const std::string scalar:{std::string("é"),std::string("€"),std::string("😀")}) {
        auto missing=half;std::string path=half.at("path").get<std::string>()+".missing-";
        for(int i=0;i<2500;++i)path+=scalar;
        missing["path"]=path;
        check(submit(e.h,Json::array({node(missing)}),1)==NAMPLIVI_ERROR,"long accented missing NAM refused");
        const auto message=lastError();
        check(message.size()>4000 && message.size()<=4096 && message.back()=='\0',"long error bounded and terminated");
        check(message.starts_with("NAM model not found: "),"long diagnostic uses missing path error");
        const auto encoded=Json(message).dump(); // strict writer throws on invalid UTF-8
        check(!encoded.empty(),"long error truncation preserves complete UTF-8 code points");
        const auto reason=lastReason();
        check(reason.at("text")=="NAM model not found: {0}","long reason keeps its sentence");
        const auto value=reason.at("values").at(0).get<std::string>();
        check(value.size()>3000 && path.starts_with(value),"long variable part truncated to complete UTF-8 code points");
    }
    std::cout<<"TEST a refusal gives its English reason and its variable part apart\n";
    {
        auto missing=half;const auto path=half.at("path").get<std::string>()+".missing-é";missing["path"]=path;
        check(submit(e.h,Json::array({node(missing)}),1)==NAMPLIVI_ERROR,"missing NAM refused");
        check(lastError()=="NAM model not found: "+path+'\0',"the reason filled, in English");
        check(lastReason()==Json{{"text","NAM model not found: {0}"},{"values",Json::array({path})}},"the reason and its path apart");
        check(namplivi_mute(e.h,2)==NAMPLIVI_ERROR,"invalid mute flag again");
        check(lastReason()==Json{{"text","Invalid mute state."},{"values",Json::array()}},"a reason without a variable part");
    }
    auto valid=Json::array({node(half)});
    load(e.h,valid,2);ok(namplivi_mute(e.h,0));
    auto rejected=[&](Json bad,const char* label) {
        ok(namplivi_cancel(e.h,3));check(submit(e.h,bad,3)==NAMPLIVI_ERROR,label);
        auto info=poll(e.h);check(info.muted,"failed plan must mute the output");
        ok(namplivi_mute(e.h,0));auto output=render(e.h,std::vector<float>(1024,.2f));near(output.back(),.1f,"failed plan keeps previous model");
        check(poll(e.h).appliedRevision==2,"failed plan must not apply revision");
    };
    auto duplicate=valid;duplicate.push_back(valid[0]);rejected(duplicate,"duplicate IDs refused");
    auto split=valid;split[0]["kind"]=1;rejected(split,"split refused");
    auto noModel=valid;noModel[0]["model"]=nullptr;rejected(noModel,"active model required");
    auto many=Json::array();for(int i=0;i<33;++i) {auto n=node(nullptr,std::to_string(i));n["bypassed"]=true;many.push_back(n);}rejected(many,"33 blocks refused");
    many.erase(many.end()-1);load(e.h,many,4);ok(namplivi_mute(e.h,0));near(render(e.h,std::vector<float>(1024,.2f)).back(),.2f,"32 bypassed absent models accepted");
    ok(namplivi_stop(e.h));out.fill(.731f);check(namplivi_process(e.h,in.data(),out.data(),1)==NAMPLIVI_ERROR && out[0]==.731f,"stopped processing refused untouched");
    check(submit(e.h,valid,4)==NAMPLIVI_ERROR,"plan before configure refused");
}

void modelTests(const Json& manifest) {
    std::cout<<"TEST Linear gains, serial order, FIR, irregular frames and allocation guard\n";
    auto half=asset(manifest,"half-scale"),bias=asset(manifest,"bias");
    Handle e;
    for(int block:{32,48,64,96,97,128,160,256}) {
        ok(namplivi_offline(e.h,48000,block));load(e.h,Json::array({node(half)}),10);ok(namplivi_mute(e.h,0));
        std::vector<float> signal(20000);for(size_t i=0;i<signal.size();++i)signal[i]=.2f*std::sin(i*.023);
        auto output=render(e.h,signal,{1,7,97,257,8192,13});
        for(size_t i=block+300;i<signal.size();++i)near(output[i],signal[i-block]*.5f,"half model exact adapter delay");
        const auto telemetry=poll(e.h);check(telemetry.faults==0 && telemetry.rtAllocations==0,"Linear finite allocation-free rendering");
        check(telemetry.adapterLatency==block && telemetry.blockFrames==block,"exact block telemetry");
        load(e.h,Json::array({node(half),node(half,"two")}),11);
        output=render(e.h,signal,{97,33,205});for(size_t i=block+300;i<signal.size();++i)near(output[i],signal[i-block]*.25f,"two half models quarter amplitude");
    }
    ok(namplivi_offline(e.h,48000,160));
    load(e.h,Json::array({node(half),node(bias,"two")}),20);ok(namplivi_mute(e.h,0));
    near(render(e.h,std::vector<float>(1024,.2f)).back(),.15f,"gain then bias");
    load(e.h,Json::array({node(bias),node(half,"two")}),21);
    near(render(e.h,std::vector<float>(1024,.2f)).back(),.125f,"bias then gain proves serial order");
    load(e.h,Json::array({node(asset(manifest,"fir"))}),22);
    render(e.h,std::vector<float>(1600,0));std::vector<float> impulse(1024,0);impulse[0]=.5f;
    auto response=render(e.h,impulse,{97,31,205});
    for(size_t i=0;i<response.size();++i)near(response[i],i==160 ? .25f : i==161 ? -.125f : i==162 ? .0625f : 0,"FIR impulse order and adapter delay");
    auto bypass=node(half);bypass["bypassed"]=true;load(e.h,Json::array({bypass}),23);
    near(render(e.h,std::vector<float>(1024,.2f)).back(),.2f,"bypass is dry");
    check(poll(e.h).rtAllocations==0,"all deterministic render paths allocation free");
    std::cout<<"TEST frequency/hash consent, changed or missing files, mono restriction\n";
    auto rejectAsset=[&](Json model,const char* reason){ok(namplivi_cancel(e.h,30));check(submit(e.h,Json::array({node(model)}),30)==NAMPLIVI_ERROR,reason);};
    rejectAsset(asset(manifest,"44100"),"known incompatible frequency");
    rejectAsset(asset(manifest,"rate-zero"),"zero model frequency");
    rejectAsset(asset(manifest,"rate-negative"),"negative model frequency");
    rejectAsset(asset(manifest,"stereo"),"stereo model refused");
    rejectAsset(asset(manifest,"slimmable_wavenet"),"slimmable refused");
    rejectAsset(asset(manifest,"allocating-convnet"),"recurring allocating model refused after preparation");
    check(lastError().find("Allocations or releases")!=std::string::npos,"ConvNet refused specifically by allocation probe");
    auto unknown=asset(manifest,"unknown-rate");rejectAsset(unknown,"unknown frequency without consent");
    unknown["assumedSampleRate"]=44100;rejectAsset(unknown,"unknown rate consent must match exactly");
    unknown["assumedSampleRate"]=48000;load(e.h,Json::array({node(unknown)}),31);ok(namplivi_mute(e.h,0));
    near(render(e.h,std::vector<float>(1024,.2f)).back(),.1f,"explicit unknown rate consent accepted");
    auto changed=asset(manifest,"modified");changed["sha256"]=half["sha256"];changed["assumedSampleRate"]=48000;
    rejectAsset(changed,"modified bytes invalidate hash and consent");
    auto missing=half;missing["path"]=half["path"].get<std::string>()+".absent";rejectAsset(missing,"missing file refused");
    // The chain runs at 48 kHz whatever the device's rate: consent and refusal follow the chain.
    ok(namplivi_offline(e.h,44100,97));load(e.h,Json::array({node(unknown)}),32);
    rejectAsset(asset(manifest,"44100"),"known 44100 model refused on a 44100 device");
    ok(namplivi_offline(e.h,48000,160));
    std::cout<<"TEST authentic dependency WaveNet under allocation guard\n";
    load(e.h,Json::array({node(asset(manifest,"wavenet"))}),40);ok(namplivi_mute(e.h,0));
    std::vector<float> tone(48000);for(size_t i=0;i<tone.size();++i)tone[i]=.1f*std::sin(i*.031);
    auto wet=render(e.h,tone,{1,97,8192,257,13});
    check(std::all_of(wet.begin(),wet.end(),[](float f){return std::isfinite(f);}),"WaveNet finite");
    check(std::any_of(wet.begin()+500,wet.end(),[](float f){return std::abs(f)>1e-7f;}),"WaveNet output nonzero");
    check(poll(e.h).rtAllocations==0 && poll(e.h).faults==0,"WaveNet allocation/fault counters");
    std::cout<<"TEST non-finite input cut and floating-point environment restoration\n";
    load(e.h,Json::array(),41);ok(namplivi_mute(e.h,0));
    render(e.h,std::vector<float>(1024,.2f));
    const auto mxcsr=_mm_getcsr();const auto alternate=(mxcsr & ~(0x8040u | 0x3fu)) | 0x6000u;
    _mm_setcsr(alternate);auto finite=render(e.h,std::vector<float>(256,.2f));const auto restored=_mm_getcsr();_mm_setcsr(mxcsr);
    check(restored==alternate,"render restores caller MXCSR exactly");
    for(float invalid:{std::numeric_limits<float>::quiet_NaN(),std::numeric_limits<float>::infinity(),-std::numeric_limits<float>::infinity()}) {
        const auto prior=poll(e.h).faults;ok(namplivi_mute(e.h,0));
        std::vector<float> bad(256,.2f);bad[0]=invalid;auto cut=render(e.h,bad);
        check(std::all_of(cut.begin(),cut.end(),[](float f){return f==0;}),"nonfinite input immediately cuts output");
        auto t=poll(e.h);check(t.muted && t.faults==prior+1,"nonfinite input persistent mute and exact fault");
    }
}

void lifetimeTests(const Json& manifest) {
    std::cout<<"TEST cancellation, stop and destroy with loader in flight\n";
    auto oldModel=asset(manifest,"my_model");oldModel["assumedSampleRate"]=48000;
    Json heavy=Json::array();for(int i=0;i<32;++i)heavy.push_back(node(oldModel,std::to_string(i)));
    for(int action=0;action<3;++action) {
        Handle e;ok(namplivi_offline(e.h,48000,160));ok(namplivi_cancel(e.h,100));
        std::atomic<bool> entered=false,finished=false;int status=NAMPLIVI_BUSY;
        std::thread loader([&]{entered=true;status=submit(e.h,heavy,100);finished=true;});
        while(!entered)std::this_thread::yield();
        std::this_thread::sleep_for(std::chrono::milliseconds(10));
        const bool observedInFlight=!finished.load();
        if(action==0)ok(namplivi_cancel(e.h,101));else if(action==1)ok(namplivi_stop(e.h));else ok(namplivi_destroy(e.h));
        loader.join();check(observedInFlight,"heavy load must be in flight for cancellation test");
        check(status==NAMPLIVI_CANCELLED,"in-flight load cancelled without publication");
        if(action==2)check(namplivi_mute(e.h,0)==NAMPLIVI_ERROR,"destroyed in-flight handle stays invalid");
        else {
            auto t=poll(e.h);check(t.appliedRevision!=100,"cancelled result never published");
            if(action==1)check(t.muted && !t.running,"stop after loader leaves muted stopped");
            else {load(e.h,Json::array(),101);ok(namplivi_mute(e.h,0));near(render(e.h,std::vector<float>(1024,.2f)).back(),.2f,"new revision works after cancellation");}
        }
    }
}

void preflightTests(const Json& manifest) {
    std::cout<<"TEST malformed NAM rejected by structural preflight with matching SHA256\n";
    Handle e;ok(namplivi_offline(e.h,48000,160));
    unsigned rejected=0;
    for(auto item=manifest.begin();item!=manifest.end();++item) {
        if(!item.value().contains("rejection"))continue;
        ok(namplivi_cancel(e.h,200));const auto model=asset(manifest,item.key().c_str());
        const auto status=submit(e.h,Json::array({node(model)}),200);
        const auto error=lastError();const auto expected=item.value().at("rejection").get<std::string>();
        if(status!=NAMPLIVI_ERROR || error.find(expected)==std::string::npos)
            throw std::runtime_error(item.key()+": expected structural rejection '"+expected+"', status="+std::to_string(status)+" error="+error);
        check(poll(e.h).muted,"invalid NAM leaves output muted");++rejected;
    }
    check(rejected>=22,"expected adversarial fixture coverage");
    auto upper=asset(manifest,"half-scale");auto hash=upper["sha256"].get<std::string>();
    for(char& c:hash)if(c>='a' && c<='f')c=static_cast<char>(c-'a'+'A');upper["sha256"]=hash;
    load(e.h,Json::array({node(upper)}),201);ok(namplivi_mute(e.h,0));
    near(render(e.h,std::vector<float>(1024,.2f)).back(),.1f,"uppercase SHA256 accepted for identical bytes");
    check(poll(e.h).faults==0,"valid model works after structural failures");
    std::cout<<"PREFLIGHT rejected="<<rejected<<" matching hashes; uppercase hash accepted\n";
}

void suspensionTests() {
    std::cout<<"TEST 5ms ordinary suspension/resume ramp, immediate emergency mute and non-RT collection\n";
    Handle e;ok(namplivi_offline(e.h,48000,160));load(e.h,Json::array(),300);ok(namplivi_mute(e.h,0));
    auto warm=render(e.h,std::vector<float>(1024,.2f));near(warm.back(),.2f,"ramp initial steady signal");
    float previous=.2f,maximumJump=0;
    auto continuous=[&](const std::vector<float>& samples,const char* label) {
        for(float value:samples) {
            const float jump=std::abs(value-previous);maximumJump=std::max(maximumJump,jump);
            check(jump<=.001f,label);previous=value;
        }
    };
    ok(namplivi_suspend(e.h,1));const auto down=render(e.h,std::vector<float>(480,.2f),{1,97,13});
    continuous(down,"ordinary suspension never jumps more than .001");
    check(down.front()>0 && down.front()<.2f,"ordinary suspension fades instead of hard mute");
    for(size_t i=240;i<down.size();++i)near(down[i],0,"suspension finishes within 5ms");
    check(poll(e.h).muted,"suspended state visible in telemetry");
    ok(namplivi_collect(e.h));ok(namplivi_collect(e.h));
    ok(namplivi_suspend(e.h,0));const auto up=render(e.h,std::vector<float>(480,.2f),{7,97,31});
    continuous(up,"ordinary resume never jumps more than .001");
    for(size_t i=240;i<up.size();++i)near(up[i],.2f,"resume finishes within 5ms");
    check(!poll(e.h).muted,"resumed state visible in telemetry");
    check(namplivi_suspend(e.h,2)==NAMPLIVI_ERROR,"invalid suspension flag refused");
    ok(namplivi_mute(e.h,1));auto silent=render(e.h,std::vector<float>(64,.2f));
    check(std::all_of(silent.begin(),silent.end(),[](float f){return f==0;}),"emergency mute is immediately zero");
    ok(namplivi_suspend(e.h,0));silent=render(e.h,std::vector<float>(64,.2f));
    check(std::all_of(silent.begin(),silent.end(),[](float f){return f==0;}),"ordinary resume cannot override emergency mute");
    previous=0;ok(namplivi_mute(e.h,0));continuous(render(e.h,std::vector<float>(480,.2f),{1,33,97}),"emergency release resumes with ramp");
    near(previous,.2f,"emergency release returns to steady signal");
    check(poll(e.h).rtAllocations==0 && poll(e.h).faults==0,"suspension/mute rendering allocation and fault counters");
    check(namplivi_collect(0)==NAMPLIVI_ERROR && namplivi_suspend(0,0)==NAMPLIVI_ERROR,"collector and suspension validate handles");
    ok(namplivi_stop(e.h));ok(namplivi_collect(e.h));
    std::cout<<"RAMP maximum adjacent delta="<<maximumJump<<" for constant .2, rate=48000\n";
}

void deviceTest(const char* configPath,const char* planPath) {
    // Explicit opt-in only. The physical bus stays muted throughout this test.
    // Callback progress validates actual device activity, not audible NAM output.
    std::ifstream configFile(fromUtf8(configPath)),planFile(fromUtf8(planPath));
    check(bool(configFile) && bool(planFile),"device config or plan file missing");
    const auto config=Json::parse(configFile),plan=Json::parse(planFile);
    const auto driver=config.at("driver").get<std::string>();
    const auto input=config.value("inputDevice",driver);
    std::cout<<"DEVICE driver="<<driver<<" input="<<input<<"\n";
    // The ASIO drivers installed, from the engine's own list.
    {
        Handle list;uint32_t needed=0;check(namplivi_asio_drivers(list.h,nullptr,0,&needed)==NAMPLIVI_BUFFER,lastError().c_str());
        std::string text(needed,'\0');ok(namplivi_asio_drivers(list.h,text.data(),needed,&needed));text.resize(needed-1);
        const auto drivers=Json::parse(text).at("drivers");
        for(const auto& name:{driver,input})if(std::none_of(drivers.begin(),drivers.end(),[&](const Json& d){return d.at("name")==name;})) {
            std::cout<<"SKIP device test: no device named "<<name<<" on this machine\n";return;
        }
    }
    const auto text=config.dump();Handle e;ok(namplivi_open(e.h,text.data(),static_cast<uint32_t>(text.size())));
    load(e.h,plan,500);const auto initial=poll(e.h);
    const auto deadline=std::chrono::steady_clock::now()+std::chrono::seconds(5);
    NampliviTelemetry final=initial;unsigned samples=0,busy=0;
    while(std::chrono::steady_clock::now()<deadline) {
        NampliviTelemetry value{};const auto status=namplivi_poll(e.h,&value,sizeof(value));
        if(status==NAMPLIVI_BUSY)++busy;
        else {ok(status);final=value;++samples;check(value.running && value.muted,"device remains running and silent");}
        std::this_thread::sleep_for(std::chrono::milliseconds(50));
    }
    std::cout<<"DEVICE seconds=5 samples="<<samples<<" busy="<<busy<<" callbacks="<<final.callbacks
             <<" rendered="<<final.renderedBlocks<<" revision="<<final.appliedRevision
             <<" rate="<<final.sampleRate<<" effectiveFrames="<<final.effectiveFrames<<" blockFrames="<<final.blockFrames
             <<" inputLatency="<<final.inputLatency<<" outputLatency="<<final.outputLatency<<" adapterLatency="<<final.adapterLatency
             <<" cpuLast="<<final.cpuLast*100<<"% cpuMax="<<final.cpuMax*100<<"% overloads="<<final.overloads
             <<" faults="<<final.faults<<" allocations="<<final.rtAllocations<<" muted="<<final.muted<<"\n";
    ok(namplivi_stop(e.h));const auto stopped=poll(e.h);
    check(samples>0 && final.callbacks>initial.callbacks && final.renderedBlocks>initial.renderedBlocks,"actual device callbacks progress");
    check(final.appliedRevision==500,"device published plan applied");
    check(final.faults==0 && final.rtAllocations==0,"device callback fault/allocation counters");
    check(!stopped.running && stopped.muted,"device stopped and muted");
    std::cout<<"PASS output-only device callbacks, silent publication and stop; no audible validation\n";
}
#include "gain_tests.h"
#include "processing_contract_tests.h"
#include "parallel_tests.h"
#include "ir_contract_tests.h"
#include "nam_output_tests.h"
#include "container_tests.h"
#include "nam_meter_tests.h"
#include "delay_contract_tests.h"
#include "reverb_contract_tests.h"
#include "compressor_contract_tests.h"
#include "effect_mix_level_tests.h"
#include "reverb_types_tests.h"
#include "noise_gate_tests.h"
#include "pedal_compressor_tests.h"
#include "boost_tests.h"
#include "resampling_tests.h"
#include "device_event_tests.h"
#include "drift_tests.h"
#include "delay_stereo_tests.h"
#include "convolution_tests.h"
#include "room_level_tests.h"
// A configuration names an ASIO driver, or on macOS Core Audio devices, and the list reads each
// one. No device opens: the names are absent ones.
void driverTests() {
    std::cout<<"TEST ASIO capability, configuration and enumeration\n";
#if defined(__APPLE__)
    check((namplivi_features() & NAMPLIVI_FEATURE_COREAUDIO)!=0,"the engine compiles Core Audio and says so");
    check((namplivi_features() & NAMPLIVI_FEATURE_ASIO)==0,"the Mac's engine does not claim ASIO");
#else
    check((namplivi_features() & NAMPLIVI_FEATURE_ASIO)!=0,"the engine's DLL compiles ASIO and says so");
    check((namplivi_features() & NAMPLIVI_FEATURE_COREAUDIO)==0,"the Windows engine does not claim Core Audio");
#endif
    Handle e;
    const auto refused=[&](Json configuration) {
        const auto text=configuration.dump();
        check(namplivi_open(e.h,text.data(),static_cast<uint32_t>(text.size()))==NAMPLIVI_ERROR,"absent device refused");
        return std::string(lastError().c_str()); // Without the terminating NUL.
    };
    const Json absent{{"driver","Namplivi: no such device"},{"sampleRate",48000},
        {"requestedFrames",128},{"inputChannel",0},{"outputLeft",0},{"outputRight",1}};
#ifdef __APPLE__
    // The Mac's word is "device": no text of the engine there says ASIO or driver.
    const std::string missing="Audio device missing.";
#else
    const std::string missing="ASIO driver missing.";
#endif
    {const auto said=refused(absent);check(said==missing,("the configuration names a device of the system: "+said).c_str());}
    // Each driver loads without the control lock: another thread takes it meanwhile.
    // A taker that waits is kept until the list ends, never waited for while the lock may be held.
    struct Listing { uint64_t handle;bool free=true;std::vector<std::future<int32_t>> takers; } listing{e.h};
    ok(namplivi_test_listing(e.h,[](void* context) {
        auto& listing=*static_cast<Listing*>(context);
        listing.takers.push_back(std::async(std::launch::async,[h=listing.handle] {NampliviRateInfo rate{};return namplivi_rate_info(h,&rate,sizeof(rate));}));
        listing.free=listing.free && listing.takers.back().wait_for(std::chrono::seconds(2))==std::future_status::ready;
    },&listing));
    uint32_t needed=0;const auto sized=namplivi_asio_drivers(e.h,nullptr,0,&needed);check(sized==NAMPLIVI_BUFFER,lastError().c_str());
    ok(namplivi_test_listing(e.h,nullptr,nullptr));
    std::cout<<"LISTING loads="<<listing.takers.size()<<"\n";
    check(listing.free,"the control lock is free while a driver loads");
    std::string text(needed,'\0');ok(namplivi_asio_drivers(e.h,text.data(),needed,&needed));text.resize(needed-1);
    const auto list=Json::parse(text);
    check(list.size()==1,"the list holds the ASIO drivers alone");
    const auto drivers=list.at("drivers");
    check(drivers.is_array(),"ASIO list");
    if(drivers.empty()) { std::cout<<"SKIP ASIO enumeration: no ASIO driver installed on this machine\n";return; }
    // An input device apart from the output one: refused by ASIO, which opens a driver's inputs and
    // outputs together; on macOS, an input device absent is a device missing.
    auto apart=absent;apart["driver"]=drivers.at(0).at("name");apart["inputDevice"]="Namplivi: no such input";
#ifdef __APPLE__
    check(refused(apart)==missing,"an absent input device is a device missing");
    bool recordsOnly=false;
#else
    check(refused(apart)=="An ASIO driver is its own input.","an ASIO driver opens no other input");
#endif
    for(const auto& driver:drivers) {
        const auto name=driver.at("name").get<std::string>(),failure=driver.at("error").get<std::string>();
        check(!name.empty(),"an ASIO driver has a name");
#ifdef __APPLE__
        check(name.rfind("_JucePrivateAggregateDevice_",0)!=0,"JUCE's private aggregate is no device of the list");
        // A device that only records is listed for its inputs, read without opening it: a device
        // created with an input asks the user for the microphone, and this list asks nothing.
        if(failure.empty() && driver.at("outputs").empty()) {
            check(!driver.at("inputs").empty(),"a device that only records lists its inputs");
            recordsOnly=true;continue;
        }
#endif
        std::cout<<"ASIO driver="<<name<<" inputs="<<driver.at("inputs").size()<<" outputs="<<driver.at("outputs").size()
                 <<" rates="<<driver.at("sampleRates").dump()<<" sizes="<<driver.at("bufferSizes").size()
                 <<" currentRate="<<driver.at("currentRate")<<" preferred="<<driver.at("preferredFrames")<<" error="<<failure<<"\n";
        if(!failure.empty())continue;
        check(!driver.at("outputs").empty() && !driver.at("sampleRates").empty() && !driver.at("bufferSizes").empty(),"a loaded driver's lists");
        check(driver.at("currentRate").get<double>()>0 && driver.at("preferredFrames").get<int>()>0,"a loaded driver's own settings");
    }
#ifdef __APPLE__
    std::cout<<"LISTING a device that only records: "<<(recordsOnly ? "listed" : "none on this machine")<<"\n";
#endif
}
// Two handles list the ASIO drivers at once, on two threads, each load starting with the other's:
// each list is the one a handle makes alone. A driver may keep state for the whole process, and
// JUCE keeps its ASIO devices in one table for it.
void concurrentListingTests() {
    std::cout<<"TEST two handles list the ASIO drivers at once\n";
    const auto list=[](uint64_t h) {
        std::string text(1<<20,'\0');uint32_t needed=0;
        const auto status=namplivi_asio_drivers(h,text.data(),static_cast<uint32_t>(text.size()),&needed);
        if(status!=NAMPLIVI_OK)return std::string("status ")+std::to_string(status);
        text.resize(needed-1);return text;
    };
    Handle alone;
    const auto reference=list(alone.h);
    const auto drivers=Json::parse(reference).at("drivers");
    if(drivers.empty()) { std::cout<<"SKIP concurrent listing: no ASIO driver installed on this machine\n";return; }
    // Each handle waits for the other before each load, a little while at most: a load the other
    // keeps waiting is not waited for any longer.
    struct Meeting { std::mutex m;std::condition_variable met;int arrived=0; } meeting;
    const auto meet=[](void* context) {
        auto& meeting=*static_cast<Meeting*>(context);
        std::unique_lock lock(meeting.m);
        const int pair=meeting.arrived++/2;
        meeting.met.notify_all();
        meeting.met.wait_for(lock,std::chrono::seconds(2),[&] {return meeting.arrived>=2*(pair+1);});
    };
    Handle first,second;
    ok(namplivi_test_listing(first.h,meet,&meeting));ok(namplivi_test_listing(second.h,meet,&meeting));
    auto one=std::async(std::launch::async,[&] {return list(first.h);});
    auto other=std::async(std::launch::async,[&] {return list(second.h);});
    const auto firstList=one.get(),secondList=other.get();
    ok(namplivi_test_listing(first.h,nullptr,nullptr));ok(namplivi_test_listing(second.h,nullptr,nullptr));
    std::cout<<"CONCURRENT LISTING drivers="<<drivers.size()<<" meetings="<<meeting.arrived<<"\n";
    if(firstList!=reference)std::cout<<"FIRST "<<firstList<<"\nALONE "<<reference<<"\n";
    if(secondList!=reference)std::cout<<"SECOND "<<secondList<<"\nALONE "<<reference<<"\n";
    check(firstList==reference && secondList==reference,"two lists made at once are each the list made alone");
}
// The chain's block for a device's effective period: the period itself from 32 to 256 frames,
// otherwise 128. Offline renders take their block directly; this is the rule an open device gets.
void blockSizeTests() {
    std::cout<<"TEST the block follows the effective period from 32 to 256 frames, otherwise 128\n";
    const std::pair<int,int> cases[]{{1,128},{16,128},{31,128},{32,32},{48,48},{64,64},{96,96},{97,97},{128,128},
        {160,160},{256,256},{257,128},{441,128},{480,128},{960,128},{1024,128},{2048,128},{8192,128}};
    Handle e;
    for(const auto& [period,expected]:cases) {
        const int block=namplivi::blockFrames(period);
        std::cout<<"BLOCK period="<<period<<" block="<<block<<"\n";
        check(block==expected,"the block of a period");
        ok(namplivi_offline(e.h,48000,static_cast<uint32_t>(block)));
        const auto telemetry=poll(e.h);
        check(telemetry.blockFrames==static_cast<uint32_t>(expected) && telemetry.adapterLatency==static_cast<uint32_t>(expected),"the engine takes the block the rule gives");
    }
}
// Hosted as the plugin is: a delay synced to the tempo follows the host's, and its own without one.
void hostTempoTests() {
    // Where a click's echo lands, the host giving `tempo` (0: none).
    auto echo=[](double tempo) {
        Handle e;ok(namplivi_host_prepare(e.h,48000,128));
        NampliviHostAudio* audio=nullptr;ok(namplivi_host_audio(e.h,&audio));
        const Json plan=Json::array({Json{{"id","echo"},{"kind",0},{"processor",2},{"bypassed",false},
            {"parameters",{{"delay.sync",1},{"delay.division",8},{"delay.tempo.bpm",120},{"delay.feedback.percent",0},{"delay.mix.percent",100}}}}});
        load(e.h,plan,1);
        namplivi_host_tempo(audio,tempo);
        std::vector<float> in(512),left(512),right(512);
        // Silence until the plan plays, then a click.
        for(int i=0;i<40;++i)namplivi_host_render(audio,in.data(),nullptr,left.data(),right.data(),512);
        size_t at=0,found=0;float peak=0;
        for(int block=0;block<80;++block) {
            std::fill(in.begin(),in.end(),0.f);if(block==0)in[0]=.5f;
            namplivi_host_render(audio,in.data(),nullptr,left.data(),right.data(),512);
            for(size_t i=0;i<512;++i,++at)if(at>256 && std::abs(left[i])>peak){peak=std::abs(left[i]);found=at;}
        }
        check(peak>.2f,"the echo is heard");
        return found;
    };
    const auto own=echo(0),host=echo(60),again=echo(-1);
    // An eighth: 250 ms at the delay's own 120 BPM, 500 ms at the host's 60.
    check(own==again,"no tempo, or a negative one, is the delay's own");
    check(host>own && host-own>=11990 && host-own<=12010,"the host's 60 BPM doubles the eighth: 12000 frames later");
    std::cout<<"PASS host tempo: own "<<own<<", host "<<host<<"\n";
}
int main(int argc,char** argv) {
 try {
    check(namplivi_abi_version()==1,"ABI");check(namplivi_create(nullptr)==NAMPLIVI_ERROR,"null create");
    check(namplivi_allocation_selftest()==NAMPLIVI_OK,"Allocation hooks selftest");
    if(argc>1 && std::string(argv[1])=="--device") {
        check(argc==4,"usage: engine_tests --device config.json plan.json");deviceTest(argv[2],argv[3]);return 0;
    }
    const auto manifest=fixtures();
    const std::string suite=argc==3 && std::string(argv[1])=="--suite" ? argv[2] : "";
    check(suite.empty() || suite=="contracts" || suite=="models" || suite=="container" || suite=="lifetime" || suite=="preflight" || suite=="suspension" || suite=="gain" || suite=="parallel" || suite=="nam-output" || suite=="nam-meter" || suite=="delay-contract" || suite=="reverb-contract" || suite=="compressor-contract" || suite=="mix-level" || suite=="reverb-types" || suite=="noise-gate" || suite=="pedal-compressor" || suite=="boost" || suite=="resampling" || suite=="drivers" || suite=="block-size" || suite=="device-events" || suite=="drift" || suite=="driver-rate" || suite=="delay-stereo" || suite=="ir-length" || suite=="convolution" || suite=="room-level","unknown test suite");
    if(suite=="ir-length")irtest::longest(manifest);
    if(suite.empty() || suite=="drivers")driverTests();
    if(suite.empty() || suite=="drivers")concurrentListingTests();
    if(suite.empty() || suite=="block-size")blockSizeTests();
    if(suite.empty() || suite=="device-events")deviceEventTests();
    if(suite.empty() || suite=="drift") {driftControllerTests();sampleKindTests();separateOutputTests();wasapiListingTests();wasapiSeparateTests();}
    if(suite.empty() || suite=="driver-rate")driverRateTests();
    if(suite.empty() || suite=="resampling")resamplingTests(manifest);
    if(suite.empty() || suite=="compressor-contract")compressorContractTests(manifest);
    if(suite.empty() || suite=="reverb-contract")reverbContractTests(manifest);
    if(suite.empty() || suite=="mix-level")mixLevelTests();
    if(suite.empty() || suite=="reverb-types")reverbTypesTests(manifest);
    if(suite.empty() || suite=="noise-gate")noiseGateTests();
    if(suite.empty() || suite=="pedal-compressor")pedalCompressorTests();
    if(suite.empty() || suite=="boost")boostTests();
    if(suite.empty() || suite=="delay-contract")delayContractTests(manifest);
    if(suite.empty() || suite=="delay-stereo")delayStereoTests(manifest);
    if(suite.empty() || suite=="delay-stereo")hostTempoTests();
    if(suite.empty() || suite=="convolution")convolutionTests(manifest);
    if(suite.empty() || suite=="room-level")roomLevelTests();
    if(suite.empty() || suite=="nam-meter")namMeterTests(manifest);
    if(suite.empty() || suite=="container")containerTests(manifest);
    if(suite.empty() || suite=="nam-output")namOutputTests(manifest);
    if(suite.empty() || suite=="parallel") {parallelTests(manifest);parallelTransitionTests();parallelDelayTests();}
    if(suite.empty() || suite=="gain") { gainTests(manifest);scheduledGainTests(manifest);processingContractTests(manifest);toneContractTests(manifest);irContractTests(manifest); }
    if(suite.empty() || suite=="contracts")contractTests(manifest);
    if(suite.empty() || suite=="models")modelTests(manifest);
    if(suite.empty() || suite=="lifetime")lifetimeTests(manifest);
    if(suite.empty() || suite=="preflight")preflightTests(manifest);
    if(suite.empty() || suite=="suspension")suspensionTests();
    if(!suite.empty()){std::cout<<"PASS "<<suite<<"\n";return 0;}
    Handle e;ok(namplivi_offline(e.h,48000,160));
    std::array<float,8192> input{},output{};
    check(namplivi_process(e.h,input.data(),output.data(),8193)==NAMPLIVI_ERROR,"frame bound");
    check(namplivi_process(e.h,nullptr,output.data(),1)==NAMPLIVI_ERROR,"null input");
    check(namplivi_offline(e.h,48000,257)==NAMPLIVI_ERROR,"block bound");ok(namplivi_offline(e.h,48000,160));
    const std::string empty="[]";ok(namplivi_cancel(e.h,1));
    check(namplivi_plan(e.h,empty.data(),2,0)==NAMPLIVI_CANCELLED,"cancel stale");ok(namplivi_plan(e.h,empty.data(),2,1));ok(namplivi_mute(e.h,0));
    input.fill(0.2f);ok(namplivi_process(e.h,input.data(),output.data(),8192));
    for(int i=400;i<8192;++i) check(std::abs(output[i]-.2f)<1e-6f,"serial passthrough");
    NampliviTelemetry t{};ok(namplivi_poll(e.h,&t,sizeof(t)));check(t.blockFrames==160 && t.adapterLatency==160 && t.rtAllocations==0,"telemetry/adaptation");
    // Exact adapter delay after the startup ramp, irregular caller sizes.
    input.fill(0);ok(namplivi_process(e.h,input.data(),output.data(),8192));
    input[0]=.3f;ok(namplivi_process(e.h,input.data(),output.data(),97));check(output[0]==0,"no early impulse");
    input[0]=0;ok(namplivi_process(e.h,input.data(),output.data(),127));
    check(std::abs(output[63]-.3f)<1e-6f,"exact 160 frame adapter latency");
    input.fill(2);ok(namplivi_process(e.h,input.data(),output.data(),8192));
    check(std::abs(output[8191]-.944060876f)<1e-6f,"ceiling");
    ok(namplivi_mute(e.h,1));ok(namplivi_process(e.h,input.data(),output.data(),160));for(int i=0;i<160;++i)check(output[i]==0,"mute");
    // Payload coherence with a concurrent reader; failed reads preserve output.
    struct Pair { uint64_t n=0,inverse=~uint64_t(0); };
    nam::rt::Seqlock<Pair> seq;seq.store(Pair{});std::atomic<bool> done=false;std::atomic<int> failures=0;
    std::thread writer([&]{for(uint64_t i=1;i<=500000;++i)seq.store(Pair{i,~i});done=true;});
    Pair p{};while(!done) { auto before=p;if(seq.load(p,1)) {if(p.inverse!=~p.n)++failures;}else if(p.n!=before.n || p.inverse!=before.inverse)++failures; }
    writer.join();check(failures==0,"atomic snapshot coherence");Pair before=p;check(!seq.load(p,0) && p.n==before.n,"failed snapshot unchanged");
    if(argc>1) {
        std::ifstream source(fromUtf8(argv[1]));Json plan=Json::parse(source);std::string text=plan.dump();
        for(int b: {32,64,97,128,160,256}) {
            ok(namplivi_offline(e.h,48000,b));ok(namplivi_cancel(e.h,10));ok(namplivi_plan(e.h,text.data(),static_cast<uint32_t>(text.size()),10));ok(namplivi_mute(e.h,0));
            std::vector<double> cpu;cpu.reserve(3000);
            for(int i=0;i<3000;++i) { for(int k=0;k<b;++k)input[k]=.1f*std::sin((i*b+k)*.023);ok(namplivi_process(e.h,input.data(),output.data(),b));ok(namplivi_poll(e.h,&t,sizeof(t)));cpu.push_back(t.cpuLast); }
            std::sort(cpu.begin(),cpu.end());std::cout<<"NAM block="<<b<<" p99="<<cpu[2969]*100<<"% max="<<cpu.back()*100<<"% faults="<<t.faults<<" allocations="<<t.rtAllocations<<"\n";
            check(t.faults==0 && t.rtAllocations==0 && t.outputPeak>0,"NAM render finite and nonzero");
        }
    }
    ok(namplivi_stop(e.h));ok(namplivi_poll(e.h,&t,sizeof(t)));check(!t.running && t.muted,"stop");
    uint64_t stale=0;ok(namplivi_create(&stale));ok(namplivi_destroy(stale));check(namplivi_mute(stale,1)==NAMPLIVI_ERROR,"stale handle");
    std::cout<<"PASS engine ABI, bounds, cancellation, series, adaptation, ceiling, mute, telemetry concurrency and lifetime\n";return 0;
 } catch(const std::exception& ex) { std::cerr<<"FAIL "<<ex.what()<<"\n";return 1; }
}
