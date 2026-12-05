import Genoid.Bytes

set_option maxRecDepth 10000 in
theorem testBit_setBit_self (x : Fin 256) (i : Fin 8) :
    (setBit x.val i.val).testBit i.val = true := by
  revert x i
  decide
  done

set_option maxRecDepth 10000 in
theorem testBit_setBit_ne (x : Fin 256) (i j : Fin 8) :
  i.val ≠ j.val → (setBit x.val i.val).testBit j.val = x.val.testBit j.val := by
  revert x i j
  decide
  done

set_option maxRecDepth 10000 in
theorem testBit_clearBit_self (x : Fin 256) (i : Fin 8) :
    (clearBit x.val i.val).testBit i.val = false := by
  revert x i
  decide
  done

set_option maxRecDepth 10000 in
theorem testBit_clearBit_ne (x : Fin 256) (i j : Fin 8) :
  i.val ≠ j.val → (clearBit x.val i.val).testBit j.val = x.val.testBit j.val := by
  revert x i j
  decide
  done

set_option maxRecDepth 10000 in
theorem setBit_lt (x : Fin 256) (i : Fin 8) : setBit x.val i.val < 256 := by
  revert x i
  decide
  done

set_option maxRecDepth 10000 in
theorem clearBit_lt (x : Fin 256) (i : Fin 8) : clearBit x.val i.val < 256 := by
  revert x i
  decide
  done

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
  done

theorem copyField_size (dst src : Bytes) (start n : Nat) :
  (copyField dst src start n).size = dst.size := by
  induction n with
  | zero => rfl
  | succ n ih => simp only [copyField, writeBit_size, ih]
  done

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
  done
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
      rw [hbeq, Nat.mod_eq_of_lt (b := 256)]
      exact testBit_clearBit_ne _ ⟨_, by omega⟩ ⟨_, h8⟩ hne
      exact clearBit_lt _ ⟨_, by omega⟩
    · rw [Array.getElem_set, if_neg hbyte]
  | true =>
    have h8 : 7 - q % 8 < 8 := by omega
    by_cases hbyte : p / 8 = q / 8
    · have hne : 7 - p % 8 ≠ 7 - q % 8 := by omega
      simp only [Array.size_set]
      rw [dif_pos hq, Array.getElem_set, if_pos hbyte]
      simp
      have hbeq : (b[p / 8] : Byte) = b[q / 8] := by congr 1
      rw [hbeq, Nat.mod_eq_of_lt (b := 256)]
      exact testBit_setBit_ne _ ⟨_, by omega⟩ ⟨_, h8⟩ hne
      exact setBit_lt _ ⟨_, by omega⟩
    · simp only [Array.size_set]
      rw [dif_pos hq, Array.getElem_set, if_neg hbyte]
  done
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
    rw [readBit_writeBit_ne _ _ _ hp (hq n (by omega)) _ (by omega), ihn]
  done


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
  done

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
    rw [readBit_writeBit_same _ _ hmid _, getField_writeBit_other _ _ _ _ _ hmid (by omega) hq2, ihn]
  done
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
  done
/-- A declarative v8 field: bit offset plus width (MSB-first). -/
structure Field where
  start : Nat
  length : Nat
deriving DecidableEq, Repr

/-- Bits of `f` lie inside the 16-byte UUID (128 bits). -/
def Field.Valid (f : Field) : Prop := f.start + f.length ≤ 128

/-- Two fields share no bit. -/
def Field.Disjoint (f g : Field) : Prop :=
  f.start + f.length ≤ g.start ∨ g.start + g.length ≤ f.start

/-- Sixteen zero bytes. -/
def defaultBytes : Bytes := (List.replicate 16 (⟨0, by omega⟩ : Fin 256)).toArray

theorem defaultBytes_size : defaultBytes.size = 16 := by
  decide
  done

/-- Compose a child: field `(i, f)` comes from parent A iff bit `i` of `sel` is set. -/
def composeAux (a b : Bytes) (sel : Nat) : List (Nat × Field) → Bytes → Bytes
  | [], acc => acc
  | (i, f) :: fs, acc =>
    composeAux a b sel fs (copyField acc (if sel.testBit i then a else b) f.start f.length)

def compose (fields : List (Nat × Field)) (a b : Bytes) (sel : Nat) : Bytes :=
  composeAux a b sel fields defaultBytes



