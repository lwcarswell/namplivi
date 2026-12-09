#include "lane_mixer.h"

Json aLane(const std::string& id,const Json& children,Json controls=Json::object()) {
    return {{"id",id},{"kind",2},{"bypassed",false},{"children",children},{"parameters",controls}};
}
Json aParallel(const Json& lanes,const std::string& id="parallel") {
    return {{"id",id},{"kind",1},{"bypassed",false},{"children",lanes}};
}
Json aGain(const std::string& id) {auto value=node(nullptr,id);value["processor"]=1;return value;}
Json aSnapshot(const Json& board) {
    Json result=Json::array();
    auto visit=[&](auto&& self,const Json& entries)->void {
        for(const auto& entry:entries) {
            result.push_back({{"id",entry["id"]},{"parameters",entry.value("parameters",Json::object())}});
            if(entry.contains("children"))self(self,entry["children"]);
        }
    };visit(visit,board);return result;
}
std::array<std::vector<float>,2> aStereo(uint64_t h,const std::vector<float>& input,int chunk=8192) {
    std::array<std::vector<float>,2> output{std::vector<float>(input.size()),std::vector<float>(input.size())};
    for(size_t offset=0;offset<input.size();) {
        const auto count=static_cast<uint32_t>(std::min(input.size()-offset,static_cast<size_t>(chunk)));
        ok(namplivi_process_stereo(h,input.data()+offset,output[0].data()+offset,output[1].data()+offset,count));offset+=count;
    }return output;
}
void aLaneMixerTests() {
    std::cout<<"TEST lane mixer fractional delay, latency compensation, transitions and limits\n";
    for(double rate:{8000,44100,48000,192000}) {
        namplivi::NodeParameters p{};p[namplivi::LaneDelayMs]=1.5*1000/rate;
        namplivi::LaneMixer mixer({rate,128,2},p);
        std::array<double,128> l{},r{},ol{},orr{};l[0]=1;r[0]=-1;
        const double* input[]{l.data(),r.data()};double* output[]{ol.data(),orr.data()};
        check(mixer.process({input,output,2,128},p),"fractional mixer process");
        for(int i=0;i<128;++i) {const double wanted=i==1 || i==2 ? .5 : 0;
            check(std::abs(ol[i]-wanted)<1e-12 && std::abs(orr[i]+wanted)<1e-12,"fractional impulse oracle independent on both channels");}
        // Equalize a synthetic processor's four-sample latency on its faster
        // sibling; manual offset stays additional and is not compensated away.
        namplivi::NodeParameters slow{},fast{};slow[namplivi::LaneDelayMs]=4000/rate;fast[namplivi::LaneCompensationFrames]=4;
        namplivi::LaneMixer delayed({rate,128,2},slow),compensated({rate,128,2},fast);
        std::array<double,128> referenceL{},referenceR{};double* reference[]{referenceL.data(),referenceR.data()};
        check(delayed.process({input,reference,2,128},slow) && compensated.process({input,output,2,128},fast),"synthetic latency paths process");
        for(int i=0;i<128;++i)check(std::abs(referenceL[i]-ol[i])<1e-12 && std::abs(referenceR[i]-orr[i])<1e-12,"compensation aligns declared latency");
        fast[namplivi::LaneDelayMs]=1000/rate;namplivi::LaneMixer additional({rate,128,2},fast);
        check(additional.process({input,output,2,128},fast) && ol[5]==1 && orr[5]==-1,"manual offset added after automatic latency compensation");
        p={};p[namplivi::LaneDelayMs]=250;p[namplivi::LaneCompensationFrames]=namplivi::LaneMixer::maximumCompensation(rate);
        namplivi::LaneMixer maximum({rate,256,2},p);const int maximumDelay=static_cast<int>(rate*.25+p[namplivi::LaneCompensationFrames]);
        for(int offset=0;offset<maximumDelay+256;offset+=128) {
            l.fill(0);r.fill(0);if(offset==0){l[0]=1;r[0]=-1;}
            check(maximum.process({input,output,2,128},p),"maximum preallocated delay at every rate");
            for(int i=0;i<128;++i) {const double expected=offset+i==maximumDelay ? 1 : 0;
                check(ol[i]==expected && orr[i]==-expected,"maximum delay impulse and ring wrap preserve both channels");}
        }
        p[namplivi::LaneDelayMs]=250.001;check(!maximum.process({input,output,2,128},p),"out of bounds delay refused");
    }
    namplivi::NodeParameters p{};namplivi::LaneMixer mixer({48000,128,2},p);
    std::array<double,128> l{},r{},ol{},orr{};const double* input[]{l.data(),r.data()};double* output[]{ol.data(),orr.data()};
    for(int block=0;block<4;++block) {
        if(block==2)p[namplivi::LaneDelayMs]=1; // 48 frames over 240 samples, no history reset.
        for(int i=0;i<128;++i) {l[i]=(block*128+i)*.001;r[i]=-l[i];}
        check(mixer.process({input,output,2,128},p),"delay glide processes");
        for(int i=0;i<128;++i) {
            const int absolute=block*128+i;const double delay=absolute<256 ? 0 : std::min(48.0,(absolute-255)*.2);
            const double wanted=(absolute-delay)*.001;
            check(std::abs(ol[i]-wanted)<1e-12 && std::abs(orr[i]+wanted)<1e-12,"delay transition begins immediately and keeps ring history");
        }
    }
    p[namplivi::LaneDelayMs]=0;
    check(!mixer.process({input,output,1,128},p) && !mixer.process({input,output,2,129},p),"lane channel and prepared block bounds");
    bool rejected=false;try {namplivi::LaneMixer bad({std::numeric_limits<double>::quiet_NaN(),128,2},p);}catch(const std::invalid_argument&){rejected=true;}
    check(rejected,"invalid lane rate rejected before allocation sizing");
}
void parallelTests(const Json& manifest) {
    std::cout<<"TEST parallel actual engine stereo levels phase solo parameters and prepared NAM channels\n";
    check((namplivi_features()&NAMPLIVI_FEATURE_PARALLEL)!=0,"parallel feature advertises realized engine");
    for(uint32_t block:{32,64,97,128,160,256}) {
        Handle e;ok(namplivi_offline(e.h,48000,block));
        auto board=Json::array({aParallel(Json::array({aLane("left",Json::array({aGain("a")})),aLane("right",Json::array({aGain("b")}))}))});
        load(e.h,board,900);ok(namplivi_mute(e.h,0));auto output=aStereo(e.h,std::vector<float>(4096,.1f),113);
        near(output[0].back(),.2f,"two unity lanes sum at +6.02dB left");near(output[1].back(),.2f,"two unity lanes sum at +6.02dB right");
        auto& left=board[0]["children"][0]["parameters"];auto& right=board[0]["children"][1]["parameters"];
        right["lane.invert"]=1;ok(parameters(e.h,aSnapshot(board),900));output=aStereo(e.h,std::vector<float>(2048,.1f));
        near(output[0].back(),0,"opposite phases cancel left");near(output[1].back(),0,"opposite phases cancel right");
        right=Json::object();left["lane.pan"]=-1;right["lane.pan"]=1;left["gain.db"]=-6.020599913279624;
        ok(parameters(e.h,aSnapshot(board),900));output=aStereo(e.h,std::vector<float>(2048,.2f));
        near(output[0].back(),.1f,"left lane pan and half gain");near(output[1].back(),.2f,"right lane remains independent");
        right["lane.solo"]=1;ok(parameters(e.h,aSnapshot(board),900));output=aStereo(e.h,std::vector<float>(2048,.2f));
        near(output[0].back(),0,"solo excludes other lane");near(output[1].back(),.2f,"solo lane remains audible");
        left["lane.solo"]=1;right["lane.mute"]=1;ok(parameters(e.h,aSnapshot(board),900));output=aStereo(e.h,std::vector<float>(2048,.2f));
        near(output[0].back(),.1f,"multiple solos include every unmuted solo");near(output[1].back(),0,"mute takes precedence on solo lane");
        auto before=parameterPoll(e.h);auto invalid=aSnapshot(board);invalid[0]["parameters"]["gain.db"]=0;
        check(parameters(e.h,invalid,900)==NAMPLIVI_ERROR,"section rejects block control");
        invalid=aSnapshot(board);invalid[1]["parameters"]["lane.pan"]=1.1;
        check(parameters(e.h,invalid,900)==NAMPLIVI_ERROR,"lane parameter batch rejects range atomically");
        check(parameterPoll(e.h).publishedSequence==before.publishedSequence && before.planBuilds==1 && before.modelLoads==0,"all container parameters use coherent mailbox without plan build");
        left=Json::object();right=Json::object();
        // A NAM following the stereo bus must retain separate input histories.
        board.push_back(node(asset(manifest,"half-scale"),"post"));left["lane.pan"]=-1;right["lane.pan"]=1;left["gain.db"]=-6.020599913279624;
        load(e.h,board,901);ok(namplivi_mute(e.h,0));output=aStereo(e.h,std::vector<float>(2048,.2f));
        near(output[0].back(),.05f,"post-parallel NAM left mono instance");near(output[1].back(),.1f,"post-parallel NAM right mono instance");
        check(parameterPoll(e.h).modelLoads==1,"stereo NAM counted as one logical block preparation");
        board[0]["children"][0]["children"].push_back(aGain("new"));load(e.h,board,902);ok(namplivi_mute(e.h,0));
        output=aStereo(e.h,std::vector<float>(2048,.2f));near(output[0].back(),.05f,"surviving lane state across structural edit");
        check(parameterPoll(e.h).modelLoads==1,"stereo NAM retained across structural edit");
        board[0]["bypassed"]=true;load(e.h,board,903);ok(namplivi_mute(e.h,0));output=aStereo(e.h,std::vector<float>(2048,.2f));
        near(output[0].back(),.1f,"bypassed split passes unchanged left");near(output[1].back(),.1f,"bypassed mono split duplicates right for stereo successor");
        auto firBoard=Json::array({aParallel(Json::array({aLane("only",Json::array(),{{"lane.pan",1}})})),node(asset(manifest,"fir"),"fir-stereo")});
        load(e.h,firBoard,904);ok(namplivi_mute(e.h,0));output=aStereo(e.h,std::vector<float>(4096,.2f),113);
        check(std::all_of(output[0].begin()+1024,output[0].end(),[](float value){return value==0;}),"stereo FIR histories never leak right input into silent left at block boundaries");
        near(output[1].back(),.075f,"retained single lane drives right FIR state");
        auto limitedBoard=Json::array({aParallel(Json::array({aLane("only",Json::array(),{{"gain.db",24}})}))});
        load(e.h,limitedBoard,905);ok(namplivi_mute(e.h,0));output=aStereo(e.h,std::vector<float>(2048,.9f));
        near(output[0].back(),.944060876f,"final protection limits summed left");near(output[1].back(),.944060876f,"final protection limits summed right");
        ok(namplivi_mute(e.h,1));output=aStereo(e.h,std::vector<float>(1,.9f));near(output[0][0],0,"emergency mutes stereo left immediately");near(output[1][0],0,"emergency mutes stereo right immediately");
        check(poll(e.h).faults==0 && poll(e.h).rtAllocations==0,"parallel render has zero observed allocation free or fault");
    }
    aLaneMixerTests();
}
void parallelDelayTests() {
    Handle e;ok(namplivi_offline(e.h,48000,128));
    auto board=Json::array({aParallel(Json::array({aLane("lane",Json::array())}))});
    load(e.h,board,980);ok(namplivi_mute(e.h,0));aStereo(e.h,std::vector<float>(1024,0));
    board[0]["children"][0]["parameters"]["lane.delay.ms"]=1.5*1000/48000;
    board[0]["parameters"]={{"parallel.compensate",0}};
    ok(parameters(e.h,aSnapshot(board),980));aStereo(e.h,std::vector<float>(1024,0));
    std::vector<float> impulse(512,0);impulse[0]=.2f;auto output=aStereo(e.h,impulse,7);
    for(int i=0;i<512;++i) {const float expected=i==129 || i==130 ? .1f : 0;
        near(output[0][i],expected,"fractional delay through real engine and block adapter left");near(output[1][i],expected,"fractional delay through real engine and block adapter right");}
    check(parameterPoll(e.h).planBuilds==1 && parameterPoll(e.h).appliedSequence==2,"delay and compensation toggle do not rebuild plan");
    const auto sequence=parameterPoll(e.h).publishedSequence;auto invalid=aSnapshot(board);invalid[1]["parameters"]["lane.delay.ms"]=250.01;
    check(parameters(e.h,invalid,980)==NAMPLIVI_ERROR && parameterPoll(e.h).publishedSequence==sequence,"native delay range is transactionally bounded");
    check(poll(e.h).rtAllocations==0 && poll(e.h).faults==0,"live delay changes allocate nothing and remain finite");
}
void parallelTransitionTests() {
    Handle e;ok(namplivi_offline(e.h,48000,128));ok(namplivi_offline_schedule(e.h,1));
    auto board=Json::array({aParallel(Json::array({aLane("left",Json::array({aGain("a")})),aLane("right",Json::array({aGain("b")}))}))});
    load(e.h,board,950);ok(namplivi_mute(e.h,0));aStereo(e.h,std::vector<float>(2048,.1f));
    board[0]["children"][1]["parameters"]["lane.mute"]=1;ok(parameters(e.h,aSnapshot(board),950));
    auto transition=aStereo(e.h,std::vector<float>(512,.1f),1);
    for(int i=0;i<128;++i)near(transition[0][i],.2f,"lane mute leaves previously buffered samples intact");
    for(int i=128;i<368;++i) {const float expected=.2f-.1f*static_cast<float>(i-127)/240;
        near(transition[0][i],expected,"exact 5ms lane mute ramp left");near(transition[1][i],expected,"exact 5ms lane mute ramp right");}
    for(int i=0;i<500;++i) {board[0]["children"][0]["parameters"]["lane.pan"]=i==499 ? -1 : 1;ok(parameters(e.h,aSnapshot(board),950));}
    auto output=aStereo(e.h,std::vector<float>(512,.1f));near(output[0].back(),.1f,"last dense lane target wins left");near(output[1].back(),0,"last dense lane target wins right");
    auto changed=board;changed.push_back(aGain("new"));load(e.h,changed,951);
    auto early=aStereo(e.h,std::vector<float>(256,.1f),1);check(poll(e.h).appliedRevision==950,"parallel swap waits for fade to zero");
    check(early[0].back()<early[0][128] && early[0][128]<early[0][0],"parallel structure attenuates at its real transition");
    check(submit(e.h,changed,951)==NAMPLIVI_BUSY,"parallel pending slot bounded");
    check(poll(e.h).muted,"rejected structural request keeps failure mute policy");ok(namplivi_mute(e.h,0));
    auto late=aStereo(e.h,std::vector<float>(768,.1f));check(poll(e.h).appliedRevision==951,"parallel swap eventually acknowledged");
    near(late[0].back(),.1f,"parallel structure reaches target");near(late[1].back(),0,"parallel structure does not duplicate left onto right");
    ok(namplivi_collect(e.h));load(e.h,board,952);ok(namplivi_cancel(e.h,953));aStereo(e.h,std::vector<float>(1024,.1f));
    check(poll(e.h).appliedRevision==951,"cancelled parallel plan never replaces active");ok(namplivi_collect(e.h));
    load(e.h,board,954);ok(namplivi_stop(e.h));ok(namplivi_collect(e.h));check(parameterPoll(e.h).structureRevision==0,"stop frees pending parallel state without next block");
    ok(namplivi_offline(e.h,48000,128));auto invalid=board;invalid[0]["children"][0]["children"]=Json::array({aParallel(Json::array(),"nested")});
    ok(namplivi_cancel(e.h,955));check(submit(e.h,invalid,955)==NAMPLIVI_ERROR,"nested parallel audio explicitly refused");
    auto lanes=Json::array();for(int i=0;i<9;++i)lanes.push_back(aLane(std::to_string(i),Json::array()));
    check(submit(e.h,Json::array({aParallel(lanes)}),955)==NAMPLIVI_ERROR,"nine lanes exceed bounded capacity");
    lanes.erase(lanes.size()-1);load(e.h,Json::array({aParallel(lanes)}),956);ok(namplivi_mute(e.h,0));
    output=aStereo(e.h,std::vector<float>(2048,.01f));near(output[0].back(),.08f,"eight empty dry lanes supported at capacity");
    std::array<float,8> in{},out{};out.fill(.3f);
    check(namplivi_process_stereo(e.h,in.data(),out.data(),out.data()+1,4)==NAMPLIVI_ERROR,"overlapping stereo outputs rejected");
    check(std::all_of(out.begin(),out.end(),[](float v){return v==.3f;}),"rejected stereo buffers untouched");
    std::cout<<"PASS parallel exact transitions, latest snapshot, pending saturation, cancellation and stop\n";
}
