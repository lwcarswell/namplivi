#pragma once
// Forced include for the NAM translation units and allocation_selftest.cpp
// only. Include CRT declarations first; qualified std::malloc and unqualified
// calls then resolve to our wrappers.
// No change to vendored sources or process-wide CRT patch.
#include <cstdlib>
#ifdef _WIN32
#include <malloc.h>
#endif
#include <new>
void* namplivi_malloc(std::size_t) noexcept;
void* namplivi_calloc(std::size_t, std::size_t) noexcept;
void* namplivi_realloc(void*, std::size_t) noexcept;
void namplivi_free(void*) noexcept;
void* namplivi_aligned_malloc(std::size_t, std::size_t) noexcept;
void namplivi_aligned_free(void*) noexcept;
namespace std { using ::namplivi_malloc; using ::namplivi_calloc; using ::namplivi_realloc; using ::namplivi_free; }
#define malloc namplivi_malloc
#define calloc namplivi_calloc
#define realloc namplivi_realloc
#define free namplivi_free
#define _aligned_malloc namplivi_aligned_malloc
#define _aligned_free namplivi_aligned_free
