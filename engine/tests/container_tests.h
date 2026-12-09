// A slimmable container holds several sizes of one model. The engine loads the
// size the plan names and never swaps sizes while audio runs.
namespace containertest {
void sizes(const Json& manifest) {
    std::cout<<"TEST slimmable container: named size, default size, inherited metadata\n";
    Handle e;ok(namplivi_offline(e.h,48000,160));
    const auto container=asset(manifest,"container");
    load(e.h,Json::array({node(container)}),1);ok(namplivi_mute(e.h,0));
    near(render(e.h,std::vector<float>(1024,.2f)).back(),.1f,"the default size is the largest one");
    auto snapshot=namoutputtest::info(e.h);
    check(snapshot["nodes"][0]["normalization"]["loudnessDb"]==-26.5,"largest size carries the loudness it declares");
    check(snapshot["nodes"][0]["inputLevelDbu"]==static_cast<double>(14.76f),"calibration declared once by the container reaches the size");
    auto small=container;small["submodel"]=0;
    load(e.h,Json::array({node(small)}),2);ok(namplivi_mute(e.h,0));
    near(render(e.h,std::vector<float>(1024,.2f)).back(),.05f,"the named size is the one that renders");
    snapshot=namoutputtest::info(e.h);
    check(snapshot["nodes"][0]["normalization"]["loudnessDb"]==-24.5,"each size publishes its own loudness");
    check(snapshot["nodes"][0]["inputLevelDbu"]==static_cast<double>(14.76f),"a size's own metadata does not drop inherited calibration");
    auto largest=container;largest["submodel"]=1;
    load(e.h,Json::array({node(largest)}),3);ok(namplivi_mute(e.h,0));
    near(render(e.h,std::vector<float>(1024,.2f)).back(),.1f,"naming the largest size matches the default");
    check(poll(e.h).rtAllocations==0,"container sizes render allocation free");
    auto reject=[&](Json model,const char* reason,const char* fragment) {
        ok(namplivi_cancel(e.h,10));check(submit(e.h,Json::array({node(model)}),10)==NAMPLIVI_ERROR,reason);
        check(lastError().find(fragment)!=std::string::npos,reason);
    };
    auto beyond=container;beyond["submodel"]=2;reject(beyond,"size beyond the container refused","does not exist");
    auto negative=container;negative["submodel"]=-1;reject(negative,"negative size refused","does not exist");
    auto fractional=container;fractional["submodel"]=.5;reject(fractional,"fractional size refused","Invalid NAM model variant");
    auto plain=asset(manifest,"half-scale");plain["submodel"]=0;
    reject(plain,"a size named on a model without sizes is refused","offers no size variants");
    reject(asset(manifest,"slimmable_wavenet"),"slimmable layers stay refused","shared exchange");
}
void published(const Json& manifest) {
    std::cout<<"TEST published A2 container prepares and renders\n";
    Handle e;ok(namplivi_offline(e.h,48000,160));
    load(e.h,Json::array({node(asset(manifest,"A2"))}),1);ok(namplivi_mute(e.h,0));
    std::vector<float> tone(24000);for(size_t i=0;i<tone.size();++i)tone[i]=.1f*std::sin(i*.031);
    const auto wet=render(e.h,tone,{1,97,8192,257,13});
    check(std::all_of(wet.begin(),wet.end(),[](float f){return std::isfinite(f);}),"A2 output stays finite");
    check(std::any_of(wet.begin()+2000,wet.end(),[](float f){return std::abs(f)>1e-5f;}),"A2 actually renders sound");
    const auto telemetry=poll(e.h);
    check(telemetry.rtAllocations==0 && telemetry.faults==0,"A2 renders allocation free and without faults");
    const auto snapshot=namoutputtest::info(e.h);
    check(snapshot["nodes"][0]["modelSha256"]==manifest["A2"]["sha256"],"the published hash identifies the whole container file");
}
}
void containerTests(const Json& manifest) { containertest::sizes(manifest);containertest::published(manifest); }
