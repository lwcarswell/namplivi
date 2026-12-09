#include "allocation.h"
#include <cstdlib>
#include <malloc.h>
#include <new>
void* namplivi_malloc(std::size_t n) noexcept { if (namplivi::tracking) ++namplivi::allocations; return std::malloc(n); }
void* namplivi_calloc(std::size_t n, std::size_t s) noexcept { if (namplivi::tracking) ++namplivi::allocations; return std::calloc(n,s); }
void* namplivi_realloc(void* p, std::size_t n) noexcept { if (namplivi::tracking) ++namplivi::allocations; return std::realloc(p,n); }
void namplivi_free(void* p) noexcept { if (namplivi::tracking && p) ++namplivi::deallocations; std::free(p); }
void* namplivi_aligned_malloc(std::size_t n, std::size_t a) noexcept { if (namplivi::tracking) ++namplivi::allocations; return _aligned_malloc(n,a); }
void namplivi_aligned_free(void* p) noexcept { if (namplivi::tracking && p) ++namplivi::deallocations; _aligned_free(p); }
void* operator new(std::size_t n) { if (auto p=namplivi_malloc(n ? n : 1)) return p; throw std::bad_alloc(); }
void* operator new[](std::size_t n) { return ::operator new(n); }
void* operator new(std::size_t n, const std::nothrow_t&) noexcept { return namplivi_malloc(n ? n : 1); }
void* operator new[](std::size_t n, const std::nothrow_t& t) noexcept { return ::operator new(n,t); }
void* operator new(std::size_t n, std::align_val_t a) { if(auto p=namplivi_aligned_malloc(n ? n : 1, static_cast<std::size_t>(a))) return p; throw std::bad_alloc(); }
void* operator new[](std::size_t n, std::align_val_t a) { return ::operator new(n,a); }
void* operator new(std::size_t n, std::align_val_t a, const std::nothrow_t&) noexcept { return namplivi_aligned_malloc(n ? n : 1, static_cast<std::size_t>(a)); }
void* operator new[](std::size_t n, std::align_val_t a, const std::nothrow_t& t) noexcept { return ::operator new(n,a,t); }
void operator delete(void* p) noexcept { namplivi_free(p); }
void operator delete[](void* p) noexcept { namplivi_free(p); }
void operator delete(void* p, std::size_t) noexcept { namplivi_free(p); }
void operator delete[](void* p, std::size_t) noexcept { namplivi_free(p); }
void operator delete(void* p, const std::nothrow_t&) noexcept { namplivi_free(p); }
void operator delete[](void* p, const std::nothrow_t&) noexcept { namplivi_free(p); }
void operator delete(void* p, std::align_val_t) noexcept { namplivi_aligned_free(p); }
void operator delete[](void* p, std::align_val_t) noexcept { namplivi_aligned_free(p); }
void operator delete(void* p, std::size_t, std::align_val_t) noexcept { namplivi_aligned_free(p); }
void operator delete[](void* p, std::size_t, std::align_val_t) noexcept { namplivi_aligned_free(p); }
void operator delete(void* p, std::align_val_t, const std::nothrow_t&) noexcept { namplivi_aligned_free(p); }
void operator delete[](void* p, std::align_val_t, const std::nothrow_t&) noexcept { namplivi_aligned_free(p); }
