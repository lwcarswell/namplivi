#include "parameter_state.h"
#include "rt/seqlock.h"
#include "gain.h"
#include <atomic>
#include <cmath>
#include <iostream>
#include <thread>
#include <vector>

int main() {
    nam::rt::Seqlock<namplivi::ParameterFrame> mailbox;
    namplivi::ParameterFrame initial{};for(auto& node:initial.nodes)node.fill(1);mailbox.store(initial);
    std::atomic<bool> start=false,done=false;std::atomic<unsigned> faults=0;
    std::vector<std::thread> readers;
    for(int reader=0;reader<4;++reader)readers.emplace_back([&] {
        namplivi::ParameterFrame value=initial;
        while(!start.load(std::memory_order_acquire))std::this_thread::yield();
        do {
            const auto before=value;
            if(mailbox.load(value,2)) {
                for(const auto& node:value.nodes)for(double valueInNode:node)if(valueInNode!=double(value.sequence+1))++faults;
                if(value.sequence<before.sequence)++faults;
            } else if(value.sequence!=before.sequence || value.nodes!=before.nodes)++faults;
        } while(!done.load(std::memory_order_acquire));
    });
    start.store(true,std::memory_order_release);
    for(uint64_t i=1;i<=250000;++i) {
        namplivi::ParameterFrame frame{};frame.sequence=i;for(auto& node:frame.nodes)node.fill(double(i+1));mailbox.store(frame);
    }
    done.store(true,std::memory_order_release);for(auto& reader:readers)reader.join();
    namplivi::ParameterFrame final{};
    if(!mailbox.load(final,2) || final.sequence!=250000)++faults;
    const auto before=final;
    if(mailbox.load(final,0) || final.sequence!=before.sequence || final.nodes!=before.nodes)++faults;
    // Exercise the real smoother at supported sample-rate boundaries and retarget before completion.
    for(double rate:{8000,44100,48000,192000}) {
        namplivi::SmoothedGain smooth(1,rate);smooth.setTarget(.5);
        const int duration=static_cast<int>(std::ceil(rate*.005));
        std::vector<double> in(duration,1),out(duration);
        smooth.process(in.data(),out.data(),duration);
        if(!(out.front()<1 && out.front()>.49) || out.back()!=.5)++faults;
        for(int i=1;i<duration;++i)if(out[i]>out[i-1] || !std::isfinite(out[i]))++faults;
        smooth.setTarget(1);smooth.process(in.data(),out.data(),duration/2);
        const double reached=out[duration/2-1];smooth.setTarget(.25);smooth.process(in.data(),out.data(),1);
        if(!(out[0]<reached && out[0]>.25))++faults;
    }
    std::cout<<"Parameter mailbox: 250000 publications, 4 readers, 32 nodes x32 coherent values, bounded failed read unchanged; smoother 4 rates; failures="<<faults.load()<<"\n";
    return faults==0 ? 0 : 1;
}
