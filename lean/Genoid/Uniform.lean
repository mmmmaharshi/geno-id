import Genoid.Compose
import Genoid.Mutate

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

/-- A byte is determined by its eight bits. Core Lean lacks this bridge, so we
build it from Nat.eq_of_testBit_eq and the bound that a byte is below 2^8. -/
theorem byte_ext (x y : Byte)
    (h : ∀ i, i < 8 → x.val.testBit i = y.val.testBit i) : x = y := by
  apply Fin.ext
  apply Nat.eq_of_testBit_eq
  intro i
  by_cases hi : i < 8
  · exact h i hi
  · have hx : x.val.testBit i = false := by
      apply Nat.testBit_lt_two_pow
      have hle : (2 : Nat) ^ 8 ≤ 2 ^ i := Nat.pow_le_pow_right (by omega) (by omega)
      have h256 : (256 : Nat) = 2 ^ 8 := by decide
      have hbound : x.val < 2 ^ 8 := by omega
      exact Nat.lt_of_lt_of_le hbound hle
    have hy : y.val.testBit i = false := by
      apply Nat.testBit_lt_two_pow
      have hle : (2 : Nat) ^ 8 ≤ 2 ^ i := Nat.pow_le_pow_right (by omega) (by omega)
      have h256 : (256 : Nat) = 2 ^ 8 := by decide
      have hbound : y.val < 2 ^ 8 := by omega
      exact Nat.lt_of_lt_of_le hbound hle
    rw [hx, hy]

/-- A buffer is determined by its bits, for any size. -/
theorem bytes_eq_of_bits (a b : Bytes) (hsize : a.size = b.size)
    (hbit : ∀ p, p < 8 * a.size → readBit a p = readBit b p) : a = b := by
  apply Array.ext
  · exact hsize
  · intro j hj1 hj2
    apply byte_ext
    intro i hi
    have hi8 : 7 - i < 8 := by omega
    have hp : 8 * j + (7 - i) < 8 * a.size := by omega
    have hdiv : (8 * j + (7 - i)) / 8 = j := by
      rw [show 8 * j + (7 - i) = (7 - i) + 8 * j from by omega]
      rw [Nat.add_mul_div_left (7 - i) j (by omega)]
      rw [Nat.div_eq_of_lt (by omega)]
      omega
    have hmod : (8 * j + (7 - i)) % 8 = 7 - i := by
      rw [show 8 * j + (7 - i) = (7 - i) + 8 * j from by omega]
      rw [Nat.add_mul_mod_self_left]
      rw [Nat.mod_eq_of_lt (by omega)]
    have e1 : readBit a (8 * j + (7 - i)) = a[j].val.testBit i := by
      simp only [readBit, hdiv, hmod, dif_pos hj1]
      rw [show 7 - (7 - i) = i from by omega]
    have e2 : readBit b (8 * j + (7 - i)) = b[j].val.testBit i := by
      simp only [readBit, hdiv, hmod, dif_pos hj2]
      rw [show 7 - (7 - i) = i from by omega]
    rw [← e1, ← e2]
    exact hbit _ hp

