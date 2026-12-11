import Genoid.Cache

namespace Genoid.Conditioning

theorem cacheGet_put (key other : CacheKey) (value : Nat) (cache : Cache) :
    cacheGet other (cachePut key value cache) =
      if key = other then some value else cacheGet other cache := by
  unfold cacheGet cachePut
  by_cases h : key = other
  · simp [h]
  · cases cache with
    | nil => simp [cacheGet, h]
    | cons pair rest =>
      cases pair with
      | mk k v => simp [cacheGet, h]
  done

def CacheSound (d : Nat) (fs : List Factor) (cache : Cache) : Prop :=
  ∀ order key value, cacheGet (order, key) cache = some value →
    ∃ a, frontierKey fs order a = key ∧ value = countFrom d order fs a

theorem cachePut_sound (d : Nat) (fs : List Factor) (cache : Cache)
    (order : List Nat) (key : List (Option Nat)) (value : Nat) (a : Partial)
    (hkey : frontierKey fs order a = key)
    (hval : value = countFrom d order fs a)
    (hc : CacheSound d fs cache) :
    CacheSound d fs (cachePut (order, key) value cache) := by
  intro ord k v hget
  by_cases h : (order, key) = (ord, k)
  · have hget' : value = v := by
      rw [cacheGet_put, if_pos h] at hget
      cases hget
      rfl
    injection h with ho hk
    subst ho
    subst hk
    exact ⟨a, hkey, hget'.symm.trans hval⟩
  · have hget' : cacheGet (ord, k) cache = some v := by
      rw [cacheGet_put, if_neg h] at hget
      exact hget
    exact hc ord k v hget'
  done

end Genoid.Conditioning