/-- Composing fields disjoint from a target preserves the target. -/
theorem composeAux_preserves (a b : Bytes) (sel : Nat) (fs : List (Nat × Field)) (acc : Bytes)
    (fs0 fl0 : Nat)
    (hacc : acc.size = 16) (ha : a.size = 16) (hb : b.size = 16)
    (hvalid : ∀ p ∈ fs, p.2.start + p.2.length ≤ 128)
    (hdisj : ∀ p ∈ fs, p.2.start + p.2.length ≤ fs0 ∨ fs0 + fl0 ≤ p.2.start)
    (htgt : fs0 + fl0 ≤ 128) :
    getField (composeAux a b sel fs acc) fs0 fl0 = getField acc fs0 fl0 := by
  revert acc hacc hvalid hdisj
  induction fs with
  | nil =>
    intro acc _ _ _
    rfl
  | cons hd tl ih =>
    intro acc hacc hvalid hdisj
    simp only [composeAux]
    have hhead_valid : hd.2.start + hd.2.length ≤ 128 := hvalid hd (List.Mem.head _)
    have hhead_disj : hd.2.start + hd.2.length ≤ fs0 ∨ fs0 + fl0 ≤ hd.2.start :=
      hdisj hd (List.Mem.head _)
    have hsrcSize : (if sel.testBit hd.1 then a else b).size = 16 := by
      cases sel.testBit hd.1 <;> simp_all
    have hacc' : (copyField acc (if sel.testBit hd.1 then a else b) hd.2.start hd.2.length).size = 16 := by
      rw [copyField_size, hacc]
    have hstep : getField (copyField acc (if sel.testBit hd.1 then a else b) hd.2.start hd.2.length) fs0 fl0
        = getField acc fs0 fl0 := by
      apply copyField_disjoint
      · intro i hi
        rw [hacc]
        have : hd.2.start + i < 128 := by omega
        omega
      · intro i hi
        rw [hsrcSize]
        have : hd.2.start + i < 128 := by omega
        omega
      · intro i hi
        rw [hacc]
        have : fs0 + i < 128 := by omega
        omega
      · intro i j hi hj
        omega
    have htail_valid : ∀ p ∈ tl, p.2.start + p.2.length ≤ 128 := by
      intro p hp
      exact hvalid p (List.Mem.tail _ hp)
    have htail_disj : ∀ p ∈ tl, p.2.start + p.2.length ≤ fs0 ∨ fs0 + fl0 ≤ p.2.start := by
      intro p hp
      exact hdisj p (List.Mem.tail _ hp)
    have hih := ih _ hacc' htail_valid htail_disj
    rw [hih]
    exact hstep
  done



