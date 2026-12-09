#include "allocation.h"
#include "api.h"
#include <Eigen/Dense>
NAMPLIVI_API int32_t namplivi_allocation_selftest() {
    namplivi::AllocationScope guard;
    void* p = std::malloc(64); p = std::realloc(p,128); std::free(p);
    p = std::calloc(4,32); std::free(p);
    p = _aligned_malloc(64,32); _aligned_free(p);
    void* (*volatile allocate)(std::size_t) = ::operator new;
    void (*volatile release)(void*) noexcept = ::operator delete;
    p=allocate(384);release(p);
    double sum=0;
    { Eigen::MatrixXd m(40,40); m.setOnes(); sum=m.sum(); }
    return namplivi::allocations >= 6 && namplivi::deallocations >= 5 && sum == 1600 ? NAMPLIVI_OK : NAMPLIVI_ERROR;
}
