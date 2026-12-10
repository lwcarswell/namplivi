#pragma once
// The tests read and set the floating-point environment as x64's MXCSR, through _mm_getcsr and
// _mm_setcsr. On x64 these are the processor's own. On ARM64 (Apple silicon) the same calls are
// given here, over FPCR and FPSR: the MXCSR bits the tests use mean the same there.
//   FTZ 0x8000 and DAZ 0x0040  <->  FPCR.FZ (bit 24), which does both.
//   RC 0x6000: 00 nearest, 01 down, 10 up, 11 zero  <->  FPCR.RMode (bits 22-23): 00, 10, 01, 11.
//   Flags IE DE ZE OE UE PE (bits 0-5)  <->  FPSR IOC IDC DZC OFC UFC IXC.
//   Exception masks 0x1f80: always read as set; ARM64 traps no exception here.
#if defined(__x86_64__) || defined(_M_X64)
#include <immintrin.h>
#elif defined(__aarch64__)
#include <cstdint>
namespace namplivi_float_csr {
inline uint64_t fpcr() { uint64_t v; asm volatile("mrs %0, fpcr" : "=r"(v)); return v; }
inline uint64_t fpsr() { uint64_t v; asm volatile("mrs %0, fpsr" : "=r"(v)); return v; }
// MXCSR flag bit, FPSR bit.
constexpr unsigned Flags[6][2]={{0,0},{1,7},{2,1},{3,2},{4,3},{5,4}};
}
inline unsigned _mm_getcsr() noexcept {
    using namespace namplivi_float_csr;
    const uint64_t control=fpcr(),status=fpsr();
    unsigned csr=0x1f80u;
    if(control & (1ull<<24))csr|=0x8040u;
    switch((control>>22)&3u) { case 1: csr|=0x4000u;break; case 2: csr|=0x2000u;break; case 3: csr|=0x6000u;break; default: break; }
    for(const auto& f:Flags)if(status & (1ull<<f[1]))csr|=1u<<f[0];
    return csr;
}
inline void _mm_setcsr(unsigned csr) noexcept {
    using namespace namplivi_float_csr;
    uint64_t control=fpcr() & ~((1ull<<24) | (3ull<<22));
    if(csr & 0x8040u)control|=1ull<<24;
    switch((csr>>13)&3u) { case 1: control|=2ull<<22;break; case 2: control|=1ull<<22;break; case 3: control|=3ull<<22;break; default: break; }
    uint64_t status=fpsr() & ~uint64_t(0x9f);
    for(const auto& f:Flags)if(csr & (1u<<f[0]))status|=1ull<<f[1];
    asm volatile("msr fpcr, %0" :: "r"(control));
    asm volatile("msr fpsr, %0" :: "r"(status));
}
inline void _mm_pause() noexcept { asm volatile("yield"); }
#else
#error "The tests read the floating-point environment of x64 and ARM64 processors only."
#endif
