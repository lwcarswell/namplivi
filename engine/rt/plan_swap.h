// Lock-free publication of an immutable plan, and deferred reclamation
// (RCU) of the retired plans.
//
// The rule: the audio thread does ONE acquire read of the plan pointer at the
// start of the block and uses it for the whole block. It allocates nothing,
// destroys nothing, takes no lock. A retired plan is destroyed only once it
// is certain that no callback still holds it: two blocks are enough, because
// a callback may have loaded the old pointer just before the exchange.
#pragma once
#include <atomic>
#include "spsc_ring.h"   // for kCacheLine
#include <cstdint>
#include <memory>
#include <mutex>
#include <vector>

namespace nam::rt {

template <typename Plan>
class PlanSwap
{
public:
  // ---- audio thread side ----
  const Plan* acquire() const noexcept { return mActive.load (std::memory_order_acquire); }

  // To be called at the END of the callback, after the last use of the plan.
  void endBlock() noexcept { mBlocks.fetch_add (1, std::memory_order_release); }

  std::uint64_t blockCount() const noexcept { return mBlocks.load (std::memory_order_acquire); }

  // ---- main thread side ----
  // Publishes a new plan and puts the old one in the retirement queue.
  void publish (std::unique_ptr<Plan> next)
  {
    Plan* raw = next.release();
    Plan* old = mActive.exchange (raw, std::memory_order_acq_rel);
    if (old != nullptr)
    {
      std::lock_guard<std::mutex> lk (mRetiredMutex);   // main thread only
      mRetired.push_back ({ old, mBlocks.load (std::memory_order_acquire) });
    }
  }

  // ---- reclaim thread side (low priority) ----
  // Destroys the plans whose grace period has elapsed. Returns the number destroyed.
  std::size_t reclaim (std::uint64_t graceBlocks = 2)
  {
    std::vector<Plan*> toDelete;
    {
      std::lock_guard<std::mutex> lk (mRetiredMutex);
      const auto now = mBlocks.load (std::memory_order_acquire);
      for (auto it = mRetired.begin(); it != mRetired.end(); )
      {
        if (now >= it->at + graceBlocks) { toDelete.push_back (it->plan); it = mRetired.erase (it); }
        else ++it;
      }
    }
    // Destruction outside the lock: a plan carries heavy nodes (a 400 kB
    // WaveNet), and its destructor must on no account run in the callback.
    for (auto* p : toDelete) delete p;
    return toDelete.size();
  }

  std::size_t pendingRetired() const
  {
    std::lock_guard<std::mutex> lk (mRetiredMutex);
    return mRetired.size();
  }

  ~PlanSwap()
  {
    delete mActive.exchange (nullptr, std::memory_order_acq_rel);
    for (auto& r : mRetired) delete r.plan;
  }

private:
  struct Retired { Plan* plan; std::uint64_t at; };
  alignas (kCacheLine) std::atomic<Plan*> mActive { nullptr };
  alignas (kCacheLine) std::atomic<std::uint64_t> mBlocks { 0 };
  mutable std::mutex mRetiredMutex;
  std::vector<Retired> mRetired;
};

} // namespace nam::rt
