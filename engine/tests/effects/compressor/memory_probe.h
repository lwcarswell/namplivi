#pragma once
#include <cstddef>
#include <limits>
namespace compressorprobe {
inline thread_local size_t live=0,peak=0,allocations=0,deallocations=0;
inline thread_local size_t failAfter=std::numeric_limits<size_t>::max();
// Requested live heap bytes on this thread. Header bookkeeping is excluded.
// Set baseline/peak before the real factory, with fixture storage already made.
}
