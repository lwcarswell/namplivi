#include "state_package.h"
#include "text.h"
#include <juce_cryptography/juce_cryptography.h>
#include <cstring>

namespace npl {
namespace {
using Json=nlohmann::json;
[[noreturn]] void damaged(const std::string& reason) { throw PackageError(fill(tr("Damaged state package: {0}."),{reason})); }
uint32_t u32(const unsigned char* p) { return uint32_t(p[0])|uint32_t(p[1])<<8|uint32_t(p[2])<<16|uint32_t(p[3])<<24; }
uint64_t u64(const unsigned char* p) { return uint64_t(u32(p))|uint64_t(u32(p+4))<<32; }
bool fingerprint(const std::string& text) {
    return text.size()==64 && text.find_first_not_of("0123456789abcdefABCDEF")==std::string::npos;
}
std::string lower(std::string text) { for(auto& c:text)c=static_cast<char>(std::tolower(static_cast<unsigned char>(c)));return text; }
std::string sha256(const std::string& bytes) {
    return juce::SHA256(bytes.data(),bytes.size()).toHexString().toStdString();
}
template<class F> void eachAsset(Json& plan,F&& visit) {
    if(!plan.is_array())return;
    for(auto& node:plan) {
        if(!node.is_object())continue;
        for(const char* key:{"model","impulseResponse"})
            if(node.contains(key) && node[key].is_object())visit(node[key]);
        if(node.contains("children"))eachAsset(node["children"],visit);
    }
}
}

State readState(const void* data,size_t size) {
    const auto* bytes=static_cast<const unsigned char*>(data);
    if(!bytes || size<20 || std::memcmp(bytes,"NPLVSTAT",8)!=0)damaged(tr("this is not a Namplivi state"));
    const auto format=u32(bytes+8);
    if(format!=StateFormat)
        throw PackageError(fill(tr("Namplivi state in format {0}: this plugin reads format {1}."),{std::to_string(format),std::to_string(StateFormat)}));
    const auto length=u64(bytes+12);
    if(length>MaximumBodyBytes)damaged(tr("announced size out of bounds"));
    juce::MemoryInputStream source(bytes+20,size-20,false);
    juce::GZIPDecompressorInputStream decompressor(&source,false,juce::GZIPDecompressorInputStream::zlibFormat,static_cast<juce::int64>(length));
    std::string body(static_cast<size_t>(length),'\0');
    size_t read=0;
    while(read<body.size()) {
        const auto count=decompressor.read(body.data()+read,static_cast<int>(std::min<size_t>(body.size()-read,1<<20)));
        if(count<=0)break;
        read+=static_cast<size_t>(count);
    }
    char extra=0;
    if(read!=body.size() || decompressor.read(&extra,1)!=0)damaged(tr("content truncated or altered"));
    if(body.size()<4)damaged(tr("manifest missing"));
    const auto manifestLength=u32(reinterpret_cast<const unsigned char*>(body.data()));
    if(manifestLength>MaximumManifestBytes || manifestLength>body.size()-4)damaged(tr("manifest size"));
    Json manifest;
    try {manifest=Json::parse(body.begin()+4,body.begin()+4+manifestLength);}
    catch(const std::exception&) {damaged(tr("manifest unreadable"));}
    if(!manifest.is_object())damaged(tr("manifest unreadable"));
    State state;
    auto text=[&](const char* key) {
        if(!manifest.contains(key) || !manifest[key].is_string())damaged(fill(tr("manifest without {0}"),{key}));
        return manifest[key].get<std::string>();
    };
    state.instance=text("instance");state.name=text("name");
    const auto mode=text("inputMode");
    if(mode=="average")state.inputMode=InputMode::Average;
    else if(mode=="left")state.inputMode=InputMode::Left;
    else if(mode=="right")state.inputMode=InputMode::Right;
    else if(mode=="dualMono")state.inputMode=InputMode::DualMono;
    else damaged(tr("unknown input mode"));
    if(!manifest.contains("plan") || !manifest["plan"].is_array())damaged(tr("manifest without a plan"));
    state.plan=manifest["plan"];
    if(!manifest.contains("files") || !manifest["files"].is_array())damaged(tr("manifest without files"));
    size_t offset=4+manifestLength;
    for(const auto& file:manifest["files"]) {
        if(!file.is_object() || !file.contains("sha256") || !file["sha256"].is_string() || !fingerprint(file["sha256"].get<std::string>()))
            damaged(tr("invalid file fingerprint"));
        if(!file.contains("size") || !file["size"].is_number_unsigned())damaged(tr("invalid file size"));
        const auto declared=lower(file["sha256"].get<std::string>());
        const auto fileSize=file["size"].get<uint64_t>();
        if(fileSize>body.size()-offset)damaged(tr("files truncated"));
        for(const auto& known:state.files)if(known.sha256==declared)damaged(tr("duplicate file"));
        StateFile entry{declared,body.substr(offset,static_cast<size_t>(fileSize))};
        offset+=static_cast<size_t>(fileSize);
        if(lower(sha256(entry.bytes))!=declared)damaged(tr("a file does not match its fingerprint"));
        state.files.push_back(std::move(entry));
    }
    if(offset!=body.size())damaged(tr("length of the files"));
    eachAsset(state.plan,[&](Json& asset) {
        if(!asset.contains("sha256") || !asset["sha256"].is_string())damaged(tr("file of the plan without a fingerprint"));
        const auto wanted=lower(asset["sha256"].get<std::string>());
        bool found=false;for(const auto& file:state.files)found|=file.sha256==wanted;
        if(!found)damaged(tr("a file of the plan is missing"));
    });
    return state;
}

Json planInCache(const State& state,const juce::File& cache) {
    if(!cache.createDirectory())throw PackageError(fill(tr("Cache folder inaccessible: {0}"),{cache.getFullPathName().toStdString()}));
    for(const auto& file:state.files) {
        const auto target=cache.getChildFile(file.sha256);
        if(target.existsAsFile() && static_cast<size_t>(target.getSize())==file.bytes.size()) {
            juce::MemoryBlock present;
            if(target.loadFileAsData(present) && lower(sha256(std::string(static_cast<const char*>(present.getData()),present.getSize())))==file.sha256)continue;
        }
        const auto temporary=target.getNonexistentSibling(false).withFileExtension("tmp");
        if(!temporary.replaceWithData(file.bytes.data(),file.bytes.size()) || !temporary.moveFileTo(target)) {
            temporary.deleteFile();
            throw PackageError(fill(tr("Cannot write to the cache: {0}"),{target.getFullPathName().toStdString()}));
        }
    }
    Json plan=state.plan;
    eachAsset(plan,[&](Json& asset) {
        asset["path"]=cache.getChildFile(lower(asset["sha256"].get<std::string>())).getFullPathName().toStdString();
    });
    return plan;
}

}
