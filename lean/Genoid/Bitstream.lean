import Genoid.Bounded

/-!
# Bit reservoir and FDR state invariants

Models the active Fast Dice Roller state `(v, c)` for bound `n`, the
one-bit update, and the chunk-skip update of the persistent bit reservoir.
The chunk-skip condition `v * 2^k < n` means no completion check can fire
inside the skipped chunk, so both updates keep the state strictly inside
`0 < v < n` with `0 ≤ c < v`.
-/

/-- Active FDR state after consuming one bit. -/
def fdrActiveBit (n v c b : Nat) : Nat × Nat :=
  let v' := 2 * v
  let c' := 2 * c + b
  if v' >= n then (v' - n, c' - n) else (v', c')

/-- Chunk-skip state after consuming `k` bits with chunk value `x`. -/
def fdrChunkSkip (v c k x : Nat) : Nat × Nat :=
  (v * 2 ^ k, c * 2 ^ k + x)

/-- On an active bit step, the new `v` is `2 * v` reduced modulo `n`. -/
theorem fdrActiveBit_mod (n v c b : Nat)
    (_hv0 : 0 < v) (hvn : v < n) (hcv : c < v) (hb : b < 2)
    (hactive : 2 * v < n ∨ n ≤ 2 * c + b) :
    (fdrActiveBit n v c b).1 = (2 * v) % n := by
  unfold fdrActiveBit
  by_cases h : 2 * v >= n
  · simp only [if_pos h]
    have hcge : n ≤ 2 * c + b := by
      cases hactive with
      | inl hlt => omega
      | inr hge => exact hge
    have hclt : 2 * c + b < 2 * v := by omega
    rw [Nat.mod_eq_sub_mod h, Nat.mod_eq_of_lt (by omega)]
  · simp only [if_neg h]
    have hlt : 2 * v < n := by omega
    rw [Nat.mod_eq_of_lt hlt]
  done

/-- An active bit step preserves `0 < v < n` and `c < v`. -/
theorem fdrActiveBit_invariant (n v c b : Nat)
    (hv0 : 0 < v) (hvn : v < n) (hcv : c < v) (hb : b < 2)
    (hactive : 2 * v < n ∨ n ≤ 2 * c + b) :
    0 < (fdrActiveBit n v c b).1 ∧
    (fdrActiveBit n v c b).1 < n ∧
    (fdrActiveBit n v c b).2 < (fdrActiveBit n v c b).1 := by
  unfold fdrActiveBit
  by_cases h : 2 * v >= n
  · simp only [if_pos h]
    have hcge : n ≤ 2 * c + b := by
      cases hactive with
      | inl hlt => omega
      | inr hge => exact hge
    have hclt : 2 * c + b < 2 * v := by omega
    refine ⟨?_, ?_, ?_⟩ <;> omega
  · simp only [if_neg h]
    refine ⟨?_, ?_, ?_⟩ <;> omega
  done

/-- A chunk skip preserves `0 < v < n` and `c < v`, and keeps `c < n`. -/
theorem fdrChunkSkip_invariant (n v c k x : Nat)
    (hv0 : 0 < v) (_hvn : v < n) (hcv : c < v)
    (hx : x < 2 ^ k) (hskip : v * 2 ^ k < n) :
    0 < (fdrChunkSkip v c k x).1 ∧
    (fdrChunkSkip v c k x).1 < n ∧
    (fdrChunkSkip v c k x).2 < (fdrChunkSkip v c k x).1 ∧
    (fdrChunkSkip v c k x).2 < n := by
  unfold fdrChunkSkip
  have hpow : 0 < 2 ^ k := Nat.pow_pos (by omega)
  have h1 : 0 < v * 2 ^ k := Nat.mul_pos hv0 hpow
  have hcsucc : c + 1 ≤ v := by omega
  have hle : (c + 1) * 2 ^ k ≤ v * 2 ^ k :=
    Nat.mul_le_mul_right (2 ^ k) hcsucc
  have hsum : c * 2 ^ k + x < (c + 1) * 2 ^ k := by
    have hx' : c * 2 ^ k + x < c * 2 ^ k + 2 ^ k :=
      Nat.add_lt_add_left hx _
    have heq : c * 2 ^ k + 2 ^ k = (c + 1) * 2 ^ k := by
      rw [Nat.add_mul, Nat.one_mul]
    omega
  have h3 : c * 2 ^ k + x < v * 2 ^ k := by omega
  exact ⟨h1, hskip, h3, by omega⟩
  done