/-- Per-field select: composing yields the chosen parent's field. -/
theorem composeAux_select (a b : Bytes) (sel : Nat) (fs : List (Nat × Field))
    (j : Nat) (g : Field) (acc : Bytes)
    (hmem : (j, g) ∈ fs)
    (hacc : acc.size = 16) (ha : a.size = 16) (hb : b.size = 16)
    (hvalid : ∀ p ∈ fs, p.2.start + p.2.length ≤ 128)
    (hg : g.start + g.length ≤ 128)
    (hnodup : fs.Nodup)
    (hdisj : ∀ p ∈ fs, p ≠ (j, g) → p.2.start + p.2.length ≤ g.start ∨ g.start + g.length ≤ p.2.start) :
    getField (composeAux a b sel fs acc) g.start g.length
      = getField (if sel.testBit j then a else b) g.start g.length := by
  revert acc hacc hmem hvalid hnodup hdisj
  induction fs with
  | nil =>
    intro acc hmem _ _ _ _
    simp at hmem
  | cons hd tl ih =>
    intro acc hmem hacc hvalid hnodup hdisj
    have hhead_valid : hd.2.start + hd.2.length ≤ 128 :=
      hvalid hd (List.Mem.head _)
    have htail_valid : ∀ p ∈ tl, p.2.start + p.2.length ≤ 128 := by
      intro p hp
      exact hvalid p (List.Mem.tail _ hp)
    have htail_nodup : tl.Nodup := (List.nodup_cons.mp hnodup).2
    have hnotin : hd ∉ tl := (List.nodup_cons.mp hnodup).1
    have hsrcSize : (if sel.testBit hd.1 then a else b).size = 16 := by
      cases sel.testBit hd.1 <;> simp_all
    have hacc' : (copyField acc (if sel.testBit hd.1 then a else b) hd.2.start hd.2.length).size = 16 := by
      rw [copyField_size, hacc]
    simp only [composeAux]
    by_cases heq : hd = (j, g)
    · have h1 : hd.1 = j := congrArg Prod.fst heq
      have h2 : hd.2 = g := congrArg Prod.snd heq
      rw [h1] at hsrcSize
      rw [h1, h2] at hacc'
      rw [h1, h2]
      have htail_disj : ∀ p ∈ tl, p.2.start + p.2.length ≤ g.start ∨ g.start + g.length ≤ p.2.start := by
        intro p hp
        have hne : p ≠ (j, g) := by
          intro hcon
          have hmem' : (j, g) ∈ tl := by
            rw [← hcon]
            exact hp
          have hnotin' : (j, g) ∉ tl := by
            rw [← heq]
            exact hnotin
          exact hnotin' hmem'
        exact hdisj p (List.Mem.tail _ hp) hne
      have hpreserved : getField (composeAux a b sel tl (copyField acc (if sel.testBit j then a else b) g.start g.length)) g.start g.length
          = getField (copyField acc (if sel.testBit j then a else b) g.start g.length) g.start g.length :=
        composeAux_preserves a b sel tl _ g.start g.length hacc' ha hb htail_valid htail_disj hg
      have hcopy : getField (copyField acc (if sel.testBit j then a else b) g.start g.length) g.start g.length
          = getField (if sel.testBit j then a else b) g.start g.length := by
        apply copyField_preserves
        · intro i hi
          rw [hacc]
          have : g.start + i < 128 := by omega
          omega
        · intro i hi
          rw [hsrcSize]
          have : g.start + i < 128 := by omega
          omega
      rw [hpreserved, hcopy]
    · have hmem_tl : (j, g) ∈ tl := by
        have h := List.mem_cons.mp hmem
        cases h with
        | inl h => exact absurd h (Ne.symm heq)
        | inr h => exact h
      have htail_disj : ∀ p ∈ tl, p ≠ (j, g) → p.2.start + p.2.length ≤ g.start ∨ g.start + g.length ≤ p.2.start := by
        intro p hp hne
        exact hdisj p (List.Mem.tail _ hp) hne
      exact ih _ hmem_tl hacc' htail_valid htail_nodup htail_disj
  done

theorem writeField_size : ∀ (b : Bytes) (start len v : Nat),
    (writeField b start v len).size = b.size := by
  intro b start len
  induction len with
  | zero => intro v; rfl
  | succ n ih => intro v; simp only [writeField, writeBit_size, ih]
  done

/-- Writing an `len`-bit value and reading it back yields that value. -/
theorem getField_writeField : ∀ (b : Bytes) (start len v : Nat),
    v < 2 ^ len → (∀ i, i < len → (start + i) / 8 < b.size) →
    getField (writeField b start v len) start len = v := by
  intro b start len
  induction len with
  | zero =>
    intro v hv hb
    have hz : v = 0 := by omega
    subst hz
    rfl
  | succ n ih =>
    intro v hv hb
    have hpow : (2 : Nat) ^ (n + 1) = 2 ^ n * 2 := by rw [Nat.pow_succ]
    have hv2 : v / 2 < 2 ^ n := by omega
    have hinner : (writeField b start (v / 2) n).size = b.size := writeField_size b start n (v / 2)
    have hn : (start + n) / 8 < (writeField b start (v / 2) n).size := by
      rw [hinner]
      exact hb n (by omega)
    have hstep : getField (writeField b start v (n + 1)) start (n + 1)
        = getField (writeField b start (v / 2) n) start n * 2
          + (if v % 2 = 1 then 1 else 0) := by
      have hdef : writeField b start v (n + 1)
          = writeBit (writeField b start (v / 2) n) (start + n) (decide (v % 2 = 1)) := rfl
      rw [hdef]
      simp only [getField]
      rw [readBit_writeBit_same _ _ hn _]
      rw [getField_writeBit_other _ (start + n) start n _ hn (by omega)
        (fun i hi => by rw [hinner]; exact hb i (by omega))]
      by_cases h : v % 2 = 1 <;> simp [h]
    rw [hstep, ih (v / 2) hv2 (fun i hi => hb i (by omega))]
    by_cases h : v % 2 = 1
    · rw [if_pos h]
      omega
    · rw [if_neg h]
      have hz : v % 2 = 0 := by omega
      omega
  done

