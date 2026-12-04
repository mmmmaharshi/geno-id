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
theorem readBit_writeBit_ne (b : Bytes) (p q : Nat) (hp : p / 8 < b.size)
    (hq : q / 8 < b.size) (w : Bool) (hne : p ≠ q) :
    readBit (writeBit b p w) q = readBit b q := by
  unfold writeBit readBit
  rw [dif_pos hp, dif_pos hq]
  cases w with
  | false =>
    have h8 : 7 - q % 8 < 8 := by omega
    simp only [Array.size_set]
    rw [dif_pos hq]
    by_cases hbyte : p / 8 = q / 8
    · have hne : 7 - p % 8 ≠ 7 - q % 8 := by omega
      rw [Array.getElem_set, if_pos hbyte]
      simp
      have hbeq : (b[p / 8] : Byte) = b[q / 8] := by congr 1
      rw [hbeq]
      rw [Nat.mod_eq_of_lt (b := 256)]
      exact testBit_clearBit_ne _ ⟨_, by omega⟩ ⟨_, h8⟩ hne
      exact clearBit_lt _ ⟨_, by omega⟩
    · rw [Array.getElem_set, if_neg hbyte]
  | true =>
    have h8 : 7 - q % 8 < 8 := by omega
    by_cases hbyte : p / 8 = q / 8
    · have hne : 7 - p % 8 ≠ 7 - q % 8 := by omega
      simp only [Array.size_set]
      rw [dif_pos hq]
      rw [Array.getElem_set, if_pos hbyte]
      simp
      have hbeq : (b[p / 8] : Byte) = b[q / 8] := by congr 1
      rw [hbeq]
      rw [Nat.mod_eq_of_lt (b := 256)]
      exact testBit_setBit_ne _ ⟨_, by omega⟩ ⟨_, h8⟩ hne
      exact setBit_lt _ ⟨_, by omega⟩
    · simp only [Array.size_set]
      rw [dif_pos hq, Array.getElem_set, if_neg hbyte]
theorem getField_writeBit_other (b : Bytes) (p q len : Nat) (w : Bool)
    (hp : p / 8 < b.size) (hle : q + len ≤ p)
    (hq : ∀ i, i < len → (q + i) / 8 < b.size) :
    getField (writeBit b p w) q len = getField b q len := by
  revert hle hq
  induction len with
  | zero =>
    intro _ _
    rfl
  | succ n ih =>
    intro hle hq
    have hle2 : q + n ≤ p := by omega
    have ihn := ih hle2 (fun i hi => hq i (by omega))
    simp only [getField]
    rw [readBit_writeBit_ne _ _ _ hp (hq n (by omega)) _ (by omega)]
    rw [ihn]


/-- Reading a bit untouched by a `copyField` returns the old bit. -/
theorem copyField_read_other (dst src : Bytes) (fs fl q : Nat)
    (hdst : ∀ i, i < fl → (fs + i) / 8 < dst.size)
    (hsq : q / 8 < dst.size)
    (hne : ∀ i, i < fl → fs + i ≠ q) :
    readBit (copyField dst src fs fl) q = readBit dst q := by
  revert hdst hne
  induction fl with
  | zero =>
    intro _ _
    rfl
  | succ n ih =>
    intro hdst hne
    have hmid : (fs + n) / 8 < (copyField dst src fs n).size := by
      rw [copyField_size]
      exact hdst n (by omega)
    have hsqm : q / 8 < (copyField dst src fs n).size := by
      rw [copyField_size]
      exact hsq
    simp only [copyField]
    rw [readBit_writeBit_ne _ _ _ hmid hsqm _ (hne n (by omega))]
    exact ih (fun i hi => hdst i (by omega)) (fun i hi => hne i (by omega))

theorem copyField_preserves (dst src : Bytes) (start len : Nat)
    (hd : ∀ i, i < len → (start + i) / 8 < dst.size)
    (hs : ∀ i, i < len → (start + i) / 8 < src.size) :
    getField (copyField dst src start len) start len
      = getField src start len := by
  revert hd hs
  induction len with
  | zero =>
    intro _ _
    rfl
  | succ n ih =>
    intro hd hs
    have hmid : (start + n) / 8 < (copyField dst src start n).size := by
      rw [copyField_size]
      exact hd n (by omega)
    have hq2 : ∀ i, i < n → (start + i) / 8 < (copyField dst src start n).size := by
      intro i hi
      rw [copyField_size]
      exact hd i (by omega)
    have ihn := ih (fun i hi => hd i (by omega)) (fun i hi => hs i (by omega))
    simp only [copyField, getField]
    rw [readBit_writeBit_same _ _ hmid _]
    rw [getField_writeBit_other _ _ _ _ _ hmid (by omega) hq2]
    rw [ihn]
/-- Writing disjoint bits preserves reads of another field. -/
theorem copyField_disjoint (dst src : Bytes) (fs fl gs gl : Nat)
    (hdf : ∀ i, i < fl → (fs + i) / 8 < dst.size)
    (_hsf : ∀ i, i < fl → (fs + i) / 8 < src.size)
    (hdg : ∀ i, i < gl → (gs + i) / 8 < dst.size)
    (hdis : ∀ i j, i < fl → j < gl → fs + i ≠ gs + j) :
    getField (copyField dst src fs fl) gs gl = getField dst gs gl := by
  revert hdg hdis
  induction gl with
  | zero =>
    intro _ _
    rfl
  | succ n ih =>
    intro hdg hdis
    have hbit : readBit (copyField dst src fs fl) (gs + n) = readBit dst (gs + n) := by
      exact copyField_read_other dst src fs fl (gs + n) hdf (hdg n (by omega)) (fun i hi => hdis i n hi (by omega))
    have ihn := ih (fun i hi => hdg i (by omega)) (fun i j hii hij => hdis i j hii (by omega))
    simp only [getField]
    rw [hbit, ihn]
/-- A declarative v8 field: bit offset plus width (MSB-first). -/
structure Field where
  start : Nat
  length : Nat
deriving DecidableEq, Repr

/-- Bits of `f` lie inside the 16-byte UUID (128 bits). -/
def Field.Valid (f : Field) : Prop := f.start + f.length ≤ 128

/-- Two fields share no bit. -/
def Field.Disjoint (f g : Field) : Prop :=
  f.start + f.length ≤ g.start ∨ g.start + f.length ≤ f.start

/-- Sixteen zero bytes. -/
def defaultBytes : Bytes := (List.replicate 16 (⟨0, by omega⟩ : Fin 256)).toArray

theorem defaultBytes_size : defaultBytes.size = 16 := by
  decide

/-- Compose a child: field `(i, f)` comes from parent A iff bit `i` of `sel` is set. -/
def composeAux (a b : Bytes) (sel : Nat) : List (Nat × Field) → Bytes → Bytes
  | [], acc => acc
  | (i, f) :: fs, acc =>
    composeAux a b sel fs (copyField acc (if sel.testBit i then a else b) f.start f.length)

def compose (fields : List (Nat × Field)) (a b : Bytes) (sel : Nat) : Bytes :=
  composeAux a b sel fields defaultBytes

