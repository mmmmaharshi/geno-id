import Genoid.Fold
import Genoid.MemoSound

namespace Genoid.Conditioning

def countMemoBounded (cap : Nat) (fuel : Nat) (d : Nat) (order : List Nat)
    (fs : List Factor) (a : Partial) (cache : Cache) : Nat × Cache :=
  match fuel with
  | 0 => (if factorsOK fs a then 1 else 0, cache)
  | n + 1 =>
    if factorsOK fs a then
      let key : CacheKey := (order, frontierKey fs order a)
      match cacheGet key cache with
      | some v => (v, cache)
      | none =>
        match order with
        | [] => (1, cache)
        | v :: rest =>
          let (total, c) := foldMemo d
            (fun x c => countMemoBounded cap n d rest fs (setAt a v x) c)
            (List.range d) (0, cache)
          (total, cachePutBounded cap key total c)
    else (0, cache)
termination_by fuel

theorem foldMemo_bound (cap : Nat) (d : Nat) (f : Nat → Cache → Nat × Cache)
    (xs : List Nat) (acc : Nat × Cache)
    (hacc : CacheBound cap acc.2)
    (hf : ∀ x, x ∈ xs → ∀ c, CacheBound cap c → CacheBound cap (f x c).2) :
    CacheBound cap (foldMemo d f xs acc).2 := by
  induction xs generalizing acc with
  | nil => exact hacc
  | cons x rest ih =>
    cases hfx : f x acc.2 with
    | mk v c =>
      have hx : CacheBound cap c := by
        simpa [hfx] using hf x (by simp) acc.2 hacc
      simp only [foldMemo, hfx]
      exact ih (acc.1 + v, c) hx (fun y hy c' hc => hf y (by simp [hy]) c' hc)
  done

theorem countMemoBounded_bound (cap : Nat) (fuel : Nat) (d : Nat)
    (order : List Nat) (fs : List Factor) (a : Partial) (cache : Cache)
    (hcache : CacheBound cap cache) :
    CacheBound cap (countMemoBounded cap fuel d order fs a cache).2 := by
  induction fuel generalizing order a cache with
  | zero => simpa [countMemoBounded] using hcache
  | succ n ih =>
    by_cases hcons : factorsOK fs a = true
    · cases order with
      | nil =>
        cases hget : cacheGet ([], frontierKey fs [] a) cache with
        | some cached => simpa [countMemoBounded, hcons, hget] using hcache
        | none => simpa [countMemoBounded, hcons, hget] using hcache
      | cons v rest =>
        cases hget : cacheGet (v :: rest, frontierKey fs (v :: rest) a) cache with
        | some cached => simpa [countMemoBounded, hcons, hget] using hcache
        | none =>
          let F := foldMemo d (fun x c => countMemoBounded cap n d rest fs (setAt a v x) c)
            (List.range d) (0, cache)
          have hfold : CacheBound cap F.2 := by
            apply foldMemo_bound
            · exact hcache
            · intro x _ c hc
              exact ih rest (setAt a v x) c hc
          have hb := cachePutBounded_bound cap
            (v :: rest, frontierKey fs (v :: rest) a) F.1 F.2 hfold
          simpa [countMemoBounded, hcons, hget, F] using hb
    · simpa [countMemoBounded, hcons] using hcache
  done


theorem countMemoBounded_length (cap : Nat) (fuel : Nat) (d : Nat)
    (order : List Nat) (fs : List Factor) (a : Partial) (cache : Cache)
    (hcache : CacheBound cap cache) :
    (countMemoBounded cap fuel d order fs a cache).2.length ≤ cap := by
  simpa [CacheBound] using countMemoBounded_bound cap fuel d order fs a cache hcache
  done

theorem countMemoBounded_empty_bound (n d w : Nat) (order : List Nat)
    (fs : List Factor) (a : Partial) :
    (countMemoBounded (n * d ^ (w + 1)) n d order fs a []).2.length ≤
      n * d ^ (w + 1) := by
  apply countMemoBounded_length
  simp [CacheBound]
  done


