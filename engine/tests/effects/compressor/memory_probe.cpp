#include "memory_probe.h"
#include <algorithm>
#include <cstdint>
#include <cstdlib>
#include <new>
namespace {
struct Header {void* raw;size_t bytes;};
void* allocate(size_t bytes,size_t alignment) {
    if(compressorprobe::failAfter==0)throw std::bad_alloc();
    if(compressorprobe::failAfter!=std::numeric_limits<size_t>::max())--compressorprobe::failAfter;
    alignment=std::max(alignment,alignof(std::max_align_t));
    if(bytes>std::numeric_limits<size_t>::max()-sizeof(Header)-alignment)throw std::bad_alloc();
    void* raw=std::malloc(std::max<size_t>(1,bytes)+sizeof(Header)+alignment);
    if(!raw)throw std::bad_alloc();
    uintptr_t address=(reinterpret_cast<uintptr_t>(raw)+sizeof(Header)+alignment-1)&~uintptr_t(alignment-1);
    auto* header=reinterpret_cast<Header*>(address)-1;header->raw=raw;header->bytes=bytes;
    compressorprobe::live+=bytes;compressorprobe::peak=std::max(compressorprobe::peak,compressorprobe::live);++compressorprobe::allocations;
    return reinterpret_cast<void*>(address);
}
void release(void* pointer) noexcept {
    if(!pointer)return;
    const auto header=*(reinterpret_cast<Header*>(pointer)-1);
    compressorprobe::live-=header.bytes;++compressorprobe::deallocations;std::free(header.raw);
}
}
void* operator new(size_t n){return allocate(n,alignof(std::max_align_t));}
void* operator new[](size_t n){return ::operator new(n);}
void* operator new(size_t n,std::align_val_t a){return allocate(n,static_cast<size_t>(a));}
void* operator new[](size_t n,std::align_val_t a){return ::operator new(n,a);}
void* operator new(size_t n,const std::nothrow_t&) noexcept {try{return ::operator new(n);}catch(...){return nullptr;}}
void* operator new[](size_t n,const std::nothrow_t& t) noexcept {return ::operator new(n,t);}
void* operator new(size_t n,std::align_val_t a,const std::nothrow_t&) noexcept {try{return ::operator new(n,a);}catch(...){return nullptr;}}
void* operator new[](size_t n,std::align_val_t a,const std::nothrow_t& t) noexcept {return ::operator new(n,a,t);}
void operator delete(void* p) noexcept {release(p);}
void operator delete[](void* p) noexcept {release(p);}
void operator delete(void* p,size_t) noexcept {release(p);}
void operator delete[](void* p,size_t) noexcept {release(p);}
void operator delete(void* p,std::align_val_t) noexcept {release(p);}
void operator delete[](void* p,std::align_val_t) noexcept {release(p);}
void operator delete(void* p,size_t,std::align_val_t) noexcept {release(p);}
void operator delete[](void* p,size_t,std::align_val_t) noexcept {release(p);}
void operator delete(void* p,const std::nothrow_t&) noexcept {release(p);}
void operator delete[](void* p,const std::nothrow_t&) noexcept {release(p);}
void operator delete(void* p,std::align_val_t,const std::nothrow_t&) noexcept {release(p);}
void operator delete[](void* p,std::align_val_t,const std::nothrow_t&) noexcept {release(p);}
