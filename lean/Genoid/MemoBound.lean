import Genoid.MemoRun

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

end Genoid.Conditioning
