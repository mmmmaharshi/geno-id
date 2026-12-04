import Genoid.Bytes

set_option maxRecDepth 10000 in
theorem testBit_setBit_self (x : Fin 256) (i : Fin 8) :
    (setBit x.val i.val).testBit i.val = true := by
  revert x i
  decide

set_option maxRecDepth 10000 in
theorem testBit_setBit_ne (x : Fin 256) (i j : Fin 8) :
    i.val ≠ j.val → (setBit x.val i.val).testBit j.val = x.val.testBit j.val := by
  revert x i j
  decide

set_option maxRecDepth 10000 in
theorem testBit_clearBit_self (x : Fin 256) (i : Fin 8) :
    (clearBit x.val i.val).testBit i.val = false := by
  revert x i
  decide

set_option maxRecDepth 10000 in
theorem testBit_clearBit_ne (x : Fin 256) (i j : Fin 8) :
    i.val ≠ j.val → (clearBit x.val i.val).testBit j.val = x.val.testBit j.val := by
  revert x i j
  decide

set_option maxRecDepth 10000 in
theorem setBit_lt (x : Fin 256) (i : Fin 8) : setBit x.val i.val < 256 := by
  revert x i
  decide

set_option maxRecDepth 10000 in
theorem clearBit_lt (x : Fin 256) (i : Fin 8) : clearBit x.val i.val < 256 := by
  revert x i
  decide

/-- `readBit` unfolds to a direct `getElem` read. -/
theorem readBit_eq (b : Bytes) (pos : Nat) (h : pos / 8 < b.size) :
    readBit b pos = (getElem b (pos / 8) h).val.testBit (7 - pos % 8) := by
  unfold readBit
  rw [dif_pos h]

def copyField (dst src : Bytes) (start : Nat) : Nat → Bytes
  | 0 => dst
  | n + 1 => writeBit (copyField dst src start n) (start + n)
      (readBit src (start + n))

theorem writeBit_size (b : Bytes) (p : Nat) (w : Bool) :
    (writeBit b p w).size = b.size := by
  unfold writeBit
  split
  next => simp
  next => rfl

theorem copyField_size (dst src : Bytes) (start n : Nat) :
    (copyField dst src start n).size = dst.size := by
  induction n with
  | zero => rfl
  | succ n ih => simp only [copyField, writeBit_size, ih]

theorem readBit_writeBit_same (b : Bytes) (p : Nat) (h : p / 8 < b.size)
    (w : Bool) : readBit (writeBit b p w) p = w := by
  unfold writeBit readBit
  rw [dif_pos h]
  cases w with
  | false =>
    have h8 : 7 - p % 8 < 8 := by omega
    simp only [Array.size_set]
    rw [dif_pos h]
    simp
    rw [Nat.mod_eq_of_lt (b := 256)]
    exact testBit_clearBit_self _ ⟨_, h8⟩
    exact clearBit_lt _ ⟨_, h8⟩
  | true =>
    have h8 : 7 - p % 8 < 8 := by omega
    simp only [Array.size_set]
    rw [dif_pos h]
    simp
    rw [Nat.mod_eq_of_lt (b := 256)]
    exact testBit_setBit_self _ ⟨_, h8⟩
    exact setBit_lt _ ⟨_, h8⟩

