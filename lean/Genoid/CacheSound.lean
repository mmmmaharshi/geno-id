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
    ∃ a, frontierKey fs order a = key ∧
      order.Nodup ∧
      OrderedNone order a ∧
      AssignedOutside order a ∧
      (∀ w, w ∈ order → w < a.length) ∧
      factorsOK fs a = true ∧
      value = countFrom d order fs a

theorem cachePut_sound (d : Nat) (fs : List Factor) (cache : Cache)
    (order : List Nat) (key : List (Nat × Option Nat)) (value : Nat) (a : Partial)
    (hkey : frontierKey fs order a = key)
    (hval : value = countFrom d order fs a)
    (hnd : order.Nodup)
    (hord : OrderedNone order a)
    (hass : AssignedOutside order a)
    (hbound : ∀ w, w ∈ order → w < a.length)
    (hcons : factorsOK fs a = true)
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
    exact ⟨a, hkey, hnd, hord, hass, hbound, hcons, hget'.symm.trans hval⟩
  · have hget' : cacheGet (ord, k) cache = some v := by
      rw [cacheGet_put, if_neg h] at hget
      exact hget
    exact hc ord k v hget'
  done


theorem frontierKey_agree (fs : List Factor) (order : List Nat) (a b : Partial)
    (h : frontierKey fs order a = frontierKey fs order b) :
    FrontierAgree fs order a b := by
  intro v hv
  have hmap : (frontier fs order).map (fun w => (w, getAt a w)) =
      (frontier fs order).map (fun w => (w, getAt b w)) := by
    simpa [frontierKey] using h
  exact congrArg Prod.snd (List.map_inj_left.mp hmap v hv)
  done


theorem cacheGet_sound (d : Nat) (fs : List Factor) (cache : Cache)
    (hc : CacheSound d fs cache) (order : List Nat) (a : Partial) (v : Nat)
    (hord : OrderedNone order a)
    (hass : AssignedOutside order a)
    (hbound : ∀ w, w ∈ order → w < a.length)
    (hcons : factorsOK fs a = true)
    (hget : cacheGet (order, frontierKey fs order a) cache = some v) :
    v = countFrom d order fs a := by
  obtain ⟨a0, hkey, hnd0, hord0, hass0, hbound0, hcons0, hval⟩ :=
    hc order (frontierKey fs order a) v hget
  rw [hval]
  apply countFrom_frontier_congr d order fs a0 a hnd0 hbound0 hbound hord0 hord hass0 hass hcons0 hcons
  apply frontierKey_agree
  exact hkey
  done


theorem cachePutBounded_sound (cap : Nat) (d : Nat) (fs : List Factor) (cache : Cache)
    (order : List Nat) (key : List (Nat × Option Nat)) (value : Nat) (a : Partial)
    (hkey : frontierKey fs order a = key)
    (hval : value = countFrom d order fs a)
    (hnd : order.Nodup)
    (hord : OrderedNone order a)
    (hass : AssignedOutside order a)
    (hbound : ∀ w, w ∈ order → w < a.length)
    (hcons : factorsOK fs a = true)
    (hc : CacheSound d fs cache) :
    CacheSound d fs (cachePutBounded cap (order, key) value cache) := by
  unfold cachePutBounded
  split
  · exact cachePut_sound d fs cache order key value a hkey hval hnd hord hass hbound hcons hc
  · exact hc
  done

end Genoid.Conditioning
