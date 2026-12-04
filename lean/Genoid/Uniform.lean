import Genoid.Compose

/-- Setting an array slot to the value it already holds does nothing. -/
theorem Array.set_self {α : Type} (xs : Array α) (i : Nat) (h : i < xs.size) :
    xs.set i xs[i] h = xs := by
  apply Array.ext
  · rw [Array.size_set]
  · intro j hj1 hj2
    rw [Array.getElem_set]
    by_cases hji : i = j
    · subst hji
      simp
    · rw [if_neg hji]

/-- Writing the bit that is already in place does nothing. -/
theorem writeBit_readBit_self (b : Bytes) (p : Nat) (h : p / 8 < b.size) :
    writeBit b p (readBit b p) = b := by
  unfold writeBit
  rw [dif_pos h]
  have hv : (if readBit b p then setBit else clearBit) (b[p / 8]).val (7 - p % 8) % 256
      = (b[p / 8]).val := by
    unfold readBit
    rw [dif_pos h]
    cases hb : (b[p / 8]).val.testBit (7 - p % 8) with
    | false =>
      simp only [Bool.false_eq_true, if_false, clearBit, hb]
      exact Nat.mod_eq_of_lt (b[p / 8]).2
    | true =>
      simp only [if_true, setBit, hb]
      exact Nat.mod_eq_of_lt (b[p / 8]).2
  rw [show (⟨(if readBit b p then setBit else clearBit) (b[p / 8]).val (7 - p % 8) % 256,
      Nat.mod_lt _ (by omega)⟩ : Byte) = b[p / 8] from Fin.ext hv]
  exact Array.set_self b (p / 8) h

theorem getField_succ (b : Bytes) (start n : Nat) :
    getField b start (n + 1)
      = getField b start n * 2 + (if readBit b (start + n) then 1 else 0) := by
  cases h : readBit b (start + n) <;> simp [getField, h]

theorem getField_div2 (b : Bytes) (start n : Nat) :
    getField b start (n + 1) / 2 = getField b start n := by
  rw [getField_succ]
  split <;> omega

theorem getField_mod2 (b : Bytes) (start n : Nat) :
    getField b start (n + 1) % 2 = (if readBit b (start + n) then 1 else 0) := by
  rw [getField_succ]
  split <;> omega

/-- Storing a field's own value leaves the buffer unchanged.
Thus a field write is a retraction: every value is reachable, and re-writing the
stored value is the identity. -/
theorem writeField_restore (b : Bytes) (start len : Nat)
    (hb : ∀ i, i < len → (start + i) / 8 < b.size) :
    writeField b start (getField b start len) len = b := by
  induction len with
  | zero => rfl
  | succ n ih =>
    have hdef : writeField b start (getField b start (n + 1)) (n + 1)
        = writeBit (writeField b start (getField b start (n + 1) / 2) n) (start + n)
            (decide (getField b start (n + 1) % 2 = 1)) := rfl
    rw [hdef, getField_div2, ih (fun i hi => hb i (by omega)), getField_mod2]
    have hbit : decide ((if readBit b (start + n) then 1 else 0) = 1) = readBit b (start + n) := by
      cases readBit b (start + n) <;> simp
    rw [hbit, writeBit_readBit_self _ _ (hb n (by omega))]
