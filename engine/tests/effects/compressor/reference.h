#pragma once
#include "processing_node.h"
#include <array>
#include <cstddef>
#include <vector>
namespace reference {
using Signal=std::array<std::vector<double>,2>;
struct Event {size_t frame;namplivi::NodeParameters values;};
struct Result {Signal output,tolerance;std::vector<double> envelope;};
// Separate affine coefficient schedules and constant-detector product solution.
// Domain: finite input amplitudes <=1; valid compressor parameters and sample rate.
// Extreme inputs have a separate logarithmic/relative oracle in the test bank.
// long double is NOT claimed to exceed double precision on Windows clang-cl.
Result closedSegments(const Signal&,double rate,unsigned channels,const namplivi::NodeParameters&,const std::vector<Event>&);
double staticDb(double inputDb,const namplivi::NodeParameters&);
double risingEnvelope(double amplitude,double rate,double milliseconds,size_t frames);
double descendingEnvelope(double previous,double amplitude,double rate,double milliseconds,size_t frames);
}
