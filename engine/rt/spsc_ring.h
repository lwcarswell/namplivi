// Lock-free SPSC ring: a single producer, a single consumer.
// The audio side never blocks and never allocates.
#pragma once
#include <atomic>
#include <cstddef>
#include <vector>
#include <new>

namespace nam::rt {

#if defined(__cpp_lib_hardware_interference_size)
inline constexpr std::size_t kCacheLine = std::hardware_destructive_interference_size;
#else
inline constexpr std::size_t kCacheLine = 64;
#endif

template <typename T>
class SpscRing
{
public:
  // capacity must be a power of two; one slot stays empty to tell
  // "full" from "empty" without an extra counter.
  explicit SpscRing (std::size_t capacityPow2)
    : mMask (capacityPow2 - 1), mBuf (capacityPow2)
  {
    // All the allocation happens here, never in steady state.
  }

  bool push (const T& v) noexcept          // producer only
  {
    const auto w = mWrite.load (std::memory_order_relaxed);
    const auto next = (w + 1) & mMask;
    if (next == mRead.load (std::memory_order_acquire))
      return false;                        // full: the caller decides what to do
    mBuf[w] = v;
    mWrite.store (next, std::memory_order_release);
    return true;
  }

  bool pop (T& out) noexcept               // consumer only
  {
    const auto r = mRead.load (std::memory_order_relaxed);
    if (r == mWrite.load (std::memory_order_acquire))
      return false;                        // empty
    out = mBuf[r];
    mRead.store ((r + 1) & mMask, std::memory_order_release);
    return true;
  }

  std::size_t capacity() const noexcept { return mMask; }

private:
  const std::size_t mMask;
  std::vector<T> mBuf;
  alignas (kCacheLine) std::atomic<std::size_t> mWrite { 0 };
  alignas (kCacheLine) std::atomic<std::size_t> mRead  { 0 };
};

} // namespace nam::rt