theorem countMemoBounded_sound (cap : Nat) (fuel : Nat) (d : Nat) (order : List Nat)
    (fs : List Factor) (a : Partial) (cache : Cache)
    (hfuel : fuel = order.length)
    (hnd : order.Nodup)
    (hord : OrderedNone order a)
    (hass : AssignedOutside order a)
    (hbound : ∀ w, w ∈ order → w < a.length)
    (hcons : factorsOK fs a = true)
    (hcache : CacheSound d fs cache) :
    ∃ c', countMemoBounded cap fuel d order fs a cache = (countFrom d order fs a, c') ∧
      CacheSound d fs c' := by
  induction fuel generalizing order a cache with
  | zero =>
    have hnil : order = [] := List.eq_nil_of_length_eq_zero (by omega)
    subst hnil
    refine ⟨cache, ?_, hcache⟩
    simp [countMemoBounded, countFrom, hcons]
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
        fun x c => countMemoBounded cap n d rest fs (setAt a v x) c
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
          change countMemoBounded cap n d rest fs (setAt a v x) c =
            (countFrom d rest fs (setAt a v x), c)
          rw [hzero]
          cases n <;> simp [countMemoBounded, hfalse]
      obtain ⟨c', hfold_run, hc'⟩ :=
        foldMemo_sound d fs f g (List.range d) (0, cache) hcache hfold
      cases hget : cacheGet (v :: rest, frontierKey fs (v :: rest) a) cache with
      | some cached =>
        have hcached : cached = countFrom d (v :: rest) fs a :=
          cacheGet_sound d fs cache hcache (v :: rest) a cached hord hass hbound hcons hget
        refine ⟨cache, ?_, hcache⟩
        rw [← hcached]
        simp [countMemoBounded, hcons, hget]
      | none =>
        have hsum : countFrom d (v :: rest) fs a =
            ((List.range d).map g).sum := by
          unfold countFrom
          rw [hcons]
          rfl
        let key : CacheKey := (v :: rest, frontierKey fs (v :: rest) a)
        let total : Nat := ((List.range d).map g).sum
        refine ⟨cachePutBounded cap key total c', ?_, ?_⟩
        · rw [hsum]
          simp only [f, g] at hfold_run
          simp [countMemoBounded, hcons, hget, hfold_run, key, total, Nat.zero_add, g]
        · apply cachePutBounded_sound cap d fs c' (v :: rest) (frontierKey fs (v :: rest) a) total a
          · rfl
          · rw [hsum]
          · exact hnd
          · exact hord
          · exact hass
          · exact hbound
          · exact hcons
          · exact hc'
  done




theorem countMemoBounded_eq (cap : Nat) (d : Nat) (order : List Nat)
    (fs : List Factor) (a : Partial)
    (hnd : order.Nodup)
    (hord : OrderedNone order a)
    (hass : AssignedOutside order a)
    (hbound : ∀ w, w ∈ order → w < a.length)
    (hcons : factorsOK fs a = true) :
    (countMemoBounded cap order.length d order fs a []).1 = countFrom d order fs a := by
  obtain ⟨c', hrun, _⟩ :=
    countMemoBounded_sound cap order.length d order fs a [] rfl hnd hord hass hbound hcons (cacheSound_nil d fs)
  rw [hrun]
  done

theorem countMemoBounded_eq_and_bound (n d w : Nat) (order : List Nat)
    (fs : List Factor) (a : Partial)
    (hn : n = order.length)
    (hnd : order.Nodup)
    (hord : OrderedNone order a)
    (hass : AssignedOutside order a)
    (hbound : ∀ v, v ∈ order → v < a.length)
    (hcons : factorsOK fs a = true) :
    (countMemoBounded (n * d ^ (w + 1)) n d order fs a []).1 = countFrom d order fs a ∧
      (countMemoBounded (n * d ^ (w + 1)) n d order fs a []).2.length ≤
        n * d ^ (w + 1) := by
  subst n
  constructor
  · exact countMemoBounded_eq (order.length * d ^ (w + 1)) d order fs a hnd hord hass hbound hcons
  · exact countMemoBounded_empty_bound order.length d w order fs a
  done

end Genoid.Conditioning
