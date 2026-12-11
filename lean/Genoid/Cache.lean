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

end Genoid.Conditioning