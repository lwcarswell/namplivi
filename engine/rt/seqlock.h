// Seqlock: the writer publishes a value without ever waiting; a reader
// takes a copy and retries if a write came in between. Either side may
// be the audio thread. Single writer, multiple readers.
#pragma once
#include <atomic>
#include <array>
#include "spsc_ring.h"   // for kCacheLine
#include <cstring>
#include <type_traits>

namespace nam::rt {

template <typename T>
class Seqlock
{
  static_assert (std::is_trivially_copyable_v<T>, "Seqlock needs a trivially copyable type");
public:
  // Called by the one writer, audio thread or not.
  // No waiting, no allocation.
  void store (const T& v) noexcept
  {
    std::array<std::uint64_t, wordCount> copy {};
    std::memcpy(copy.data(), &v, sizeof(T));
    const auto s = mSeq.load(); mSeq.store(s + 1);
    for (std::size_t i = 0; i < wordCount; ++i) mData[i].store(copy[i]);
    mSeq.store(s + 2);
  }

  // Called by a reader, audio thread or not. Makes at most maxTries
  // attempts, retrying when a write is in progress or came in between.
  bool load (T& out, int maxTries = 8) const noexcept
  {
    for (int i = 0; i < maxTries; ++i)
    {
      const auto s1 = mSeq.load();
      if (s1 & 1u) continue;                              // write in progress
      std::array<std::uint64_t, wordCount> copy {};
      for (std::size_t j = 0; j < wordCount; ++j) copy[j] = mData[j].load();
      if (mSeq.load() == s1) { std::memcpy(&out, copy.data(), sizeof(T)); return true; }
    }
    return false;                                         // the caller keeps the previous value
  }

private:
  alignas (kCacheLine) mutable std::atomic<std::uint64_t> mSeq { 0 };
  // All shared accesses are SC atomics. An accepted reader falls entirely
  // between two writer sequences in the total order. No concurrent memcpy,
  // and no modification of the caller's last valid sample on failed reads.
  static_assert(std::atomic<std::uint64_t>::is_always_lock_free);
  static constexpr std::size_t wordCount = (sizeof(T) + 7) / 8;
  std::array<std::atomic<std::uint64_t>, wordCount> mData {};
};

} // namespace nam::rt
