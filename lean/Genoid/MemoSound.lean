import Genoid.Fold

namespace Genoid.Conditioning

theorem countMemoRaw_sound (fuel : Nat) (d : Nat) (order : List Nat)
    (fs : List Factor) (a : Partial) (cache : Cache)
    (hfuel : fuel = order.length)
    (hnd : order.Nodup)
    (hord : OrderedNone order a)
    (hass : AssignedOutside order a)
    (hbound : ∀ w, w ∈ order → w < a.length)
    (hcons : factorsOK fs a = true)
    (hcache : CacheSound d fs cache) :
    ∃ c', countMemoRaw fuel d order fs a cache = (countFrom d order fs a, c') ∧
      CacheSound d fs c' := by
  induction fuel generalizing order a cache with
  | zero =>
    have hnil : order = [] := List.eq_nil_of_length_eq_zero (by omega)
    subst hnil
    refine ⟨cache, ?_, hcache⟩
    simp [countMemoRaw, countFrom, hcons]
  | succ n ih =>
    cases order with
    | nil => simp at hfuel
    | cons v rest =>
      have hnd_rest : rest.Nodup := (List.nodup_cons.mp hnd).2
      have hvrest : v ∉ rest := (List.nodup_cons.mp hnd).1
      have hv : v ∈ v :: rest := by simp
      have hord_rest : OrderedNone rest a := by
        intro w hw; exact hord w (by simp [hw])
      have hbound_rest : ∀ w, w ∈ rest → w < a.length := by
        intro w hw; exact hbound w (by simp [hw])
      have hlen : n = rest.length := by simpa using hfuel
      let f : Nat → Cache → Nat × Cache :=
        fun x c => countMemoRaw n d rest fs (setAt a v x) c
      let g : Nat → Nat := fun x => countFrom d rest fs (setAt a v x)
      have hfold : ∀ x, x ∈ List.range d → ∀ c, CacheSound d fs c →
          ∃ c', f x c = (g x, c') ∧ CacheSound d fs c' := by
        intro x _ c hc
        by_cases hcx : factorsOK fs (setAt a v x) = true
        · have hord' : OrderedNone rest (setAt a v x) := by
            intro w hw
            have hwv : v ≠ w := by
              intro hvw; apply hvrest; simpa [hvw] using hw
            rw [getAt_setAt_ne a v w x hwv]
            exact hord w (by simp [hw])
          have hass' : AssignedOutside rest (setAt a v x) := by
            intro w hw
            by_cases hwv : w = v
            · subst w
              rw [getAt_setAt_same a v x (hbound v hv)]
              simp
            · have hwv' : v ≠ w := Ne.symm hwv
              rw [getAt_setAt_ne a v w x hwv']
              apply hass w
              intro hmem
              rcases List.mem_cons.mp hmem with h | h
              · exact hwv h
              · exact hw h
          have hbound' : ∀ w, w ∈ rest → w < (setAt a v x).length := by
            intro w hw
            rw [setAt_length]
            exact hbound w (by simp [hw])
          exact ih rest (setAt a v x) c (by omega) hnd_rest hord' hass' hbound' hcx hc
        · have hfalse : factorsOK fs (setAt a v x) = false := by
            cases h : factorsOK fs (setAt a v x) <;> simp_all
          have hzero : countFrom d rest fs (setAt a v x) = 0 := by
            unfold countFrom
            rw [hfalse]
            simp
          refine ⟨c, ?_, hc⟩
          change countMemoRaw n d rest fs (setAt a v x) c =
            (countFrom d rest fs (setAt a v x), c)
          rw [hzero]
          cases n <;> simp [countMemoRaw, hfalse]
      obtain ⟨c', hfold_run, hc'⟩ :=
        foldMemo_sound d fs f g (List.range d) (0, cache) hcache hfold
      cases hget : cacheGet (v :: rest, frontierKey fs (v :: rest) a) cache with
      | some cached =>
        have hcached : cached = countFrom d (v :: rest) fs a :=
          cacheGet_sound d fs cache hcache (v :: rest) a cached hord hass hbound hcons hget
        refine ⟨cache, ?_, hcache⟩
        rw [← hcached]
        simp [countMemoRaw, hcons, hget]
      | none =>
        have hsum : countFrom d (v :: rest) fs a =
            ((List.range d).map g).sum := by
          unfold countFrom
          rw [hcons]
          rfl
        let key : CacheKey := (v :: rest, frontierKey fs (v :: rest) a)
        let total : Nat := ((List.range d).map g).sum
        refine ⟨cachePut key total c', ?_, ?_⟩
        · rw [hsum]
          simp only [f, g] at hfold_run
          simp [countMemoRaw, hcons, hget, hfold_run, key, total, Nat.zero_add, g]
        · apply cachePut_sound d fs c' (v :: rest) (frontierKey fs (v :: rest) a) total a
          · rfl
          · rw [hsum]
          · exact hnd
          · exact hord
          · exact hass
          · exact hbound
          · exact hcons
          · exact hc'
  done


theorem cacheSound_nil (d : Nat) (fs : List Factor) : CacheSound d fs [] := by
  intro order key value hget
  simp [cacheGet] at hget
  done

theorem countMemoRaw_eq (d : Nat) (order : List Nat) (fs : List Factor) (a : Partial)
    (hnd : order.Nodup)
    (hord : OrderedNone order a)
    (hass : AssignedOutside order a)
    (hbound : ∀ w, w ∈ order → w < a.length)
    (hcons : factorsOK fs a = true) :
    (countMemoRaw order.length d order fs a []).1 = countFrom d order fs a := by
  obtain ⟨c', hrun, _⟩ :=
    countMemoRaw_sound order.length d order fs a [] rfl hnd hord hass hbound hcons (cacheSound_nil d fs)
  rw [hrun]
  done

end Genoid.Conditioning