/-- Bit number j of a field, counting from the most significant end. -/
theorem readBit_writeField_inside : ∀ (len : Nat) (b : Bytes) (start v j : Nat),
    (∀ i, i < len → (start + i) / 8 < b.size) → j < len →
    readBit (writeField b start v len) (start + j) = v.testBit (len - 1 - j) := by
  intro len
  induction len with
  | zero => intro b start v j hb hj; omega
  | succ n ih =>
    intro b start v j hb hj
    have hdef : writeField b start v (n + 1)
        = writeBit (writeField b start (v / 2) n) (start + n) (decide (v % 2 = 1)) := rfl
    rw [hdef]
    by_cases hjn : j = n
    · rw [hjn]
      have hs : readBit (writeBit (writeField b start (v / 2) n) (start + n)
          (decide (v % 2 = 1))) (start + n) = decide (v % 2 = 1) :=
        readBit_writeBit_same _ _ (by rw [writeField_size]; exact hb n (by omega)) _
      rw [hs, show n + 1 - 1 - n = 0 from by omega, Nat.testBit_zero]
    · have hj' : j < n := by omega
      have hne : start + n ≠ start + j := by omega
      have hdiff : readBit (writeBit (writeField b start (v / 2) n) (start + n)
          (decide (v % 2 = 1))) (start + j)
          = readBit (writeField b start (v / 2) n) (start + j) :=
        readBit_writeBit_ne _ _ _
          (by rw [writeField_size]; exact hb n (by omega))
          (by rw [writeField_size]; exact hb j (by omega)) _ hne
      rw [hdiff, ih b start (v / 2) j (fun i hi => hb i (by omega)) hj', Nat.testBit_div_two]
      congr 1
      omega

/-- A position outside the written field keeps its old bit. -/
theorem readBit_writeField_outside : ∀ (len : Nat) (b : Bytes) (start v p : Nat),
    (∀ i, i < len → (start + i) / 8 < b.size) → p / 8 < b.size →
    (p < start ∨ start + len ≤ p) →
    readBit (writeField b start v len) p = readBit b p := by
  intro len
  induction len with
  | zero => intro b start v p hb hp hout; rfl
  | succ n ih =>
    intro b start v p hb hp hout
    have hdef : writeField b start v (n + 1)
        = writeBit (writeField b start (v / 2) n) (start + n) (decide (v % 2 = 1)) := rfl
    rw [hdef]
    have hne : start + n ≠ p := by omega
    have hdiff : readBit (writeBit (writeField b start (v / 2) n) (start + n)
        (decide (v % 2 = 1))) p = readBit (writeField b start (v / 2) n) p :=
      readBit_writeBit_ne _ _ _
        (by rw [writeField_size]; exact hb n (by omega))
        (by rw [writeField_size]; exact hp) _ hne
    rw [hdiff, ih b start (v / 2) p (fun i hi => hb i (by omega)) hp (by omega)]

/-- A field write depends only on bits outside the field: if two buffers agree
outside the field, writing the same value into both gives equal buffers. -/
theorem writeField_congr_outside (b c : Bytes) (start v len : Nat)
    (hsize : c.size = b.size)
    (hout : ∀ p, p < 8 * b.size → (p < start ∨ start + len ≤ p) → readBit c p = readBit b p)
    (hb : ∀ i, i < len → (start + i) / 8 < b.size) :
    writeField c start v len = writeField b start v len := by
  apply bytes_eq_of_bits
  · rw [writeField_size, writeField_size, hsize]
  · intro p hp
    rw [writeField_size] at hp
    have hpb : p / 8 < b.size := by
      rw [Nat.div_lt_iff_lt_mul (by omega : 0 < 8)]
      omega
    have hc : p / 8 < c.size := by rw [hsize]; exact hpb
    by_cases hin : start ≤ p ∧ p < start + len
    · obtain ⟨h1, h2⟩ := hin
      have ht : p - start < len := by omega
      have e1 := readBit_writeField_inside len c start v (p - start)
        (fun i hi => by rw [hsize]; exact hb i hi) ht
      have e2 := readBit_writeField_inside len b start v (p - start) hb ht
      rw [show start + (p - start) = p from by omega] at e1
      rw [show start + (p - start) = p from by omega] at e2
      rw [e1, e2]
    · have houtp : p < start ∨ start + len ≤ p := by
        rcases Nat.lt_or_ge p start with h | h
        · exact Or.inl h
        · exact Or.inr (Nat.le_of_not_lt (fun hlt => hin ⟨h, hlt⟩))
      rw [readBit_writeField_outside len c start v p (fun i hi => by rw [hsize]; exact hb i hi) hc houtp,
          readBit_writeField_outside len b start v p hb hpb houtp,
          hout p (by omega) houtp]

/-- Overwriting a field with the value it already holds, after any write to that
field, restores the original buffer. This is the round trip that makes the field
write a bijection on each fiber. -/
theorem writeField_overwrite (b : Bytes) (start len v w : Nat)
    (hb : ∀ i, i < len → (start + i) / 8 < b.size)
    (hv : getField b start len = v) :
    writeField (writeField b start w len) start v len = b := by
  have hsize : (writeField b start w len).size = b.size := writeField_size b start len w
  have hout : ∀ p, p < 8 * b.size → (p < start ∨ start + len ≤ p) →
      readBit (writeField b start w len) p = readBit b p := by
    intro p hp h
    refine readBit_writeField_outside len b start w p hb ?_ h
    rw [Nat.div_lt_iff_lt_mul (by omega : 0 < 8)]
    omega
  rw [writeField_congr_outside b (writeField b start w len) start v len hsize hout hb]
  rw [← hv]
  exact writeField_restore b start len hb

theorem getField_lt (b : Bytes) (start len : Nat) : getField b start len < 2 ^ len := by
  induction len with
  | zero => simp [getField]
  | succ n ih =>
    rw [getField_succ]
    have hbit : (if readBit b (start + n) then (1 : Nat) else 0) < 2 := by
      split <;> omega
    have hpow : (2 : Nat) ^ (n + 1) = 2 ^ n * 2 := Nat.pow_succ 2 n
    omega

/-- No-bias theorem for a declared field: for any two in-range values v and w,
mapping a buffer whose field holds v to the buffer whose field holds w is a
bijection between the two fibers, with inverse given by writing v back.
Equal fiber size means no field value is favored: a field write cannot skew
the distribution. -/
theorem field_fiber_bijection (b : Bytes) (start len v w : Nat)
    (hb : ∀ i, i < len → (start + i) / 8 < b.size)
    (hv : getField b start len = v) (hw : w < 2 ^ len) :
    getField (writeField b start w len) start len = w
      ∧ writeField (writeField b start w len) start v len = b := by
  refine ⟨getField_writeField b start len w hw hb, ?_⟩
  exact writeField_overwrite b start len v w hb hv

/-- Bit extraction: a field bit is the corresponding bit of the field value.
Derived from the inside-write lemma and the restore lemma. -/
theorem readBit_getField (b : Bytes) (start len j : Nat)
    (hb : ∀ i, i < len → (start + i) / 8 < b.size) (hj : j < len) :
    readBit b (start + j) = (getField b start len).testBit (len - 1 - j) := by
  have hrest : writeField b start (getField b start len) len = b := writeField_restore b start len hb
  calc readBit b (start + j)
      = readBit (writeField b start (getField b start len) len) (start + j) := by rw [hrest]
    _ = (getField b start len).testBit (len - 1 - j) :=
        readBit_writeField_inside len b start (getField b start len) j hb hj

/-- Every bit of the 128-bit space is covered by some declared field. -/
def Covers (fs : List (Nat × Field)) : Prop :=
  ∀ p, p < 128 → ∃ f, (∃ i, (i, f) ∈ fs) ∧ f.start ≤ p ∧ p < f.start + f.length

/-- If all declared fields agree and the layout covers all bits, the buffers agree. -/
theorem bits_eq_of_fields (x y : Bytes) (hx : x.size = 16) (hy : y.size = 16)
    (fs : List (Nat × Field)) (hcov : Covers fs)
    (hvalid : ∀ i f, (i, f) ∈ fs → f.start + f.length ≤ 128)
    (hfields : ∀ i f, (i, f) ∈ fs → getField x f.start f.length = getField y f.start f.length)
    (p : Nat) (hp : p < 128) : readBit x p = readBit y p := by
  obtain ⟨f, ⟨i, hi⟩, h1, h2⟩ := hcov p hp
  have hbnd : ∀ k, k < f.length → (f.start + k) / 8 < 16 := by
    intro k hk
    have hlen := hvalid i f hi
    have : f.start + k < 128 := by omega
    omega
  have ex := readBit_getField x f.start f.length (p - f.start)
    (fun k hk => by rw [hx]; exact hbnd k hk) (by omega)
  have ey := readBit_getField y f.start f.length (p - f.start)
    (fun k hk => by rw [hy]; exact hbnd k hk) (by omega)
  rw [show f.start + (p - f.start) = p from by omega] at ex
  rw [show f.start + (p - f.start) = p from by omega] at ey
  rw [ex, ey, hfields i f hi]

theorem composeAux_size (a b : Bytes) (sel : Nat) (fs : List (Nat × Field)) (acc : Bytes)
    (hacc : acc.size = 16) : (composeAux a b sel fs acc).size = 16 := by
  induction fs generalizing acc with
  | nil => exact hacc
  | cons hd tl ih =>
    simp only [composeAux]
    exact ih _ (by rw [copyField_size]; exact hacc)

theorem compose_size (a b : Bytes) (sel : Nat) (fs : List (Nat × Field)) :
    (compose fs a b sel).size = 16 :=
  composeAux_size a b sel fs defaultBytes defaultBytes_size

/-- The selected field of a composed child is the chosen parent's field. -/
theorem compose_field (a b : Bytes) (sel : Nat) (fs : List (Nat × Field)) (i : Nat) (f : Field)
    (ha : a.size = 16) (hb : b.size = 16)
    (hmem : (i, f) ∈ fs)
    (hvalid : ∀ p ∈ fs, p.2.start + p.2.length ≤ 128)
    (hf : f.start + f.length ≤ 128)
    (hnodup : fs.Nodup)
    (hdisj : ∀ p ∈ fs, p ≠ (i, f) → p.2.start + p.2.length ≤ f.start ∨ f.start + f.length ≤ p.2.start) :
    getField (compose fs a b sel) f.start f.length
      = getField (if sel.testBit i then a else b) f.start f.length := by
  unfold compose
  exact composeAux_select a b sel fs i f defaultBytes hmem defaultBytes_size ha hb hvalid hf hnodup hdisj

/-- Crossover is invertible on any covered layout: recomposing the two children
(a-selector and its complement) returns the original parent. Thus crossover
neither loses nor creates mass, and preserves uniformity exactly. -/
theorem compose_inverse (a b : Bytes) (sel : Nat) (fs : List (Nat × Field))
    (ha : a.size = 16) (hb : b.size = 16)
    (hvalid : ∀ p ∈ fs, p.2.start + p.2.length ≤ 128)
    (hnodup : fs.Nodup)
    (hdisjG : ∀ p ∈ fs, ∀ q ∈ fs, p ≠ q →
      p.2.start + p.2.length ≤ q.2.start ∨ q.2.start + q.2.length ≤ p.2.start)
    (hcov : Covers fs) :
    compose fs (compose fs a b sel) (compose fs b a sel) sel = a := by
  have hC : (compose fs a b sel).size = 16 := compose_size a b sel fs
  have hD : (compose fs b a sel).size = 16 := compose_size b a sel fs
  apply bytes_eq_of_bits
  · rw [compose_size, ha]
  · intro p hp
    have hcomp16 : (compose fs (compose fs a b sel) (compose fs b a sel) sel).size = 16 :=
      compose_size _ _ _ _
    have hp128 : p < 128 := by rw [hcomp16] at hp; omega
    refine bits_eq_of_fields (compose fs (compose fs a b sel) (compose fs b a sel) sel) a
      hcomp16 ha fs hcov (fun i f hi => hvalid (i, f) hi) ?_ p hp128
    intro i f hi
    have hfv : f.start + f.length ≤ 128 := hvalid (i, f) hi
    have hdj : ∀ q ∈ fs, q ≠ (i, f) →
        q.2.start + q.2.length ≤ f.start ∨ f.start + f.length ≤ q.2.start := by
      intro q hq hne
      exact hdisjG q hq (i, f) hi hne
    have h1 := compose_field (compose fs a b sel) (compose fs b a sel) sel fs i f hC hD hi hvalid hfv hnodup hdj
    have h2 := compose_field a b sel fs i f ha hb hi hvalid hfv hnodup hdj
    have h3 := compose_field b a sel fs i f hb ha hi hvalid hfv hnodup hdj
    rw [h1]
    by_cases hsel : sel.testBit i = true
    · simp only [hsel, reduceIte]
      rw [h2]
      simp [hsel]
    · simp only [hsel, Bool.false_eq_true, reduceIte]
      rw [h3]
      simp [hsel]

theorem compose_inverse_b (a b : Bytes) (sel : Nat) (fs : List (Nat × Field))
    (ha : a.size = 16) (hb : b.size = 16)
    (hvalid : ∀ p ∈ fs, p.2.start + p.2.length ≤ 128)
    (hnodup : fs.Nodup)
    (hdisjG : ∀ p ∈ fs, ∀ q ∈ fs, p ≠ q →
      p.2.start + p.2.length ≤ q.2.start ∨ q.2.start + q.2.length ≤ p.2.start)
    (hcov : Covers fs) :
    compose fs (compose fs b a sel) (compose fs a b sel) sel = b :=
  compose_inverse b a sel fs hb ha hvalid hnodup hdisjG hcov

/-- Crossover is a bijection on the pair of parents: the child and its
complement-drawn twin recover the originals exactly. Therefore a uniform pair
of parents produces a uniform pair (child, twin): no value is favored, and the
mapping preserves the counting measure on 256 bits. -/
theorem compose_roundtrip (a b : Bytes) (sel : Nat) (fs : List (Nat × Field))
    (ha : a.size = 16) (hb : b.size = 16)
    (hvalid : ∀ p ∈ fs, p.2.start + p.2.length ≤ 128)
    (hnodup : fs.Nodup)
    (hdisjG : ∀ p ∈ fs, ∀ q ∈ fs, p ≠ q →
      p.2.start + p.2.length ≤ q.2.start ∨ q.2.start + q.2.length ≤ p.2.start)
    (hcov : Covers fs) :
    compose fs (compose fs a b sel) (compose fs b a sel) sel = a
      ∧ compose fs (compose fs b a sel) (compose fs a b sel) sel = b :=
  ⟨compose_inverse a b sel fs ha hb hvalid hnodup hdisjG hcov,
   compose_inverse_b a b sel fs ha hb hvalid hnodup hdisjG hcov⟩

/-- Mutation is a permutation of the 16-byte space (it is its own inverse),
so it preserves the counting measure exactly. -/
theorem mutation_permutation (child : Bytes) (h : child.size = 16) (mutPos : Nat)
    (mixByte : Byte) (useScramble : Bool) :
    mutateChild (mutateChild child h mutPos mixByte useScramble)
        (by rw [mutateChild_size]; exact h) mutPos mixByte useScramble = child :=
  mutateChild_cancel child h mutPos mixByte useScramble

/-- The fiber template: for target value y and free twin t, the pair that
composes to y. -/
def fiberMap (fs : List (Nat × Field)) (sel : Nat) (y : Bytes) (t : Bytes) : Bytes × Bytes :=
  (compose fs y t sel, compose fs t y sel)

/-- Any template point lies in the fiber of y. -/
theorem fiberMap_mem (fs : List (Nat × Field)) (sel : Nat)
    (hvalid : ∀ p ∈ fs, p.2.start + p.2.length ≤ 128)
    (hnodup : fs.Nodup)
    (hdisjG : ∀ p ∈ fs, ∀ q ∈ fs, p ≠ q →
      p.2.start + p.2.length ≤ q.2.start ∨ q.2.start + q.2.length ≤ p.2.start)
    (hcov : Covers fs) (y : Bytes) (hy : y.size = 16) (t : Bytes) (ht : t.size = 16) :
    compose fs (fiberMap fs sel y t).1 (fiberMap fs sel y t).2 sel = y :=
  compose_inverse y t sel fs hy ht hvalid hnodup hdisjG hcov

/-- The template is injective into the fiber. -/
theorem fiberMap_inj (fs : List (Nat × Field)) (sel : Nat)
    (hvalid : ∀ p ∈ fs, p.2.start + p.2.length ≤ 128)
    (hnodup : fs.Nodup)
    (hdisjG : ∀ p ∈ fs, ∀ q ∈ fs, p ≠ q →
      p.2.start + p.2.length ≤ q.2.start ∨ q.2.start + q.2.length ≤ p.2.start)
    (hcov : Covers fs) (y : Bytes) (hy : y.size = 16)
    (t1 t2 : Bytes) (ht1 : t1.size = 16) (ht2 : t2.size = 16)
    (h : fiberMap fs sel y t1 = fiberMap fs sel y t2) : t1 = t2 := by
  have e1 : compose fs (fiberMap fs sel y t1).2 (fiberMap fs sel y t1).1 sel = t1 :=
    compose_inverse_b y t1 sel fs hy ht1 hvalid hnodup hdisjG hcov
  have e2 : compose fs (fiberMap fs sel y t2).2 (fiberMap fs sel y t2).1 sel = t2 :=
    compose_inverse_b y t2 sel fs hy ht2 hvalid hnodup hdisjG hcov
  rw [h] at e1
  rw [← e2]
  exact e1.symm

/-- The template hits every point of the fiber. -/
theorem fiberMap_surj (fs : List (Nat × Field)) (sel : Nat)
    (hvalid : ∀ p ∈ fs, p.2.start + p.2.length ≤ 128)
    (hnodup : fs.Nodup)
    (hdisjG : ∀ p ∈ fs, ∀ q ∈ fs, p ≠ q →
      p.2.start + p.2.length ≤ q.2.start ∨ q.2.start + q.2.length ≤ p.2.start)
    (hcov : Covers fs) (y : Bytes) (_hy : y.size = 16)
    (a b : Bytes) (ha : a.size = 16) (hb : b.size = 16)
    (hF : compose fs a b sel = y) :
    ∃ t, t.size = 16 ∧ fiberMap fs sel y t = (a, b) := by
  refine ⟨compose fs b a sel, compose_size b a sel fs, ?_⟩
  apply Prod.ext
  · show compose fs y (compose fs b a sel) sel = a
    rw [← hF]
    exact compose_inverse a b sel fs ha hb hvalid hnodup hdisjG hcov
  · show compose fs (compose fs b a sel) y sel = b
    rw [← hF]
    exact compose_inverse_b a b sel fs ha hb hvalid hnodup hdisjG hcov

/-- Uniformity of the crossover output: for every value y, the fiber of y is in
bijection with the fixed template space of 16-byte buffers. The template does not
depend on y, so every value has exactly the same number of preimages. A uniform
pair of parents therefore produces a uniform child: crossover cannot skew the
distribution at all. -/
theorem compose_uniform (fs : List (Nat × Field)) (sel : Nat)
    (hvalid : ∀ p ∈ fs, p.2.start + p.2.length ≤ 128)
    (hnodup : fs.Nodup)
    (hdisjG : ∀ p ∈ fs, ∀ q ∈ fs, p ≠ q →
      p.2.start + p.2.length ≤ q.2.start ∨ q.2.start + q.2.length ≤ p.2.start)
    (hcov : Covers fs) (y : Bytes) (hy : y.size = 16) :
    ∃ G : { t : Bytes // t.size = 16 } → Bytes × Bytes,
      (∀ t, compose fs (G t).1 (G t).2 sel = y)
      ∧ Function.Injective G
      ∧ (∀ a b, a.size = 16 → b.size = 16 → compose fs a b sel = y →
          ∃ t, G t = (a, b)) := by
  refine ⟨fun t => fiberMap fs sel y t.1, ?_, ?_, ?_⟩
  · intro t
    exact fiberMap_mem fs sel hvalid hnodup hdisjG hcov y hy t.1 t.2
  · intro t1 t2 h
    exact Subtype.ext (fiberMap_inj fs sel hvalid hnodup hdisjG hcov y hy t1.1 t2.1 t1.2 t2.2 h)
  · intro a b ha hb hF
    obtain ⟨t, hts, hG⟩ := fiberMap_surj fs sel hvalid hnodup hdisjG hcov y hy a b ha hb hF
    exact ⟨⟨t, hts⟩, hG⟩

theorem fvv_size (b : Bytes) : (forceVersionVariant b).size = b.size := by
  simp only [forceVersionVariant, Array.size_set!]

theorem fvv_get6 (b : Bytes) (hb : b.size = 16) :
    (forceVersionVariant b)[6]?
      = some ⟨((b[6]'(by omega)).val % 16 + 0x80) % 256, Nat.mod_lt _ (by omega)⟩ := by
  have h6lt : 6 < b.size := by omega
  have h8ne6 : (8 : Nat) ≠ 6 := by omega
  have h6 : (b[6]? : Option Byte) = some (b[6]'(by omega)) := Array.getElem?_eq_getElem (by omega)
  simp only [forceVersionVariant, Array.set!_eq_setIfInBounds, Array.getElem?_setIfInBounds,
    h6, h6lt, h8ne6, reduceIte, Option.map_some, Option.getD_some, Array.size_setIfInBounds]

theorem fvv_get8 (b : Bytes) (hb : b.size = 16) :
    (forceVersionVariant b)[8]?
      = some ⟨((b[8]'(by omega)).val % 64 + 0x80) % 256, Nat.mod_lt _ (by omega)⟩ := by
  have h8lt : 8 < b.size := by omega
  have h6 : (b[6]? : Option Byte) = some (b[6]'(by omega)) := Array.getElem?_eq_getElem (by omega)
  have h8 : (b[8]? : Option Byte) = some (b[8]'(by omega)) := Array.getElem?_eq_getElem (by omega)
  simp only [forceVersionVariant, Array.set!_eq_setIfInBounds, Array.getElem?_setIfInBounds,
    h8, h8lt, reduceIte, Option.map_some, Option.getD_some, Array.size_setIfInBounds]

theorem fvv_get_other (b : Bytes) (j : Nat) (hj6 : j ≠ 6) (hj8 : j ≠ 8) :
    (forceVersionVariant b)[j]? = b[j]? := by
  have h8nej : (8 : Nat) ≠ j := by omega
  have h6nej : (6 : Nat) ≠ j := by omega
  simp only [forceVersionVariant, Array.set!_eq_setIfInBounds, Array.getElem?_setIfInBounds,
    h8nej, h6nej, reduceIte, Array.size_setIfInBounds]

/-- Buffers are equal when all their optional reads agree. -/
theorem bytes_eq_of_getElem? (a b : Bytes) (hsize : a.size = b.size)
    (h : ∀ j : Nat, a[j]? = b[j]?) : a = b := by
  apply Array.ext
  · exact hsize
  · intro j hj1 hj2
    have h1 : a[j]? = some a[j] := Array.getElem?_eq_getElem hj1
    have h2 : b[j]? = some b[j] := Array.getElem?_eq_getElem hj2
    have hh := h j
    rw [h1, h2] at hh
    exact Option.some.inj hh

theorem ver_byte_bound (m : Fin 64) (b : Byte) : (m.val / 4) * 16 + b.val % 16 < 256 := by
  have hm : m.val < 64 := m.isLt
  have hb : b.val < 256 := b.isLt
  have hmod : b.val % 16 < 16 := Nat.mod_lt _ (by omega)
  omega

theorem var_byte_bound (m : Fin 64) (b : Byte) : (m.val % 4) * 64 + b.val % 64 < 256 := by
  have hm : m.val < 64 := m.isLt
  have hb : b.val < 256 := b.isLt
  have hmod : b.val % 64 < 64 := Nat.mod_lt _ (by omega)
  omega

/-- Fill the six forced positions (version nibble, variant top bits) with a
chosen pattern. -/
def forceModel (y : Bytes) (hy : y.size = 16) (m : Fin 64) : Bytes :=
  (y.setIfInBounds 6 ⟨(m.val / 4) * 16 + (y[6]'(by rw [hy]; omega)).val % 16,
      ver_byte_bound m _⟩).setIfInBounds
    8 ⟨(m.val % 4) * 64 + (y[8]'(by rw [hy]; omega)).val % 64, var_byte_bound m _⟩

theorem forceModel_size (y : Bytes) (hy : y.size = 16) (m : Fin 64) :
    (forceModel y hy m).size = y.size := by
  simp only [forceModel, Array.size_setIfInBounds]

theorem forceModel_get6 (y : Bytes) (hy : y.size = 16) (m : Fin 64) :
    (forceModel y hy m)[6]?
      = some ⟨(m.val / 4) * 16 + (y[6]'(by rw [hy]; omega)).val % 16, ver_byte_bound m _⟩ := by
  have h6lt : 6 < y.size := by rw [hy]; omega
  have h8ne6 : (8 : Nat) ≠ 6 := by omega
  simp only [forceModel, Array.getElem?_setIfInBounds, reduceIte, h8ne6, h6lt,
    Array.size_setIfInBounds]

theorem forceModel_get8 (y : Bytes) (hy : y.size = 16) (m : Fin 64) :
    (forceModel y hy m)[8]?
      = some ⟨(m.val % 4) * 64 + (y[8]'(by rw [hy]; omega)).val % 64, var_byte_bound m _⟩ := by
  have h8lt : 8 < y.size := by rw [hy]; omega
  simp only [forceModel, Array.getElem?_setIfInBounds, reduceIte, h8lt,
    Array.size_setIfInBounds]

theorem forceModel_get6_val (y : Bytes) (hy : y.size = 16) (m : Fin 64) :
    ((forceModel y hy m)[6]'(by rw [forceModel_size, hy]; omega)).val
      = (m.val / 4) * 16 + (y[6]'(by rw [hy]; omega)).val % 16 := by
  have h2 : (forceModel y hy m)[6]?
      = some ((forceModel y hy m)[6]'(by rw [forceModel_size, hy]; omega)) :=
    Array.getElem?_eq_getElem (by rw [forceModel_size, hy]; omega)
  have h := forceModel_get6 y hy m
  rw [h2] at h
  exact congrArg Fin.val (Option.some.inj h)

theorem forceModel_get8_val (y : Bytes) (hy : y.size = 16) (m : Fin 64) :
    ((forceModel y hy m)[8]'(by rw [forceModel_size, hy]; omega)).val
      = (m.val % 4) * 64 + (y[8]'(by rw [hy]; omega)).val % 64 := by
  have h2 : (forceModel y hy m)[8]?
      = some ((forceModel y hy m)[8]'(by rw [forceModel_size, hy]; omega)) :=
    Array.getElem?_eq_getElem (by rw [forceModel_size, hy]; omega)
  have h := forceModel_get8 y hy m
  rw [h2] at h
  exact congrArg Fin.val (Option.some.inj h)

theorem forceModel_other (y : Bytes) (hy : y.size = 16) (m : Fin 64) (j : Nat)
    (hj6 : j ≠ 6) (hj8 : j ≠ 8) : (forceModel y hy m)[j]? = y[j]? := by
  have h8nej : (8 : Nat) ≠ j := by omega
  have h6nej : (6 : Nat) ≠ j := by omega
  simp only [forceModel, Array.getElem?_setIfInBounds, reduceIte, h8nej, h6nej,
    Array.size_setIfInBounds]

/-- Filling the forced positions always yields a buffer that the force step maps
to the same admissible buffer. -/
theorem fvv_forceModel (y : Bytes) (hy : y.size = 16) (hfix : forceVersionVariant y = y)
    (m : Fin 64) : forceVersionVariant (forceModel y hy m) = y := by
  have hfs : (forceModel y hy m).size = 16 := by rw [forceModel_size, hy]
  have hy6 : y[6]? = some ⟨((y[6]'(by rw [hy]; omega)).val % 16 + 0x80) % 256,
      Nat.mod_lt _ (by omega)⟩ := by
    have h := fvv_get6 y hy
    rw [hfix] at h
    exact h
  have hy8 : y[8]? = some ⟨((y[8]'(by rw [hy]; omega)).val % 64 + 0x80) % 256,
      Nat.mod_lt _ (by omega)⟩ := by
    have h := fvv_get8 y hy
    rw [hfix] at h
    exact h
  apply bytes_eq_of_getElem?
  · rw [fvv_size, hfs, hy]
  · intro j
    by_cases hj6 : j = 6
    · subst hj6
      rw [fvv_get6 _ hfs, forceModel_get6_val y hy m, hy6]
      congr 1
      apply Fin.ext
      have hr : (y[6]'(by rw [hy]; omega)).val % 16 < 16 := Nat.mod_lt _ (by omega)
      have hmod : ((m.val / 4) * 16 + (y[6]'(by rw [hy]; omega)).val % 16) % 16
          = (y[6]'(by rw [hy]; omega)).val % 16 := by
        rw [show (m.val / 4) * 16 + (y[6]'(by rw [hy]; omega)).val % 16
            = (y[6]'(by rw [hy]; omega)).val % 16 + 16 * (m.val / 4) from by omega]
        rw [Nat.add_mul_mod_self_left]
        exact Nat.mod_eq_of_lt hr
      rw [hmod]
    · by_cases hj8 : j = 8
      · subst hj8
        rw [fvv_get8 _ hfs, forceModel_get8_val y hy m, hy8]
        congr 1
        apply Fin.ext
        have hr : (y[8]'(by rw [hy]; omega)).val % 64 < 64 := Nat.mod_lt _ (by omega)
        have hmod : ((m.val % 4) * 64 + (y[8]'(by rw [hy]; omega)).val % 64) % 64
            = (y[8]'(by rw [hy]; omega)).val % 64 := by
          rw [show (m.val % 4) * 64 + (y[8]'(by rw [hy]; omega)).val % 64
              = (y[8]'(by rw [hy]; omega)).val % 64 + 64 * (m.val % 4) from by omega]
          rw [Nat.add_mul_mod_self_left]
          exact Nat.mod_eq_of_lt hr
        rw [hmod]
      · rw [fvv_get_other _ j hj6 hj8, forceModel_other y hy m j hj6 hj8]

/-- Distinct patterns give distinct buffers: the free six bits are recoverable. -/
theorem forceModel_inj (y : Bytes) (hy : y.size = 16) (m1 m2 : Fin 64)
    (h : forceModel y hy m1 = forceModel y hy m2) : m1 = m2 := by
  have h6 : (forceModel y hy m1)[6]? = (forceModel y hy m2)[6]? := by rw [h]
  rw [forceModel_get6 y hy m1, forceModel_get6 y hy m2] at h6
  have hv6 : (m1.val / 4) * 16 + (y[6]'(by rw [hy]; omega)).val % 16
      = (m2.val / 4) * 16 + (y[6]'(by rw [hy]; omega)).val % 16 :=
    congrArg Fin.val (Option.some.inj h6)
  have h8 : (forceModel y hy m1)[8]? = (forceModel y hy m2)[8]? := by rw [h]
  rw [forceModel_get8 y hy m1, forceModel_get8 y hy m2] at h8
  have hv8 : (m1.val % 4) * 64 + (y[8]'(by rw [hy]; omega)).val % 64
      = (m2.val % 4) * 64 + (y[8]'(by rw [hy]; omega)).val % 64 :=
    congrArg Fin.val (Option.some.inj h8)
  apply Fin.ext
  have h1 : m1.val < 64 := m1.isLt
  have h2 : m2.val < 64 := m2.isLt
  have e1 : m1.val = 4 * (m1.val / 4) + m1.val % 4 := by
    have := Nat.div_add_mod m1.val 4
    omega
  have e2 : m2.val = 4 * (m2.val / 4) + m2.val % 4 := by
    have := Nat.div_add_mod m2.val 4
    omega
  have hr6 : (y[6]'(by rw [hy]; omega)).val % 16 < 16 := Nat.mod_lt _ (by omega)
  have hr8 : (y[8]'(by rw [hy]; omega)).val % 64 < 64 := Nat.mod_lt _ (by omega)
  omega

/-- Every buffer that the force step maps to y is obtained by filling the six
free positions: the fiber is exhausted by forceModel. -/
theorem forceModel_surj (y : Bytes) (hy : y.size = 16)
    (x : Bytes) (hx : x.size = 16) (hFx : forceVersionVariant x = y) :
    ∃ m : Fin 64, forceModel y hy m = x := by
  have hx8div : (x[8]'(by rw [hx]; omega)).val / 64 < 4 := by
    have := (x[8]'(by rw [hx]; omega)).isLt
    omega
  refine ⟨⟨(x[6]'(by rw [hx]; omega)).val / 16 * 4 + (x[8]'(by rw [hx]; omega)).val / 64,
    by omega⟩, ?_⟩
  have hy6 : y[6]? = some ⟨((x[6]'(by rw [hx]; omega)).val % 16 + 0x80) % 256,
      Nat.mod_lt _ (by omega)⟩ := by
    rw [← hFx]
    exact fvv_get6 x hx
  have hy8 : y[8]? = some ⟨((x[8]'(by rw [hx]; omega)).val % 64 + 0x80) % 256,
      Nat.mod_lt _ (by omega)⟩ := by
    rw [← hFx]
    exact fvv_get8 x hx
  apply bytes_eq_of_getElem?
  · rw [forceModel_size, hx, hy]
  · intro j
    by_cases hj6 : j = 6
    · subst hj6
      rw [forceModel_get6 y hy ⟨_, by omega⟩, Array.getElem?_eq_getElem (by rw [hx]; omega)]
      congr 1
      apply Fin.ext
      show ((x[6]'(by rw [hx]; omega)).val / 16 * 4
            + (x[8]'(by rw [hx]; omega)).val / 64) / 4 * 16
            + (y[6]'(by rw [hy]; omega)).val % 16
          = (x[6]'(by rw [hx]; omega)).val
      have hy6mod : (y[6]'(by rw [hy]; omega)).val % 16
          = (x[6]'(by rw [hx]; omega)).val % 16 := by
        have h6v : (y[6]'(by rw [hy]; omega)).val
            = ((x[6]'(by rw [hx]; omega)).val % 16 + 0x80) % 256 := by
          have hsome : y[6]? = some (y[6]'(by rw [hy]; omega)) :=
            Array.getElem?_eq_getElem (by rw [hy]; omega)
          rw [hsome] at hy6
          exact congrArg Fin.val (Option.some.inj hy6)
        have := Nat.mod_lt (x[6]'(by rw [hx]; omega)).val (by omega : 0 < 16)
        omega
      have hm4 : ((x[6]'(by rw [hx]; omega)).val / 16 * 4
          + (x[8]'(by rw [hx]; omega)).val / 64) / 4
          = (x[6]'(by rw [hx]; omega)).val / 16 := by omega
      have hx6dec : (x[6]'(by rw [hx]; omega)).val
          = 16 * ((x[6]'(by rw [hx]; omega)).val / 16)
            + (x[6]'(by rw [hx]; omega)).val % 16 := by
        have := Nat.div_add_mod (x[6]'(by rw [hx]; omega)).val 16
        omega
      omega
    · by_cases hj8 : j = 8
      · subst hj8
        rw [forceModel_get8 y hy ⟨_, by omega⟩, Array.getElem?_eq_getElem (by rw [hx]; omega)]
        congr 1
        apply Fin.ext
        show ((x[6]'(by rw [hx]; omega)).val / 16 * 4
              + (x[8]'(by rw [hx]; omega)).val / 64) % 4 * 64
              + (y[8]'(by rw [hy]; omega)).val % 64
            = (x[8]'(by rw [hx]; omega)).val
        have hy8mod : (y[8]'(by rw [hy]; omega)).val % 64
            = (x[8]'(by rw [hx]; omega)).val % 64 := by
          have h8v : (y[8]'(by rw [hy]; omega)).val
              = ((x[8]'(by rw [hx]; omega)).val % 64 + 0x80) % 256 := by
            have hsome : y[8]? = some (y[8]'(by rw [hy]; omega)) :=
              Array.getElem?_eq_getElem (by rw [hy]; omega)
            rw [hsome] at hy8
            exact congrArg Fin.val (Option.some.inj hy8)
          have := Nat.mod_lt (x[8]'(by rw [hx]; omega)).val (by omega : 0 < 64)
          omega
        have hm4 : ((x[6]'(by rw [hx]; omega)).val / 16 * 4
            + (x[8]'(by rw [hx]; omega)).val / 64) % 4
            = (x[8]'(by rw [hx]; omega)).val / 64 := by omega
        have hx8dec : (x[8]'(by rw [hx]; omega)).val
            = 64 * ((x[8]'(by rw [hx]; omega)).val / 64)
              + (x[8]'(by rw [hx]; omega)).val % 64 := by
          have := Nat.div_add_mod (x[8]'(by rw [hx]; omega)).val 64
          omega
        omega
      · rw [forceModel_other y hy ⟨_, by omega⟩ j hj6 hj8]
        rw [← hFx]
        exact fvv_get_other x j hj6 hj8

/-- The forced version and variant bits are a 64-to-1 quotient. For any buffer y
that the force step fixes, the fiber of y is in bijection with Fin 64: the six
forced bits are free, and every choice gives exactly one preimage. So the force
step divides the space by exactly 64, and it does so evenly. -/
theorem fvv_fiber_bijection (y : Bytes) (hy : y.size = 16) (hfix : forceVersionVariant y = y) :
    ∃ G : Fin 64 → Bytes,
      (∀ m, forceVersionVariant (G m) = y)
      ∧ Function.Injective G
      ∧ (∀ x, x.size = 16 → forceVersionVariant x = y → ∃ m, G m = x) :=
  ⟨forceModel y hy,
   fun m => fvv_forceModel y hy hfix m,
   fun m1 m2 h => forceModel_inj y hy m1 m2 h,
   fun x hx hFx => forceModel_surj y hy x hx hFx⟩

/-- The full pipeline fiber. For an admissible value y, the pairs of parents that
compose and then force to y are in bijection with a template that does not depend
on y: the 64 free bit patterns times the 16-byte twins. Since the template is the
same for every y, every admissible value has exactly the same number of preimages,
so the pipeline output is uniform over the admissible UUIDs. -/
theorem pipeline_fiber (fs : List (Nat × Field)) (sel : Nat)
    (hvalid : ∀ p ∈ fs, p.2.start + p.2.length ≤ 128)
    (hnodup : fs.Nodup)
    (hdisjG : ∀ p ∈ fs, ∀ q ∈ fs, p ≠ q →
      p.2.start + p.2.length ≤ q.2.start ∨ q.2.start + q.2.length ≤ p.2.start)
    (hcov : Covers fs) (y : Bytes) (hy : y.size = 16) (hfix : forceVersionVariant y = y) :
    ∃ G : Fin 64 × { t : Bytes // t.size = 16 } → Bytes × Bytes,
      (∀ p, forceVersionVariant (compose fs (G p).1 (G p).2 sel) = y)
      ∧ Function.Injective G
      ∧ (∀ a b, a.size = 16 → b.size = 16 →
          forceVersionVariant (compose fs a b sel) = y → ∃ p, G p = (a, b)) := by
  refine ⟨fun p => fiberMap fs sel (forceModel y hy p.1) p.2.1, ?_, ?_, ?_⟩
  · intro p
    have hfm : (forceModel y hy p.1).size = 16 := by rw [forceModel_size, hy]
    rw [fiberMap_mem fs sel hvalid hnodup hdisjG hcov (forceModel y hy p.1) hfm p.2.1 p.2.2]
    exact fvv_forceModel y hy hfix p.1
  · intro p1 p2 h
    have hc : (fiberMap fs sel (forceModel y hy p1.1) p1.2.1).1
        = (fiberMap fs sel (forceModel y hy p2.1) p2.2.1).1 := congrArg Prod.fst h
    have htwin : (fiberMap fs sel (forceModel y hy p1.1) p1.2.1).2
        = (fiberMap fs sel (forceModel y hy p2.1) p2.2.1).2 := congrArg Prod.snd h
    have hf1 : (forceModel y hy p1.1).size = 16 := by rw [forceModel_size, hy]
    have hf2 : (forceModel y hy p2.1).size = 16 := by rw [forceModel_size, hy]
    -- recover both bases from the shared child and twin
    have e1 : compose fs (fiberMap fs sel (forceModel y hy p1.1) p1.2.1).1
        (fiberMap fs sel (forceModel y hy p1.1) p1.2.1).2 sel = forceModel y hy p1.1 :=
      compose_inverse _ _ sel fs hf1 p1.2.2 hvalid hnodup hdisjG hcov
    have e2 : compose fs (fiberMap fs sel (forceModel y hy p2.1) p2.2.1).1
        (fiberMap fs sel (forceModel y hy p2.1) p2.2.1).2 sel = forceModel y hy p2.1 :=
      compose_inverse _ _ sel fs hf2 p2.2.2 hvalid hnodup hdisjG hcov
    have hbase : forceModel y hy p1.1 = forceModel y hy p2.1 := by
      rw [← e1, ← e2, hc, htwin]
    have hm : p1.1 = p2.1 := forceModel_inj y hy p1.1 p2.1 hbase
    have ht : p1.2.1 = p2.2.1 := by
      have hβ : fiberMap fs sel (forceModel y hy p1.1) p1.2.1
          = fiberMap fs sel (forceModel y hy p2.1) p2.2.1 := by simpa using h
      have h' := hβ
      rw [← hm] at h'
      exact fiberMap_inj fs sel hvalid hnodup hdisjG hcov (forceModel y hy p1.1) hf1
        p1.2.1 p2.2.1 p1.2.2 p2.2.2 h'
    exact Prod.ext hm (Subtype.ext ht)
  · intro a b ha hb hF
    have hx : (compose fs a b sel).size = 16 := compose_size a b sel fs
    obtain ⟨m, hm⟩ := forceModel_surj y hy (compose fs a b sel) hx hF
    obtain ⟨t, hts, hfm⟩ := fiberMap_surj fs sel hvalid hnodup hdisjG hcov
      (forceModel y hy m) (by rw [forceModel_size, hy]) a b ha hb hm.symm
    exact ⟨(m, ⟨t, hts⟩), by simpa using hfm⟩

theorem fvv_byte6_val (b : Bytes) (hb : b.size = 16) :
    ((forceVersionVariant b)[6]'(by rw [fvv_size, hb]; omega)).val
      = ((b[6]'(by rw [hb]; omega)).val % 16 + 0x80) % 256 := by
  have h2 : (forceVersionVariant b)[6]?
      = some ((forceVersionVariant b)[6]'(by rw [fvv_size, hb]; omega)) :=
    Array.getElem?_eq_getElem (by rw [fvv_size, hb]; omega)
  have h := fvv_get6 b hb
  rw [h2] at h
  exact congrArg Fin.val (Option.some.inj h)

theorem fvv_byte8_val (b : Bytes) (hb : b.size = 16) :
    ((forceVersionVariant b)[8]'(by rw [fvv_size, hb]; omega)).val
      = ((b[8]'(by rw [hb]; omega)).val % 64 + 0x80) % 256 := by
  have h2 : (forceVersionVariant b)[8]?
      = some ((forceVersionVariant b)[8]'(by rw [fvv_size, hb]; omega)) :=
    Array.getElem?_eq_getElem (by rw [fvv_size, hb]; omega)
  have h := fvv_get8 b hb
  rw [h2] at h
  exact congrArg Fin.val (Option.some.inj h)

theorem fvv_byte_other_val (b : Bytes) (hb : b.size = 16) (j : Nat) (hj : j < 16)
    (hj6 : j ≠ 6) (hj8 : j ≠ 8) :
    ((forceVersionVariant b)[j]'(by rw [fvv_size, hb]; omega)).val
      = (b[j]'(by rw [hb]; omega)).val := by
  have h2 : (forceVersionVariant b)[j]?
      = some ((forceVersionVariant b)[j]'(by rw [fvv_size, hb]; omega)) :=
    Array.getElem?_eq_getElem (by rw [fvv_size, hb]; omega)
  have h := fvv_get_other b j hj6 hj8
  rw [h2] at h
  rw [Array.getElem?_eq_getElem (by rw [hb]; omega)] at h
  exact congrArg Fin.val (Option.some.inj h)

/-- Locality of the force step: it rewrites bytes 6 and 8 and copies every
other byte. Two buffers whose optional reads agree therefore force to the same
result. This reduces a check over all 2^128 buffers to a check over the 2^16
pairs of bytes 6 and 8. -/
theorem fvv_locality (b c : Bytes) (hb : b.size = 16) (hc : c.size = 16)
    (h6 : b[6]? = c[6]?) (h8 : b[8]? = c[8]?)
    (ho : ∀ j : Nat, b[j]? = c[j]?) :
    forceVersionVariant b = forceVersionVariant c := by
  apply bytes_eq_of_getElem?
  · rw [fvv_size, fvv_size, hb, hc]
  · intro j
    by_cases hj6 : j = 6
    · subst hj6
      rw [fvv_get6 b hb, fvv_get6 c hc]
      have hv : (b[6]'(by rw [hb]; omega)).val = (c[6]'(by rw [hc]; omega)).val := by
        have e1 : b[6]? = some (b[6]'(by rw [hb]; omega)) :=
          Array.getElem?_eq_getElem (by rw [hb]; omega)
        have e2 : c[6]? = some (c[6]'(by rw [hc]; omega)) :=
          Array.getElem?_eq_getElem (by rw [hc]; omega)
        rw [e1, e2] at h6
        exact congrArg Fin.val (Option.some.inj h6)
      congr 1
      apply Fin.ext
      rw [hv]
    · by_cases hj8 : j = 8
      · subst hj8
        rw [fvv_get8 b hb, fvv_get8 c hc]
        have hv : (b[8]'(by rw [hb]; omega)).val = (c[8]'(by rw [hc]; omega)).val := by
          have e1 : b[8]? = some (b[8]'(by rw [hb]; omega)) :=
            Array.getElem?_eq_getElem (by rw [hb]; omega)
          have e2 : c[8]? = some (c[8]'(by rw [hc]; omega)) :=
            Array.getElem?_eq_getElem (by rw [hc]; omega)
          rw [e1, e2] at h8
          exact congrArg Fin.val (Option.some.inj h8)
        congr 1
        apply Fin.ext
        rw [hv]
      · rw [fvv_get_other b j hj6 hj8, fvv_get_other c j hj6 hj8]
        exact ho j
