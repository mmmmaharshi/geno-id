import Genoid.Bytes

/-!
Allocator allocation-pointer model.

This mirrors one dimension of `InMemoryCounterAllocator::acquire_dimension`
in `crates/genoid/src/dist.rs`, without leases or expiry:

  t0    = max(requested tick, next tick)
  s0    = next counter if t0 == next tick, else 0
  (t,s) = (t0+1, 0) if s0 >= maxPlus, else (t0, s0)
  end   = min(maxPlus, s + block)
  next  = (t, end) if end < maxPlus, else (t+1, 0)

where `maxPlus` is one past the largest counter value. The theorems say the
pointer never moves backwards in lexicographic (tick, counter) order, blocks
stay inside the counter range, and a block at the current tick starts at the
persisted pointer. Together these are the no-reuse invariant: once the
pointer has passed a value, no later block includes it.
-/

/-- One allocation step. Returns ((tick, start, end), (next_tick, next_counter)). -/
def allocNext (maxPlus nextTick nextCounter reqTick block : Nat) :
    (Nat × Nat × Nat) × (Nat × Nat) :=
  let t0 := max reqTick nextTick
  let s0 := if t0 = nextTick then nextCounter else 0
  let ts : Nat × Nat := if s0 >= maxPlus then (t0 + 1, 0) else (t0, s0)
  let e := min maxPlus (ts.2 + block)
  let nxt : Nat × Nat := if e < maxPlus then (ts.1, e) else (ts.1 + 1, 0)
  ((ts.1, ts.2, e), nxt)

theorem alloc_end_le (maxPlus nextTick nextCounter reqTick block : Nat) :
    (allocNext maxPlus nextTick nextCounter reqTick block).1.2.2 <= maxPlus := by
  simp only [allocNext]
  omega
  done

theorem alloc_start_le_end (maxPlus nextTick nextCounter reqTick block : Nat) :
    (allocNext maxPlus nextTick nextCounter reqTick block).1.2.1 <=
      (allocNext maxPlus nextTick nextCounter reqTick block).1.2.2 := by
  simp only [allocNext]
  split <;> split <;> omega
  done

theorem alloc_tick_ge (maxPlus nextTick nextCounter reqTick block : Nat) :
    reqTick <= (allocNext maxPlus nextTick nextCounter reqTick block).1.1 /\
      nextTick <= (allocNext maxPlus nextTick nextCounter reqTick block).1.1 := by
  simp only [allocNext]
  split <;> (try split) <;> (try split) <;> constructor <;> omega
  done

theorem alloc_next_tick_ge (maxPlus nextTick nextCounter reqTick block : Nat) :
    nextTick <= (allocNext maxPlus nextTick nextCounter reqTick block).2.1 := by
  simp only [allocNext]
  split <;> (try split) <;> (try split) <;> omega
  done

theorem alloc_counter_mono_same_tick (maxPlus nextTick nextCounter reqTick block : Nat)
    (h : nextTick = (allocNext maxPlus nextTick nextCounter reqTick block).2.1) :
    nextCounter <= (allocNext maxPlus nextTick nextCounter reqTick block).2.2 := by
  simp only [allocNext] at h ⊢
  split at h <;> (try split at h) <;> (try split at h) <;>
    split <;> (try split) <;> (try split) <;> omega
  done

theorem alloc_start_at_pointer (maxPlus nextTick nextCounter reqTick block : Nat)
    (hreq : reqTick <= nextTick) (hnext : nextCounter < maxPlus) :
    (allocNext maxPlus nextTick nextCounter reqTick block).1.2.1 = nextCounter := by
  simp only [allocNext]
  split <;> (try split) <;> (try split) <;> (try split) <;> dsimp only <;> omega
  done

theorem alloc_golden_first : allocNext 65536 1000 0 1000 10 = ((1000, 0, 10), (1000, 10)) := by
  decide
  done

theorem alloc_golden_ahead : allocNext 65536 1000 10 1005 10 = ((1005, 0, 10), (1005, 10)) := by
  decide
  done

theorem alloc_golden_exhausted :
    allocNext 65536 1000 65530 1000 10 = ((1000, 65530, 65536), (1001, 0)) := by
  decide
  done