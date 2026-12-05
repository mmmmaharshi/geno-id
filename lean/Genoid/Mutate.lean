import Genoid.Bytes

/-- GA mutation stir bound: scrambled byte stays in range. -/
theorem scramble_bound (b : Byte) : scrambleByte b < 256 := by
  unfold scrambleByte rotl3
  have hb := b.2
  exact Nat.xor_lt_two_pow (n := 8) (by omega) (by omega)
  done

/-- XOR one child byte with the mix byte; index wraps modulo 16.
Mirrors `mutate_child` in `crates/genoid/src/pool.rs`. -/
def mutateChild (child : Bytes) (h : child.size = 16) (mutPos : Nat)
    (mixByte : Byte) (useScramble : Bool) : Bytes :=
  child.set (mutPos % 16)
    ⟨(child[mutPos % 16]'(by rw [h]; exact Nat.mod_lt _ (by omega))).val
      ^^^ (if useScramble then scrambleByte mixByte else mixByte.val),
     Nat.xor_lt_two_pow (n := 8)
       (by have hb := (child[mutPos % 16]'(by rw [h]; exact Nat.mod_lt _ (by omega))).2
           omega)
       (by cases useScramble with
           | true => exact scramble_bound mixByte
           | false => exact mixByte.2)⟩
    (by rw [h]; exact Nat.mod_lt _ (by omega))

theorem mutateChild_size (child : Bytes) (h : child.size = 16) (mutPos : Nat)
    (mixByte : Byte) (useScramble : Bool) :
    (mutateChild child h mutPos mixByte useScramble).size = child.size := by
  simp [mutateChild]
  done

/-- Bytes other than the target are untouched. -/
theorem mutateChild_other (child : Bytes) (h : child.size = 16) (mutPos : Nat)
    (mixByte : Byte) (useScramble : Bool) (i : Nat)
    (hi : i < child.size) (hne : i ≠ mutPos % 16) :
    (mutateChild child h mutPos mixByte useScramble)[i]'(by rw [mutateChild_size]; exact hi)
      = child[i]'hi := by
  unfold mutateChild
  rw [Array.getElem_set, if_neg (Ne.symm hne)]
  done

/-- Target byte becomes old XOR mix. -/
theorem mutateChild_target (child : Bytes) (h : child.size = 16) (mutPos : Nat)
    (mixByte : Byte) (useScramble : Bool)
    (hm : mutPos % 16 < child.size) :
    ((mutateChild child h mutPos mixByte useScramble)[mutPos % 16]'(by rw [mutateChild_size]; exact hm)).val
      = (child[mutPos % 16]'hm).val
        ^^^ (if useScramble then scrambleByte mixByte else mixByte.val) := by
  unfold mutateChild
  rw [Array.getElem_set, if_pos rfl]
  done

/-- Mutating twice with the same position and mix restores the child. -/
theorem mutateChild_cancel (child : Bytes) (h : child.size = 16) (mutPos : Nat)
    (mixByte : Byte) (useScramble : Bool) :
    mutateChild (mutateChild child h mutPos mixByte useScramble)
        (by rw [mutateChild_size]; exact h) mutPos mixByte useScramble
      = child := by
  have hmix : ∀ (x m : Nat), (x ^^^ m) ^^^ m = x := by
    intro x m
    rw [Nat.xor_assoc, Nat.xor_self, Nat.xor_zero]
  have hInner : (mutateChild child h mutPos mixByte useScramble).size = 16 := by
    rw [mutateChild_size]; exact h
  apply Array.ext
  · rw [mutateChild_size, mutateChild_size]
  · intro i hi1 hi2
    by_cases heq : i = mutPos % 16
    · subst heq
      have hii : mutPos % 16 < (mutateChild child h mutPos mixByte useScramble).size := by
        rw [mutateChild_size]; exact hi2
      have e2 : ((mutateChild (mutateChild child h mutPos mixByte useScramble)
          (by rw [mutateChild_size]; exact h) mutPos mixByte useScramble)[mutPos % 16]'hi1).val
          = ((mutateChild child h mutPos mixByte useScramble)[mutPos % 16]'hii).val
            ^^^ (if useScramble then scrambleByte mixByte else mixByte.val) :=
        mutateChild_target _ hInner _ _ _ hii
      have e1 : ((mutateChild child h mutPos mixByte useScramble)[mutPos % 16]'hii).val
          = (child[mutPos % 16]'hi2).val
            ^^^ (if useScramble then scrambleByte mixByte else mixByte.val) :=
        mutateChild_target _ h _ _ _
          (by rw [h]; exact Nat.mod_lt _ (by omega))
      apply Fin.eq_of_val_eq
      exact e2.trans (congrArg (· ^^^ (if useScramble then scrambleByte mixByte else mixByte.val)) e1) |>.trans (hmix _ _)
    · have hii : i < (mutateChild child h mutPos mixByte useScramble).size := by
        rw [mutateChild_size]; exact hi2
      have e2 : (mutateChild (mutateChild child h mutPos mixByte useScramble)
          (by rw [mutateChild_size]; exact h) mutPos mixByte useScramble)[i]'hi1
          = (mutateChild child h mutPos mixByte useScramble)[i]'hii :=
        mutateChild_other _ hInner _ _ _ _ hii heq
      have e1 : (mutateChild child h mutPos mixByte useScramble)[i]'hii = child[i]'hi2 :=
        mutateChild_other _ h _ _ _ _ hi2 heq
      exact e2.trans e1
  done

/-- XOR is an involution on the byte value: `(x ^^^ m) ^^^ m = x`. -/
theorem xor_involutive (x m : Nat) : (x ^^^ m) ^^^ m = x := by
  rw [Nat.xor_assoc, Nat.xor_self, Nat.xor_zero]
  done

/-- Mutation is a permutation of byte values. It moves a missing value,
it does not fill the hole: the mutated byte equals `v` exactly when the
original byte equals `v ^^^ mix`. -/
theorem mutateChild_target_iff (child : Bytes) (h : child.size = 16) (mutPos : Nat)
    (mixByte : Byte) (useScramble : Bool) (v : Nat)
    (hm : mutPos % 16 < child.size) :
    ((mutateChild child h mutPos mixByte useScramble)[mutPos % 16]'
        (by rw [mutateChild_size]; exact hm)).val = v
      ↔ (child[mutPos % 16]'hm).val
          = v ^^^ (if useScramble then scrambleByte mixByte else mixByte.val) := by
  rw [mutateChild_target _ h _ _ _ hm]
  constructor
  · intro hc
    have := congrArg (fun y => y ^^^ (if useScramble then scrambleByte mixByte else mixByte.val)) hc
    simpa [xor_involutive] using this
  · intro hc
    rw [hc, xor_involutive]
  done
