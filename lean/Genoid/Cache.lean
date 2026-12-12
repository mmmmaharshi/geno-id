import Genoid.Memo

namespace Genoid.Conditioning

abbrev CacheKey := List Nat × List (Nat × Option Nat)

abbrev Cache := List (CacheKey × Nat)

def frontierKey (fs : List Factor) (order : List Nat) (a : Partial) :
    List (Nat × Option Nat) :=
  (frontier fs order).map (fun v => (v, getAt a v))

def cacheGet (key : CacheKey) : Cache → Option Nat
  | [] => none
  | (k, v) :: rest => if k = key then some v else cacheGet key rest

def cachePut (key : CacheKey) (value : Nat) (cache : Cache) : Cache :=
  (key, value) :: cache

theorem cacheGet_put_same (key : CacheKey) (value : Nat) (cache : Cache) :
    cacheGet key (cachePut key value cache) = some value := by
  simp [cacheGet, cachePut]
  done

theorem cacheGet_put_other (key other : CacheKey) (value : Nat) (cache : Cache)
    (h : other ≠ key) :
    cacheGet key (cachePut other value cache) = cacheGet key cache := by
  simp [cacheGet, cachePut, h]
  done


def CacheBound (cap : Nat) (cache : Cache) : Prop :=
  cache.length ≤ cap

theorem cachePut_bound (cap : Nat) (key : CacheKey) (value : Nat) (cache : Cache)
    (h : cache.length < cap) :
    CacheBound cap (cachePut key value cache) := by
  unfold CacheBound
  simp [cachePut]
  omega
  done

def cachePutBounded (cap : Nat) (key : CacheKey) (value : Nat)
    (cache : Cache) : Cache :=
  if cache.length < cap then cachePut key value cache else cache

theorem cachePutBounded_bound (cap : Nat) (key : CacheKey) (value : Nat)
    (cache : Cache) (h : CacheBound cap cache) :
    CacheBound cap (cachePutBounded cap key value cache) := by
  unfold cachePutBounded
  split
  · apply cachePut_bound
    assumption
  · assumption
  done

theorem cacheGet_bound (cap : Nat) (_key : CacheKey) (cache : Cache)
    (h : CacheBound cap cache) :
    CacheBound cap cache := by
  exact h
  done

end Genoid.Conditioning
