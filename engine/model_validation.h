#pragma once
#include <NAM/wavenet/model.h>
#include "refusal.h"
#include <json.hpp>
#include <cmath>
#include <limits>
#include <stdexcept>
namespace namplivi {
using Json=nlohmann::json;
// Its text, a translation, is looked up even when `b` holds: the checks made per weight or per
// dimension of a list throw themselves instead, so that a valid model costs no lookup per value.
inline void valid(bool b,const std::string& text) { if(!b)throw std::runtime_error(text); }
inline int integer(const Json& j,const char* key,int fallback=1,int maximum=256) {
    if(!j.contains(key))return fallback;
    const auto& v=j.at(key);valid(v.is_number_integer(),npl::tr("NAM dimension not an integer."));
    auto n=v.get<int64_t>();valid(n>=1 && n<=maximum,npl::tr("NAM dimension out of range."));return static_cast<int>(n);
}
inline void boundedConfig(const Json& j,int depth=0) {
    valid(depth<=32,npl::tr("NAM configuration nested too deeply."));
    if(j.is_array()) {
        valid(!j.empty() && j.size()<=256,npl::tr("NAM configuration array empty or too large."));
        for(const auto& v:j)boundedConfig(v,depth+1);
    }else if(j.is_object())for(auto it=j.begin();it!=j.end();++it) {
        const std::string key=it.key();
        const std::string integerKeys="|channels|in_channels|out_channels|input_size|condition_size|head_size|bottleneck|groups|groups_input|groups_input_mixin|num_layers|hidden_size|kernel_size|receptive_field|";
        if(integerKeys.find("|"+key+"|")!=std::string::npos)valid(it.value().is_number_integer(),npl::tr("NAM dimension not an integer."));
        if(key=="dilations" || key=="kernel_sizes") { valid(it.value().is_array(),npl::tr("Invalid NAM dimensions."));for(const auto& n:it.value())if(!n.is_number_integer())throw std::runtime_error(npl::tr("NAM dimension not an integer.")); }
        boundedConfig(it.value(),depth+1);
    }
    else if(j.is_number()) {
        double v=j.get<double>();valid(std::isfinite(v) && std::abs(v)<=1e7,npl::tr("NAM value out of range."));
        if(j.is_number_integer())valid(std::abs(v)<=262144,npl::tr("NAM configuration integer too large."));
    }
}
inline void validateModel(const Json& model) {
    valid(model.is_object(),npl::tr("Invalid NAM document."));
    const auto& c=model.at("config");boundedConfig(c);
    const auto& weights=model.at("weights");valid(weights.is_array() && weights.size()<=8000000,npl::tr("Too many NAM weights."));
    for(const auto& v:weights)if(!(v.is_number() && std::isfinite(v.get<double>()) && std::abs(v.get<double>())<=std::numeric_limits<float>::max()))throw std::runtime_error(npl::tr("NAM weight not finite."));
    const int in=integer(c,"in_channels"),out=integer(c,"out_channels");
    valid(in==1 && out==1,npl::tr("Only mono NAM models are supported."));
    auto architecture=model.at("architecture").get<std::string>();
    uint64_t count=0,memory=0,receptive=0;
    auto conv=[&](int i,int o,int k,bool bias,int g=1)->uint64_t {
        valid(i>0 && i<=512 && o>0 && o<=1024 && k>0 && k<=64 && g>0 && i%g==0 && o%g==0,npl::tr("Invalid NAM dimensions or groups."));
        uint64_t full=uint64_t(i)*o*k;memory+=full;valid(memory<=32000000,npl::tr("NAM memory over budget."));
        return full/g+(bias ? o : 0);
    };
    auto dilation=[&](int i,int k,int d) {
        valid(d>0 && d<=65536 && k>0 && k<=64,npl::tr("Invalid NAM dilation."));
        receptive+=uint64_t(k-1)*d;memory+=uint64_t(i)*(2*uint64_t(k-1)*d+256);
        valid(receptive<=262144 && memory<=32000000,npl::tr("NAM buffers or warm-up over budget."));
    };
    if(architecture=="Linear") {
        int rf=integer(c,"receptive_field",0,65536);valid(rf>0,npl::tr("Receptive field missing."));
        count=rf+(c.at("bias").get<bool>() ? 1 : 0);
    }else if(architecture=="LSTM") {
        int n=integer(c,"num_layers",0,16),h=integer(c,"hidden_size",0),i=integer(c,"input_size",0);
        valid(n>0 && h>0 && i==in,npl::tr("Invalid LSTM dimensions."));
        count=4ULL*h*(i+h)+6ULL*h+uint64_t(n-1)*(8ULL*h*h+6ULL*h)+out*h+out;
    }else if(architecture=="ConvNet") {
        int ch=integer(c,"channels",0),g=integer(c,"groups");bool bn=c.at("batchnorm").get<bool>();
        const auto& ds=c.at("dilations");valid(ds.is_array() && !ds.empty(),npl::tr("ConvNet dilations missing."));
        int previous=in;
        for(const auto& d:ds) {
            valid(d.is_number_integer(),npl::tr("Dilation not an integer."));dilation(previous,2,d.get<int>());
            count+=conv(previous,ch,2,!bn,g);if(bn)count+=4ULL*ch+1;previous=ch;
        }
        count+=conv(ch,out,1,true);
    }else if(architecture=="WaveNet") {
        // The NAM parser eagerly constructs condition_dsp. Exclude nested DSP
        // before using that parser to obtain inert layer parameter values.
        valid(!c.contains("condition_dsp") || c["condition_dsp"].is_null(),npl::tr("WaveNet condition_dsp: validation not available."));
        valid(c.contains("layers") && c["layers"].is_array() && !c["layers"].empty() && c["layers"].size()<=16,npl::tr("Invalid WaveNet layers."));
        auto config=nam::wavenet::parse_config_json(c,-1);
        int previous=in,previousHead=0;
        for(const auto& a:config.layer_array_params) {
            int ch=a.channels,b=a.bottleneck,q=a.condition_size;
            valid(a.input_size==previous && q==in,npl::tr("Inconsistent WaveNet channels."));
            valid(ch>0 && ch<=256 && b>0 && b<=256,npl::tr("WaveNet channels out of range."));
            int s=a.head1x1_params.active ? a.head1x1_params.out_channels : b;
            valid(previousHead==0 || (previousHead==ch && previousHead==s),npl::tr("Incompatible WaveNet summation."));
            count+=conv(a.input_size,ch,1,false);
            valid(!a.dilations.empty(),npl::tr("WaveNet without dilations."));
            for(size_t j=0;j<a.dilations.size();++j) {
                int z=(a.gating_modes[j]==nam::wavenet::GatingMode::NONE ? 1 : 2)*b;
                dilation(ch,a.kernel_sizes[j],a.dilations[j]);
                count+=conv(ch,z,a.kernel_sizes[j],true,a.groups_input)+conv(q,z,1,false,a.groups_input_mixin);
                if(a.layer1x1_params.active)count+=conv(b,ch,1,true,a.layer1x1_params.groups);
                else valid(b==ch && !a._layer1x1_post_film_params.active,npl::tr("Inconsistent WaveNet bottleneck."));
                if(a.head1x1_params.active)count+=conv(b,s,1,true,a.head1x1_params.groups);
                else valid(!a.head1x1_post_film_params.active,npl::tr("FiLM head without a head."));
                auto film=[&](const auto& f,int d) { if(f.active)count+=conv(q,(f.shift ? 2 : 1)*d,1,true,f.groups); };
                film(a.conv_pre_film_params,ch);film(a.conv_post_film_params,z);
                film(a.input_mixin_pre_film_params,q);film(a.input_mixin_post_film_params,z);
                film(a.activation_pre_film_params,z);film(a.activation_post_film_params,b);
                film(a._layer1x1_post_film_params,ch);film(a.head1x1_post_film_params,s);
            }
            count+=conv(s,a.head_size,a.head_kernel_size,a.head_bias);dilation(s,a.head_kernel_size,1);
            previous=ch;previousHead=a.head_size;
        }
        if(config.with_head) {
            valid(config.head_params.has_value(),npl::tr("WaveNet head missing."));const auto& h=*config.head_params;
            valid(h.in_channels==previousHead && !h.kernel_sizes.empty(),npl::tr("Incompatible WaveNet head."));
            int i=h.in_channels;
            for(size_t j=0;j<h.kernel_sizes.size();++j) {int o=j+1==h.kernel_sizes.size()?h.out_channels:h.channels;count+=conv(i,o,h.kernel_sizes[j],true);dilation(i,h.kernel_sizes[j],1);i=o;}
            valid(h.out_channels==1,npl::tr("WaveNet output not mono."));
        }else valid(previousHead==1,npl::tr("WaveNet output not mono."));
        ++count;
    }else throw Reason(npl::tr("NAM architecture without structural validation available: {0}"),{architecture});
    valid(count==weights.size(),npl::tr("Number of NAM weights incompatible with its configuration."));
}
}
