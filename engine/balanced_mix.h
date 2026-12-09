#pragma once
#include <algorithm>

namespace namplivi {
// The balanced dry/wet law of the delay, the reverb, the compressor and the convolution, m in 0..1:
// y=min(1,2-2m)*dry+min(1,2m)*wet. Up to .5 the dry stays whole, from .5 the wet does; 0 and 1 give
// the dry and the wet exactly, whatever the other side holds.
inline double balancedMix(double dry,double wet,double m) noexcept {
    return m==0 ? dry : m==1 ? wet : std::min(1.,2-2*m)*dry+std::min(1.,2*m)*wet;
}
}
