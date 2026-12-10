#include "ir_asset.h"
#include "ir_stage.h"
#ifdef __APPLE__
#include <mach/mach.h>
#endif
namespace irtest {
std::vector<uint8_t> wave(uint32_t bits=16,uint32_t channels=1,uint32_t rate=48000,uint32_t frames=16,bool floating=false) {
    const uint32_t size=frames*channels*(bits/8);std::vector<uint8_t> bytes(44+size+(size&1));
    auto word=[&](size_t offset,uint32_t value,size_t count) {for(size_t i=0;i<count;++i)bytes[offset+i]=uint8_t(value>>(i*8));};
    std::memcpy(bytes.data(),"RIFF",4);word(4,static_cast<uint32_t>(bytes.size()-8),4);std::memcpy(bytes.data()+8,"WAVEfmt ",8);
    word(16,16,4);word(20,floating ? 3 : 1,2);word(22,channels,2);word(24,rate,4);word(28,rate*channels*(bits/8),4);
    word(32,channels*(bits/8),2);word(34,bits,2);std::memcpy(bytes.data()+36,"data",4);word(40,size,4);return bytes;
}
template<class F> void rejects(F action,const char* message) {bool failed=false;try {action();}catch(const std::invalid_argument&){failed=true;}check(failed,message);}
using Bytes=std::vector<uint8_t>;
void append(Bytes& bytes,uint32_t value,size_t count) {for(size_t i=0;i<count;++i)bytes.push_back(uint8_t(value>>(i*8)));}
void append(Bytes& bytes,const char* tag) {bytes.insert(bytes.end(),tag,tag+4);}
// A RIFF WAVE of the chunks in order, each padded to an even size.
Bytes riff(std::initializer_list<std::pair<const char*,Bytes>> chunks) {
    Bytes bytes;append(bytes,"RIFF");append(bytes,0,4);append(bytes,"WAVE");
    for(const auto& [tag,body]:chunks) {
        append(bytes,tag);append(bytes,static_cast<uint32_t>(body.size()),4);bytes.insert(bytes.end(),body.begin(),body.end());
        if(body.size()%2)bytes.push_back(0);
    }
    for(size_t i=0;i<4;++i)bytes[4+i]=uint8_t((bytes.size()-8)>>(i*8));
    return bytes;
}
Bytes fmt16(uint32_t format,uint32_t channels,uint32_t rate,uint32_t bits) {
    Bytes body;const uint32_t align=channels*(bits/8);
    append(body,format,2);append(body,channels,2);append(body,rate,4);append(body,rate*align,4);append(body,align,2);append(body,bits,2);return body;
}
// WAVE_FORMAT_EXTENSIBLE: a fmt of 40 bytes whose sub-format GUID starts with 1 (PCM) or 3 (float).
Bytes extensible(uint32_t channels,uint32_t rate,uint32_t bits,uint32_t validBits,uint32_t subFormat) {
    auto body=fmt16(0xFFFE,channels,rate,bits);append(body,22,2);append(body,validBits,2);append(body,channels==1 ? 4 : 3,4);append(body,subFormat,4);
    for(uint8_t b:{0x00,0x00,0x10,0x00,0x80,0x00,0x00,0xAA,0x00,0x38,0x9B,0x71})body.push_back(b);
    return body;
}
// 24-bit mono samples of a decaying noise, an odd number of bytes.
Bytes noise24() {
    Bytes samples;uint32_t noise=11;
    for(uint32_t i=0;i<4801;++i) {
        noise=noise*1664525u+1013904223u;
        append(samples,static_cast<uint32_t>(static_cast<int32_t>((double(noise>>8)/16777216.0-.5)*std::exp(-3.*i/4801)*8000000)),3);
    }
    return samples;
}
// The same noise as stereo float32, the right side halved.
Bytes noiseFloat() {
    Bytes samples;const auto pcm=noise24();
    for(size_t i=0;i<pcm.size();i+=3) {
        const auto word=uint32_t(pcm[i])<<8|uint32_t(pcm[i+1])<<16|uint32_t(pcm[i+2])<<24;
        const float value=static_cast<float>(std::bit_cast<int32_t>(word))/2147483648.0f;
        for(float side:{value,value/2})append(samples,std::bit_cast<uint32_t>(side),4);
    }
    return samples;
}
// The wave of wave(), its last frame sounding on every channel, so that the cut keeps every frame.
std::vector<uint8_t> sounding(uint32_t bits=16,uint32_t channels=1,uint32_t rate=48000,uint32_t frames=16) {
    auto bytes=wave(bits,channels,rate,frames);const uint32_t width=bits/8;
    for(uint32_t c=0;c<channels;++c)bytes[44+(size_t(frames)-1)*channels*width+c*width+width-1]=0x10;
    return bytes;
}
// A float32 WAV of the interleaved samples.
Bytes floatWave(uint32_t channels,uint32_t rate,const std::vector<float>& samples) {
    auto bytes=wave(32,channels,rate,static_cast<uint32_t>(samples.size()/channels),true);
    std::memcpy(bytes.data()+44,samples.data(),samples.size()*4);return bytes;
}
// A 16-bit mono WAV of the samples.
Bytes pcmWave(uint32_t rate,const std::vector<int16_t>& samples) {
    auto bytes=wave(16,1,rate,static_cast<uint32_t>(samples.size()));
    std::memcpy(bytes.data()+44,samples.data(),samples.size()*2);return bytes;
}
// The cases of the core's tests of the cut and of the 20 seconds, decoded to the same frames.
void trim() {
    std::cout<<"TEST a response ends at its last sample above -90 dB under its peak, then holds at most 20 seconds\n";
    const auto frames=[](const Bytes& bytes) {return namplivi::decodeImpulseResponse(bytes,[]{}).frames;};
    // -90 dB under a peak of 1 is 3.1623e-5: these two lie just above and just below it.
    const float above=3.17e-5f,below=3.15e-5f;
    std::vector<float> mono(48000);mono[0]=1;mono[1000]=above;mono[2000]=below;mono[47999]=-below;
    check(frames(floatWave(1,48000,mono))==1001,"mono cut after its last sample above -90 dB");
    mono[2000]=-above;check(frames(floatWave(1,48000,mono))==2001,"a negative sample counts by its magnitude");
    std::vector<float> stereo(2*48000);stereo[0]=-1;stereo[2*1000]=above;stereo[2*3000+1]=above;stereo[2*4000+1]=below;
    const auto both=namplivi::decodeImpulseResponse(floatWave(2,48000,stereo),[]{});
    check(both.frames==3001 && both.samples[1].size()==3001 && both.samples[1][3000]==above && both.samples[0][1000]==above,
        "stereo cut after the right side's last sample, the samples kept as they are");
    stereo[2*3000+1]=0;check(frames(floatWave(2,48000,stereo))==1001,"stereo cut after the left side's last sample");
    std::vector<int16_t> pcm(4800);pcm[0]=30000;pcm[100]=1;check(frames(pcmWave(48000,pcm))==101,"16-bit cut after a single step");
    check(frames(pcmWave(48000,std::vector<int16_t>(48000)))==1,"a silent file keeps one frame");
    check(frames(floatWave(2,44100,std::vector<float>(2*1000)))==1,"a silent stereo file keeps one frame");
    const auto ending=[&](uint32_t at) {std::vector<int16_t> samples(25*8000);samples[0]=20000;samples[at-1]=100;return pcmWave(8000,samples);};
    check(frames(ending(3*8000))==24000 && frames(ending(15*8000))==120000 && frames(ending(20*8000))==160000,
        "sound ending at 3, 15 and 20 seconds of a 25-second file kept");
    try {frames(ending(20*8000+1));check(false,"sound ending a frame past 20 seconds refused");}
    catch(const std::invalid_argument& refusal) {
        check(std::string(refusal.what()).find("up to 20 seconds and 32 MiB")!=std::string::npos,"the refusal states the 20 seconds");
    }
    std::vector<int16_t> padded((namplivi::IrMaximumFileBytes-44)/2);padded[0]=1000;
    check(frames(pcmWave(192000,padded))==1,"a file of exactly 32 MiB read");
    padded.push_back(0);rejects([&]{frames(pcmWave(192000,padded));},"a file a sample over 32 MiB refused");
    std::cout<<"PASS the final silence cut as the core cuts it, the 20 seconds counted after it\n";
}
bool sameDecoding(const namplivi::ImpulseResponseData& a,const namplivi::ImpulseResponseData& b) {
    return a.sampleRate==b.sampleRate && a.channels==b.channels && a.frames==b.frames && a.samples==b.samples;
}
// The three valid variants met in published impulse responses decode to the samples of their plain
// equivalents; an extensible file of another sub-format or with fewer valid bits is refused.
void variants() {
    std::cout<<"TEST a 40-byte fmt, an extensible fmt and odd data without its pad byte decode as their plain forms\n";
    const auto decode=[](const auto& bytes){return namplivi::decodeImpulseResponse(bytes,[]{});};
    const auto pcm=noise24();
    const auto plain=decode(riff({{"fmt ",fmt16(1,1,44100,24)},{"data",pcm}}));
    check(plain.frames==4801 && plain.samples[0][0]!=0,"the plain 24-bit form decodes");
    auto longFmt=fmt16(1,1,44100,24);longFmt.resize(40,0);
    check(sameDecoding(decode(riff({{"JUNK",Bytes(64)},{"bext",Bytes(602,7)},{"fmt ",longFmt},{"minf",Bytes(16,1)},{"data",pcm},
        {"regn",Bytes(92,2)},{"DGDA",Bytes(5213,3)}})),plain),"a 40-byte PCM fmt among unknown chunks decodes as the plain form");
    const auto plain48=decode(riff({{"fmt ",fmt16(1,1,48000,24)},{"data",pcm}}));
    check(sameDecoding(decode(riff({{"fmt ",extensible(1,48000,24,24,1)},{"LIST",Bytes(26,4)},{"data",pcm}})),plain48),
        "an extensible PCM 24-bit file decodes as the plain form");
    const auto floats=noiseFloat();
    const auto plainFloat=decode(riff({{"fmt ",fmt16(3,2,48000,32)},{"data",floats}}));
    check(plainFloat.channels==2 && plainFloat.samples[1][0]==plainFloat.samples[0][0]/2,"the plain float form decodes");
    check(sameDecoding(decode(riff({{"fmt ",extensible(2,48000,32,32,3)},{"data",floats}})),plainFloat),
        "an extensible float 32-bit file decodes as the plain form");
    auto otherGuid=extensible(1,48000,24,24,1);otherGuid[39]=0;
    for(const auto& fmt:{extensible(1,48000,24,24,6),extensible(1,48000,24,20,1),fmt16(0xFFFE,1,48000,24),otherGuid}) {
        try {decode(riff({{"fmt ",fmt},{"data",pcm}}));check(false,"an extensible file of another sub-format or fewer valid bits refused");}
        catch(const std::invalid_argument& refusal) {
            check(std::string(refusal.what()).rfind("Invalid IR WAV: RIFF PCM 16/24/32 or float32",0)==0,"the refusal of an extensible file is the usual message");
        }
    }
    auto bytes=riff({{"fmt ",fmt16(1,1,48000,24)}});append(bytes,"data");append(bytes,static_cast<uint32_t>(pcm.size()),4);
    bytes.insert(bytes.end(),pcm.begin(),pcm.end());const size_t unpadded=bytes.size();
    // The chunk a pedal writes right after its odd data, its size past the file's end.
    append(bytes,"LGWV");append(bytes,1000,4);bytes.resize(bytes.size()+244,5);
    const auto resize=[](Bytes& file) {for(size_t i=0;i<4;++i)file[4+i]=uint8_t((file.size()-8)>>(i*8));};
    resize(bytes);check(sameDecoding(decode(bytes),plain48),"odd data then a misaligned chunk decodes as the data alone");
    bytes.resize(unpadded);resize(bytes);check(sameDecoding(decode(bytes),plain48),"odd data last without its pad byte decodes");
    bytes.pop_back();resize(bytes);rejects([&]{decode(bytes);},"data cut short refused");
    std::cout<<"PASS three WAV variants decode as their plain forms\n";
}
void decoder() {
    std::cout<<"TEST IR WAV decoder, source bounds, cancellation and live memory leases\n";
    const auto decode=[](const auto& bytes){return namplivi::decodeImpulseResponse(bytes,[]{});};
    // Every accepted format at the longest duration fits the file's size limit, 192 kHz stereo 32-bit included.
    for(uint32_t bits:{16u,24u,32u})for(uint32_t channels:{1u,2u})for(uint32_t rate:{8000u,44100u,48000u,192000u}) {
        const uint32_t frames=namplivi::IrMaximumSeconds*rate;const auto bytes=sounding(bits,channels,rate,frames);
        check(bytes.size()<=namplivi::IrMaximumFileBytes,"the longest IR of every format fits the file's size limit");
        auto decoded=decode(bytes);check(decoded.channels==channels && decoded.sampleRate==rate && decoded.frames==frames,"IR rate/channel/duration upper bound");
        for(uint32_t channel=0;channel<channels;++channel)check(decoded.samples[channel].size()==frames && decoded.samples[channel].back()!=0,"IR full duration kept up to its last sound");
    }
    try {decode(sounding(16,1,8000,160001));check(false,"an IR of twenty seconds and a frame refused");}
    catch(const std::invalid_argument& refusal) {
        check(std::string(refusal.what()).find("up to 20 seconds and 32 MiB")!=std::string::npos,"the refusal states the twenty seconds");
    }
    for(uint32_t bits:{16u,24u,32u}) {
        auto bytes=wave(bits,2,48000,1);const auto width=bits/8;
        bytes[44+width-1]=0x40;bytes[44+2*width-1]=0xc0;
        auto decoded=decode(bytes);check(decoded.samples[0][0]==.5f && decoded.samples[1][0]==-.5f,"PCM sign and stereo channel order");
    }
    auto odd=decode(wave(24,1,48000,1));check(odd.frames==1,"odd chunk padding accepted");
    auto floating=wave(32,2,48000,1,true);float f[2]{.125f,-.75f};std::memcpy(floating.data()+44,f,sizeof(f));
    auto decoded=decode(floating);check(decoded.samples[0][0]==f[0] && decoded.samples[1][0]==f[1],"float32 amplitude preserved");
    for(float bad:{std::numeric_limits<float>::infinity(),-std::numeric_limits<float>::infinity(),std::numeric_limits<float>::quiet_NaN()}) {
        std::memcpy(floating.data()+44,&bad,4);rejects([&]{decode(floating);},"nonfinite IR sample refused");
    }
    for(const auto& bytes:{wave(8),wave(64),wave(16,3),wave(16,1,7999),wave(16,1,192001),wave(16,1,48000,0),sounding(16,1,8000,160001)})
        rejects([&]{decode(bytes);},"unsupported IR format or duration refused");
    for(size_t offset:{0u,8u,20u,22u,28u,32u,40u}) {auto bytes=wave();bytes[offset]=255;rejects([&]{decode(bytes);},"malformed IR header refused");}
    auto bytes=wave();bytes.pop_back();rejects([&]{decode(bytes);},"truncated RIFF refused");
    std::vector<uint8_t> oversized(namplivi::IrMaximumFileBytes+1);rejects([&]{decode(oversized);},"IR file bound checked before parsing");
    auto large=wave(16,2,192000,384000);int checks=0;bool cancelled=false;
    try {namplivi::decodeImpulseResponse(large,[&]{if(++checks==5)throw std::runtime_error("cancelled");});}catch(const std::runtime_error&){cancelled=true;}
    check(cancelled && checks==5,"IR decode checks cancellation during frame loop");
    auto budget=std::make_shared<namplivi::IrMemoryBudget>();std::vector<std::shared_ptr<namplivi::IrMemoryLease>> leases;
    for(size_t i=0;i<2*namplivi::IrMaximumPlanCount;++i)leases.push_back(std::make_shared<namplivi::IrMemoryLease>(budget));
    rejects([&]{auto rejected=std::make_shared<namplivi::IrMemoryLease>(budget);},"IR live reservation includes all held plans");
    auto stillHeld=leases.back();leases.pop_back();check(budget->used==namplivi::IrMaximumLiveMemoryBytes,"retired plan reference retains reservation");
    stillHeld.reset();check(budget->used==namplivi::IrMaximumLiveMemoryBytes-namplivi::IrInstanceMemoryBytes,"reservation released only after last reference");
    leases.clear();check(budget->used==0,"IR reservation returned on control lifetime end");
    std::cout<<"PASS IR decoder and bounded live reservations (no convolution DSP)\n";
}
void stage() {
    std::cout<<"TEST IR stage enable mix with explicit gain test double, not convolution\n";
    // Fixed-gain test double retains the generic process contract. The tests
    // exercise the namplivi::IrStage wrapper only and make no claim of an implemented
    // IR factory.
    class Scale final : public namplivi::ProcessingNode {
    public:
        uint64_t calls=0;
        bool process(const namplivi::ProcessBlock& b,const namplivi::NodeParameters&) noexcept override {
            ++calls;for(uint32_t c=0;c<b.channels;++c)for(uint32_t i=0;i<b.frames;++i)b.output[c][i]=b.input[c][i]*.5;return true;
        }
    };
    for(double rate:{8000.0,44100.0,48000.0,192000.0}) {
        auto effect=std::make_unique<Scale>();auto* observer=effect.get();namplivi::IrStage stage({rate,128,2},std::move(effect),false);
        std::array<double,128> left{},right{},ol{},orr{};left.fill(.2);right.fill(-.4);
        const double* input[]{left.data(),right.data()};double* output[]{ol.data(),orr.data()};namplivi::NodeParameters values{};
        check(stage.process({input,output,2,128},values) && ol.back()==.2 && orr.back()==-.4,"IR off stays exact dry while processing history");
        check(observer->calls==1,"IR history processed even off");values[namplivi::IrEnabled]=1;
        const int duration=static_cast<int>(std::ceil(rate*.005));
        for(int frame=1;frame<=duration;++frame) {
            check(stage.process({input,output,2,1},values),"IR ramp renders");
            check(std::abs(ol[0]-(.2-.1*frame/duration))<1e-12 && std::abs(orr[0]-(-.4+.2*frame/duration))<1e-12,"IR exactly 5 ms mix on both channels");
        }
        values[namplivi::IrEnabled]=0;check(stage.process({input,output,2,1},values),"IR off starts from reached gain");
        double previous=ol[0];values[namplivi::IrEnabled]=1;check(stage.process({input,output,2,1},values),"IR replacement target renders");
        check(std::abs(ol[0]-(previous-(previous-.1)/duration))<1e-12,"IR target reversal resumes reached mix");
        check(!stage.process({input,output,1,128},values) && !stage.process({input,output,2,129},values),"IR stage rejects wrong channels and oversize");
        values[namplivi::IrEnabled]=.5;check(!stage.process({input,output,2,1},values),"IR stage boolean validation");
        values[namplivi::IrEnabled]=1;double* inplace[]{left.data(),right.data()};check(stage.process({input,inplace,2,128},values),"IR stage accepts aliased buffers");
    }
    std::cout<<"PASS IR stage dry/wet wrapper; no production IR capability supplied\n";
}
void integration(const Json& manifest) {
    if(namplivi_features()&NAMPLIVI_FEATURE_NAM_IR)return; // real IR behaviour is tested by the IR bench, engine/tests/effects/ir
    Handle e;ok(namplivi_offline(e.h,48000,128));auto nam=node(asset(manifest,"half-scale"));
    nam["impulseResponse"]={{"path","IR-absente.wav"},{"sha256",std::string(64,'a')},{"sampleRate",44100},{"channels",2},{"frames",88200},{"cabinet",false}};
    nam["parameters"]={{"nam.ir.enabled",0}};load(e.h,Json::array({nam}),1200);ok(namplivi_mute(e.h,0));
    near(render(e.h,std::vector<float>(1024,.2f)).back(),.1f,"IR asset dormant without DSP is preserved without file I/O");
    nam["impulseResponse"]["sha256"]=std::string(64,'b');load(e.h,Json::array({nam}),1201);ok(namplivi_mute(e.h,0));
    near(render(e.h,std::vector<float>(1024,.2f)).back(),.1f,"IR identity change without DSP keeps NAM audio");
    check(parameterPoll(e.h).modelLoads==1,"IR asset change does not rebuild attached NAM");
    auto values=Json::array({Json{{"id","one"},{"parameters",{{"nam.ir.enabled",1}}}}});
    const auto sequence=parameterPoll(e.h).publishedSequence;
    check(::parameters(e.h,values,1201)==NAMPLIVI_ERROR && parameterPoll(e.h).publishedSequence==sequence,"absent IR capability refuses activation atomically");
    values[0]["parameters"]["nam.ir.enabled"]=.5;check(::parameters(e.h,values,1201)==NAMPLIVI_ERROR,"IR rejects fractional activation");
    auto bad=nam;bad["impulseResponse"]["channels"]=3;ok(namplivi_cancel(e.h,1202));auto text=Json::array({bad}).dump();
    check(namplivi_plan(e.h,text.data(),static_cast<uint32_t>(text.size()),1202)==NAMPLIVI_ERROR,"IR metadata rejected without DSP");
    bad=nam;bad["impulseResponse"]["frames"]=std::numeric_limits<uint64_t>::max();text=Json::array({bad}).dump();
    check(namplivi_plan(e.h,text.data(),static_cast<uint32_t>(text.size()),1202)==NAMPLIVI_ERROR,"IR frame metadata cannot wrap through unsigned conversion");
    ok(namplivi_mute(e.h,0));near(render(e.h,std::vector<float>(1024,.2f)).back(),.1f,"failed IR plan retains previous NAM plan");
    check(parameterPoll(e.h).modelLoads==1 && poll(e.h).faults==0 && poll(e.h).rtAllocations==0,"IR contract retains NAM allocation guards");
    std::cout<<"PASS dormant IR identity, metadata and unavailable activation (factory absent)\n";
}
// A cabinet IR is played 18 dB below its file, whatever the file's rate: a unit impulse after the
// half-scale model turns a steady 0.2 into 0.1 without the IR and 0.1*10^(-18/20) with it. Each file
// is cut right after its tap; at 44.1 kHz the conversion to 48 kHz keeps the tap's whole kernel.
void cabinetLevel(const Json& manifest) {
    if(!(namplivi_features()&NAMPLIVI_FEATURE_NAM_IR))return;
    std::cout<<"TEST a cabinet IR is played 18 dB below its file\n";
    const auto root=repository();
    std::ifstream source(root/"fixtures/levels/cabinet/manifest.json");check(bool(source),"cabinet level fixture manifest");
    const auto fixtures=Json::parse(source);
    const double attenuated=.1*0.12589254117941673; // 10^(-18/20)
    Handle e;ok(namplivi_offline(e.h,48000,128));uint64_t revision=1300;
    for(const char* name:{"delta-48000","delta-44100"}) {
        auto ir=fixtures.at(name);ir["path"]=utf8(root/fromUtf8(ir["path"].get<std::string>()));
        auto nam=node(asset(manifest,"half-scale"));nam["impulseResponse"]=ir;
        nam["parameters"]={{"nam.ir.enabled",0}};load(e.h,Json::array({nam}),++revision);ok(namplivi_mute(e.h,0));
        const double dry=render(e.h,std::vector<float>(8192,.2f)).back();
        nam["parameters"]={{"nam.ir.enabled",1}};load(e.h,Json::array({nam}),++revision);ok(namplivi_mute(e.h,0));
        const double wet=render(e.h,std::vector<float>(8192,.2f)).back();
        const double gapDb=20*std::log10(wet/dry);
        std::cout<<"CABINET "<<name<<" dry="<<dry<<" wet="<<wet<<" gap="<<gapDb<<" dB\n";
        check(std::abs(dry-.1)<1e-6,"the half-scale model without its IR");
        check(std::abs(wet-attenuated)<1e-4 && std::abs(gapDb+18)<.01,"a unit impulse IR lowers the level by 18 dB");
    }
    check(poll(e.h).faults==0 && poll(e.h).rtAllocations==0,"cabinet level renders without fault or allocation");
    std::cout<<"PASS a cabinet IR is played 18 dB below its file\n";
}
// SHA-256 (FIPS 180-4), for the identity of an IR file the test writes.
std::string sha256(const std::vector<uint8_t>& message) {
    static constexpr uint32_t k[64]{0x428a2f98,0x71374491,0xb5c0fbcf,0xe9b5dba5,0x3956c25b,0x59f111f1,0x923f82a4,0xab1c5ed5,
        0xd807aa98,0x12835b01,0x243185be,0x550c7dc3,0x72be5d74,0x80deb1fe,0x9bdc06a7,0xc19bf174,0xe49b69c1,0xefbe4786,0x0fc19dc6,
        0x240ca1cc,0x2de92c6f,0x4a7484aa,0x5cb0a9dc,0x76f988da,0x983e5152,0xa831c66d,0xb00327c8,0xbf597fc7,0xc6e00bf3,0xd5a79147,
        0x06ca6351,0x14292967,0x27b70a85,0x2e1b2138,0x4d2c6dfc,0x53380d13,0x650a7354,0x766a0abb,0x81c2c92e,0x92722c85,0xa2bfe8a1,
        0xa81a664b,0xc24b8b70,0xc76c51a3,0xd192e819,0xd6990624,0xf40e3585,0x106aa070,0x19a4c116,0x1e376c08,0x2748774c,0x34b0bcb5,
        0x391c0cb3,0x4ed8aa4a,0x5b9cca4f,0x682e6ff3,0x748f82ee,0x78a5636f,0x84c87814,0x8cc70208,0x90befffa,0xa4506ceb,0xbef9a3f7,0xc67178f2};
    uint32_t h[8]{0x6a09e667,0xbb67ae85,0x3c6ef372,0xa54ff53a,0x510e527f,0x9b05688c,0x1f83d9ab,0x5be0cd19};
    auto data=message;const uint64_t bits=uint64_t(message.size())*8;data.push_back(0x80);
    while(data.size()%64!=56)data.push_back(0);
    for(int i=7;i>=0;--i)data.push_back(uint8_t(bits>>(8*i)));
    const auto rotate=[](uint32_t x,int n) {return (x>>n)|(x<<(32-n));};
    for(size_t block=0;block<data.size();block+=64) {
        uint32_t w[64];
        for(int i=0;i<16;++i)w[i]=uint32_t(data[block+4*i])<<24|uint32_t(data[block+4*i+1])<<16|uint32_t(data[block+4*i+2])<<8|data[block+4*i+3];
        for(int i=16;i<64;++i)w[i]=w[i-16]+(rotate(w[i-15],7)^rotate(w[i-15],18)^(w[i-15]>>3))+w[i-7]+(rotate(w[i-2],17)^rotate(w[i-2],19)^(w[i-2]>>10));
        uint32_t a=h[0],b=h[1],c=h[2],d=h[3],e=h[4],f=h[5],g=h[6],j=h[7];
        for(int i=0;i<64;++i) {
            const uint32_t t1=j+(rotate(e,6)^rotate(e,11)^rotate(e,25))+((e&f)^(~e&g))+k[i]+w[i];
            const uint32_t t2=(rotate(a,2)^rotate(a,13)^rotate(a,22))+((a&b)^(a&c)^(b&c));
            j=g;g=f;f=e;e=d+t1;d=c;c=b;b=a;a=t1+t2;
        }
        h[0]+=a;h[1]+=b;h[2]+=c;h[3]+=d;h[4]+=e;h[5]+=f;h[6]+=g;h[7]+=j;
    }
    std::string hex;const char* digits="0123456789abcdef";
    for(uint32_t word:h)for(int i=28;i>=0;i-=4)hex+=digits[(word>>i)&15];
    return hex;
}
// The process's committed memory, current and peak since it started, from Windows' process
// counters; declared here because windows.h's macros collide with the tests' names.
struct ProcessMemoryCounters {uint32_t cb,pageFaults;size_t peakWorkingSet,workingSet,peakPaged,paged,peakNonPaged,nonPaged,commit,peakCommit;};
#ifdef _WIN32
extern "C" __declspec(dllimport) void* __stdcall GetCurrentProcess();
extern "C" __declspec(dllimport) int __stdcall K32GetProcessMemoryInfo(void*,ProcessMemoryCounters*,uint32_t);
ProcessMemoryCounters processMemory() {
    ProcessMemoryCounters counters{};counters.cb=sizeof(counters);
    check(K32GetProcessMemoryInfo(GetCurrentProcess(),&counters,sizeof(counters))!=0,"process memory counters");return counters;
}
#else
// macOS: the physical footprint, as Activity Monitor's Memory column, stands for the commit.
ProcessMemoryCounters processMemory() {
    task_vm_info_data_t info{};mach_msg_type_number_t count=TASK_VM_INFO_COUNT;
    check(task_info(mach_task_self(),TASK_VM_INFO,reinterpret_cast<task_info_t>(&info),&count)==KERN_SUCCESS,"process memory counters");
    ProcessMemoryCounters counters{};counters.cb=sizeof(counters);
    counters.commit=info.phys_footprint;counters.peakCommit=info.ledger_phys_footprint_peak;
    counters.workingSet=info.resident_size;counters.peakWorkingSet=info.resident_size_peak;
    return counters;
}
#endif
// A stereo IR of 15 seconds, then one of the longest duration, at 48 kHz, the chain's rate, play
// through a NAM block within the memory budget, without a fault, an allocation or a block rendered
// slower than real time; a frame more is refused. Run first in its own process (suite ir-length),
// the peak memory of the first is its preparation's.
void longest(const Json& manifest) {
    if(!(namplivi_features()&NAMPLIVI_FEATURE_NAM_IR))return;
    std::cout<<"TEST stereo IRs of 15 seconds and of the longest duration play at 48 kHz; a frame more is refused\n";
    check(wave().size()>0 && sha256({})=="e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        && sha256({'a','b','c'})=="ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad","SHA-256 of the FIPS examples");
    const auto folder=std::filesystem::temp_directory_path()/"namplivi-ir-longest";std::filesystem::create_directories(folder);
    const auto file=[&](uint32_t frames) {
        auto bytes=wave(24,2,48000,frames);uint32_t noise=11;
        for(uint32_t i=0;i<frames;++i)for(uint32_t c=0;c<2;++c) {
            noise=noise*1664525u+1013904223u;
            const double value=.9*std::exp(-3.*i/frames)*(double(noise>>8)/16777216.0-.5);
            const auto word=static_cast<uint32_t>(static_cast<int32_t>(value*8388607));
            for(int b=0;b<3;++b)bytes[44+(size_t(i)*2+c)*3+b]=uint8_t(word>>(8*b));
        }
        const auto path=folder/("ir-"+std::to_string(frames)+".wav");
        std::ofstream(path,std::ios::binary).write(reinterpret_cast<const char*>(bytes.data()),static_cast<std::streamsize>(bytes.size()));
        return Json{{"path",utf8(path)},{"sha256",sha256(bytes)},{"sampleRate",48000},{"channels",2},{"frames",frames},{"cabinet",false}};
    };
    uint64_t revision=1400;
    for(const uint32_t seconds:{15u,namplivi::IrMaximumSeconds}) {
        auto nam=node(asset(manifest,"half-scale"));nam["impulseResponse"]=file(seconds*48000);nam["parameters"]={{"nam.ir.enabled",1}};
        Handle e;ok(namplivi_offline(e.h,48000,128));
        const auto before=processMemory();const auto start=std::chrono::steady_clock::now();
        load(e.h,Json::array({nam}),++revision);
        const double elapsed=std::chrono::duration<double>(std::chrono::steady_clock::now()-start).count();const auto after=processMemory();
        std::cout<<"IR "<<seconds<<" s stereo 48 kHz: prepared in "<<elapsed<<" s, peak commit "<<(after.peakCommit-before.commit)/1048576.0
            <<" MiB over the commit before it (process peak "<<after.peakCommit/1048576.0<<" MiB), retained "<<(double(after.commit)-double(before.commit))/1048576.0<<" MiB\n";
        ok(namplivi_mute(e.h,0));
        std::vector<float> guitar(480000);
        for(size_t i=0;i<guitar.size();++i)guitar[i]=static_cast<float>(.3*std::sin(.0288*double(i))*std::exp(-4.*double(i%24000)/24000));
        std::vector<float> left(guitar.size()),right(guitar.size());
        for(size_t offset=0;offset<guitar.size();offset+=128)
            ok(namplivi_process_stereo(e.h,guitar.data()+offset,left.data()+offset,right.data()+offset,static_cast<uint32_t>(std::min<size_t>(128,guitar.size()-offset))));
        const auto telemetry=poll(e.h);
        std::cout<<"IR "<<seconds<<" s stereo 48 kHz: slowest block "<<telemetry.cpuMax*100<<" % of real time, overloads="<<telemetry.overloads<<"\n";
        check(telemetry.faults==0 && telemetry.rtAllocations==0 && telemetry.overloads==0,"the IR plays without fault, allocation or overload");
        double energy=0;for(float v:left)energy+=double(v)*v;
        check(energy>0 && left!=right,"the IR sounds, on both sides");
        if(seconds!=namplivi::IrMaximumSeconds)continue;
        nam["impulseResponse"]=file(seconds*48000+1);ok(namplivi_cancel(e.h,++revision));
        check(submit(e.h,Json::array({nam}),revision)==NAMPLIVI_ERROR,"an IR of the longest duration and a frame refused by the plan");
    }
    std::filesystem::remove_all(folder);
    std::cout<<"PASS stereo IRs of 15 seconds and of the longest duration at 48 kHz\n";
}
}
void irContractTests(const Json& manifest) {irtest::decoder();irtest::trim();irtest::variants();irtest::stage();irtest::integration(manifest);irtest::cabinetLevel(manifest);irtest::longest(manifest);}
