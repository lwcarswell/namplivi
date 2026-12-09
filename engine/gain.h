#pragma once
#include <algorithm>
#include <cmath>

namespace namplivi {
// Audio-thread owned. New targets continue from the coefficient actually reached.
class SmoothedGain {
    double current=1, target=1, increment=0;
    int remaining=0, duration=240;
public:
    SmoothedGain(double initial, double rate):current(initial),target(initial),duration(static_cast<int>(std::ceil(rate*.005))) {}
    void setTarget(double value) noexcept {
        if(value==target) return;
        target=value;remaining=duration;increment=(target-current)/remaining;
    }
    void process(const double* input,double* output,int frames) noexcept {
        for(int i=0;i<frames;++i) {
            output[i]=input[i]*next();
        }
    }
    double next() noexcept {
        if(remaining>0) { current+=increment;if(--remaining==0)current=target; }
        return current;
    }
};
}
