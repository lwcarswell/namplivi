#include "reference.h"
#include <juce_audio_basics/juce_audio_basics.h>
#include <algorithm>

reference::Signal juceReference(const reference::Signal& input,double fs,unsigned channels,const namplivi::NodeParameters& values) {
    juce::Reverb reverb;juce::Reverb::Parameters p;
    p.roomSize=float(values[0]/100);p.damping=float(values[1]/100);
    p.wetLevel=1;p.dryLevel=0;p.width=1;p.freezeMode=0;
    reverb.setParameters(p);reverb.setSampleRate(fs);reverb.reset();
    std::array<std::vector<float>,2> data;
    for(unsigned c=0;c<channels;++c)data[c].assign(input[c].begin(),input[c].end());
    for(size_t offset=0;offset<input[0].size();offset+=256) {
        const int frames=int(std::min<size_t>(256,input[0].size()-offset));
        if(channels==1)reverb.processMono(data[0].data()+offset,frames);
        else reverb.processStereo(data[0].data()+offset,data[1].data()+offset,frames);
    }
    reference::Signal result;
    for(unsigned c=0;c<channels;++c)result[c].assign(data[c].begin(),data[c].end());
    return result;
}