theorem split_mod (q r m : Nat) (hr : r < 2) (hm : 0 < m) :
    (2 * q + r) % (2 * m) = 2 * (q % m) + r := by
  have h2m : 0 < 2 * m := by omega
  have hr2 : r < 2 * m := by omega
  rw [Nat.add_mod, Nat.mul_mod_mul_left, Nat.mod_eq_of_lt hr2, Nat.mod_eq_of_lt]
  have := Nat.mod_lt q hm
  omega
  done

/-- Writing any value and reading it back yields its low `len` bits,
i.e. Rust's truncation is matched exactly, not only on in-range values. -/
theorem getField_writeField_mod : ∀ (b : Bytes) (start len v : Nat),
    (∀ i, i < len → (start + i) / 8 < b.size) →
    getField (writeField b start v len) start len = v % 2 ^ len := by
  intro b start len
  induction len with
  | zero =>
    intro v hb
    simp [getField, Nat.mod_one]
  | succ n ih =>
    intro v hb
    have hinner : (writeField b start (v / 2) n).size = b.size := writeField_size b start n (v / 2)
    have hn : (start + n) / 8 < (writeField b start (v / 2) n).size := by
      rw [hinner]
      exact hb n (by omega)
    have hstep : getField (writeField b start v (n + 1)) start (n + 1)
        = getField (writeField b start (v / 2) n) start n * 2
          + (if v % 2 = 1 then 1 else 0) := by
      have hdef : writeField b start v (n + 1)
          = writeBit (writeField b start (v / 2) n) (start + n) (decide (v % 2 = 1)) := rfl
      rw [hdef]
      simp only [getField]
      rw [readBit_writeBit_same _ _ hn _]
      rw [getField_writeBit_other _ (start + n) start n _ hn (by omega)
        (fun i hi => by rw [hinner]; exact hb i (by omega))]
      by_cases h : v % 2 = 1 <;> simp [h]
    rw [hstep, ih (v / 2) (fun i hi => hb i (by omega))]
    have hr : v % 2 < 2 := Nat.mod_lt _ (by omega)
    have hone : (if v % 2 = 1 then 1 else 0) = v % 2 := by
      rcases Nat.mod_two_eq_zero_or_one v with h | h <;> simp [h]
    rw [hone]
    have hv_eq : v = 2 * (v / 2) + v % 2 := by
      have := Nat.div_add_mod v 2
      omega
    have hp : 2 ^ (n + 1) = 2 * 2 ^ n := by
      rw [Nat.pow_succ, Nat.mul_comm]
    have hmod : v % 2 ^ (n + 1) = 2 * (v / 2 % 2 ^ n) + v % 2 := by
      rw [hp]
      rw [show v % (2 * 2 ^ n) = (2 * (v / 2) + v % 2) % (2 * 2 ^ n) from
        congrArg (fun x => x % (2 * 2 ^ n)) hv_eq]
      exact split_mod (v / 2) (v % 2) (2 ^ n) hr (Nat.pow_pos (by omega))
    rw [hmod]
    omega
  done

/-- Crossover cannot create a value. If neither parent can supply value `v` at
field `g`, the child cannot either: selection copies, it does not invent.
This is the formal core of "crossover cannot repair a support hole". -/
theorem compose_field_ne (a b : Bytes) (sel : Nat) (fs : List (Nat × Field))
    (j : Nat) (g : Field) (v : Nat)
    (ha : a.size = 16) (hb : b.size = 16)
    (hmem : (j, g) ∈ fs)
    (hvalid : ∀ p ∈ fs, p.2.start + p.2.length ≤ 128)
    (hg : g.start + g.length ≤ 128)
    (hnodup : fs.Nodup)
    (hdisj : ∀ p ∈ fs, p ≠ (j, g) → p.2.start + p.2.length ≤ g.start ∨ g.start + g.length ≤ p.2.start)
    (hna : getField a g.start g.length ≠ v)
    (hnb : getField b g.start g.length ≠ v) :
    getField (compose fs a b sel) g.start g.length ≠ v := by
  unfold compose
  rw [composeAux_select a b sel fs j g defaultBytes hmem defaultBytes_size ha hb hvalid hg hnodup hdisj]
  cases sel.testBit j with
  | false => simp; exact hnb
  | true => simp; exact hna
  done
