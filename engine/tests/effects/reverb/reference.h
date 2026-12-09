#pragma once
#include "processing_node.h"
#include <array>
#include <complex>
#include <vector>
namespace reference {
using Signal=std::array<std::vector<double>,2>;
struct Event {size_t frame;namplivi::NodeParameters values;};
std::array<unsigned,12> lengths(double fs,unsigned channel);
Signal recurrence(const Signal&,double fs,unsigned channels,const namplivi::NodeParameters&,const std::vector<Event>&);
std::vector<double> impulse(size_t frames,double fs,unsigned channel,double decay,double damping);
std::complex<double> transfer(double fs,unsigned channel,double decay,double damping,double frequency);
}
