#pragma once
#include <cstddef>
namespace namplivi {
inline thread_local bool tracking = false;
inline thread_local unsigned long long allocations = 0, deallocations = 0;
struct AllocationScope {
    AllocationScope() { allocations = deallocations = 0; tracking = true; }
    ~AllocationScope() { tracking = false; }
};
}
