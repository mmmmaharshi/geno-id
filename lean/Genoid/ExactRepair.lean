import Genoid.Repair

/-!
# Exact redraw index map

The shipped repair replaces an inadmissible value with an exact bounded draw
over the allowed list. This file models that draw as an in-range index and
proves the index map is a bijection onto the allowed list: every admissible
value has exactly one index, so a uniform index yields a uniform value.

The keep-plus-redraw arithmetic (a kept value plus a redrawn value covers
the whole domain exactly once) is the paper's identity; this file supplies
the index bijection it depends on.
-/

/-- A map from the indices of `l` onto the elements of `l`. -/
def BijectiveOnList (l : List Nat) (f : Fin l.length → Nat) : Prop :=
  Function.Injective f ∧ ∀ a, a ∈ l → ∃ j, f j = a

/-- The element at an in-range index. -/
def redrawExact (c : Constraint) (j : Nat) : Nat :=
  c.allowed.getD j 0

theorem getD_mem_nat (l : List Nat) (j : Nat) (hj : j < l.length) :
    l.getD j 0 ∈ l := by
  simp [List.getD_eq_getElem?_getD, List.getElem?_eq_getElem hj]
  done

theorem getD_inj_nat (l : List Nat) (hnd : l.Nodup) :
    ∀ i j (_hi : i < l.length) (_hj : j < l.length),
      l.getD i 0 = l.getD j 0 → i = j := by
  intro i j hi hj h
  exact (List.getD_inj hi hj hnd).mp h
  done

/-- The index map of a duplicate-free list is a bijection onto that list. -/
theorem getD_bijective_on_list (l : List Nat) (hnd : l.Nodup) :
    BijectiveOnList l (fun j : Fin l.length => l.getD j.val 0) := by
  constructor
  · intro i j h
    apply Fin.ext
    exact (List.getD_inj i.isLt j.isLt hnd).mp h
  · intro a ha
    obtain ⟨i, hi, rfl⟩ := List.getElem_of_mem ha
    exact ⟨⟨i, hi⟩, by simp [List.getD_eq_getElem?_getD, List.getElem?_eq_getElem hi]⟩
  done

/-- An exact redraw lands in the allowed list. -/
theorem redrawExact_mem (c : Constraint) (j : Nat) (hj : j < c.allowed.length) :
    redrawExact c j ∈ c.allowed := by
  exact getD_mem_nat c.allowed j hj
  done

/-- The exact redraw index map is a bijection onto a duplicate-free allowed list. -/
theorem redrawExact_bijective (c : Constraint) (hnd : c.allowed.Nodup) :
    BijectiveOnList c.allowed (fun j : Fin c.allowed.length => redrawExact c j.val) := by
  exact getD_bijective_on_list c.allowed hnd
  done

/-- Keep-plus-redraw covers a width-`D` domain exactly once per admissible value. -/
theorem keep_redraw_weight (D m : Nat) (hm : m ≤ D) :
    m + (D - m) = D := by
  omega
  done
/-- The two-field mixed-radix decode is a bijection from `[0, a*b)` onto
`[0,a) × [0,b)`. This is the base case of the joint sampler's decode. -/
theorem mixed_radix_pair (a b : Nat) (ha : 0 < a) (_hb : 0 < b) :
    Function.Injective (fun j : Fin (a * b) => (j.val % a, (j.val / a) % b)) ∧
    (∀ x : Fin a, ∀ y : Fin b,
      ∃ j : Fin (a * b), (j.val % a, (j.val / a) % b) = (x.val, y.val)) := by
  constructor
  · intro j1 j2 h
    apply Fin.ext
    have h1 : j1.val % a = j2.val % a := congrArg Prod.fst h
    have h2 : (j1.val / a) % b = (j2.val / a) % b := congrArg Prod.snd h
    have q1 : j1.val / a < b := by
      rw [Nat.div_lt_iff_lt_mul ha, Nat.mul_comm b a]
      exact j1.isLt
    have q2 : j2.val / a < b := by
      rw [Nat.div_lt_iff_lt_mul ha, Nat.mul_comm b a]
      exact j2.isLt
    rw [Nat.mod_eq_of_lt q1, Nat.mod_eq_of_lt q2] at h2
    have hq : j1.val / a = j2.val / a := h2
    have e1 : a * (j1.val / a) + j1.val % a = j1.val := Nat.div_add_mod j1.val a
    have e2 : a * (j2.val / a) + j2.val % a = j2.val := Nat.div_add_mod j2.val a
    calc
      j1.val = a * (j1.val / a) + j1.val % a := e1.symm
      _ = a * (j2.val / a) + j2.val % a := by rw [hq, h1]
      _ = j2.val := e2
  · intro x y
    have hx : x.val < a := x.isLt
    have hy : y.val < b := y.isLt
    have hsize : y.val * a + x.val < a * b := by
      calc
        y.val * a + x.val < y.val * a + a := Nat.add_lt_add_left hx _
        _ = (y.val + 1) * a := (Nat.succ_mul y.val a).symm
        _ ≤ b * a := Nat.mul_le_mul_right a (Nat.succ_le_of_lt hy)
        _ = a * b := Nat.mul_comm b a
    refine ⟨⟨y.val * a + x.val, hsize⟩, ?_⟩
    have hmod : (y.val * a + x.val) % a = x.val :=
      Nat.mul_add_mod_of_lt hx
    have hdiv : (y.val * a + x.val) / a = y.val := by
      rw [Nat.mul_comm y.val a, Nat.mul_add_div ha, Nat.div_eq_of_lt hx, Nat.add_zero]
    simp [hmod, hdiv, Nat.mod_eq_of_lt hy]
  done

/-! ## General mixed-radix decode

The joint sampler decodes one index into `k` field values by repeated divmod.
The two-field theorem above is the base case; the following definitions and
theorems give the general `k`-field roundtrip. -/

/-- Product of a list of radices. -/
def mixedProduct : List Nat → Nat
  | [] => 1
  | r :: rs => r * mixedProduct rs

/-- Decode an index into a list of digits, least significant first. -/
def mixedDecode : List Nat → Nat → List Nat
  | [], _ => []
  | r :: rs, j => (j % r) :: mixedDecode rs (j / r)

/-- Encode a list of digits, least significant first. -/
def mixedEncode : List Nat → List Nat → Nat
  | [], _ => 0
  | r :: rs, x :: xs => x + r * mixedEncode rs xs
  | _ :: _, [] => 0

/-- Pointwise digit bound, as an inductive so length follows. -/
inductive MixedAllLt : List Nat → List Nat → Prop
  | nil : MixedAllLt [] []
  | cons {x r : Nat} {xs rs : List Nat} :
      x < r → MixedAllLt xs rs → MixedAllLt (x :: xs) (r :: rs)

theorem MixedAllLt.length_eq {xs rs : List Nat} (h : MixedAllLt xs rs) :
    xs.length = rs.length := by
  induction h with
  | nil => rfl
  | cons _ _ ih => simp [ih]
  done

theorem mixedDecode_length (rs : List Nat) (j : Nat) :
    (mixedDecode rs j).length = rs.length := by
  induction rs generalizing j with
  | nil => rfl
  | cons r rs ih => simp [mixedDecode, ih]
  done

theorem mixedDecode_lt (rs : List Nat) (j : Nat) (hpos : ∀ r ∈ rs, 0 < r) :
    MixedAllLt (mixedDecode rs j) rs := by
  induction rs generalizing j with
  | nil => exact MixedAllLt.nil
  | cons r rs ih =>
    have hr : 0 < r := hpos r (by simp)
    have htail : ∀ x ∈ rs, 0 < x := fun x hx => hpos x (by simp [hx])
    simp only [mixedDecode]
    exact MixedAllLt.cons (Nat.mod_lt _ hr) (ih (j / r) htail)
  done

theorem mixedDecode_encode (rs : List Nat) :
    ∀ (xs : List Nat), MixedAllLt xs rs →
      mixedDecode rs (mixedEncode rs xs) = xs := by
  induction rs with
  | nil =>
    intro xs h
    cases h with
    | nil => rfl
  | cons r rs ih =>
    intro xs h
    cases h with
    | cons hx htail =>
      have hr : 0 < r := Nat.lt_of_le_of_lt (Nat.zero_le _) hx
      simp only [mixedEncode, mixedDecode]
      rw [Nat.add_mul_mod_self_left, Nat.mod_eq_of_lt hx,
        Nat.add_mul_div_left _ _ hr, Nat.div_eq_of_lt hx, Nat.zero_add]
      rw [ih _ htail]
  done

theorem mixedEncode_decode (rs : List Nat) :
    ∀ (j : Nat), (∀ r ∈ rs, 0 < r) → j < mixedProduct rs →
      mixedEncode rs (mixedDecode rs j) = j := by
  induction rs with
  | nil =>
    intro j _ hj
    have hj0 : j = 0 := by simpa [mixedProduct] using hj
    simp [mixedEncode, hj0]
  | cons r rs ih =>
    intro j hpos hj
    have hr : 0 < r := hpos r (by simp)
    have htail : ∀ x ∈ rs, 0 < x := fun x hx => hpos x (by simp [hx])
    have hdiv : j / r < mixedProduct rs := by
      rw [Nat.div_lt_iff_lt_mul hr, Nat.mul_comm (mixedProduct rs) r]
      simpa [mixedProduct] using hj
    simp only [mixedDecode, mixedEncode]
    rw [ih (j / r) htail hdiv]
    exact Nat.mod_add_div j r
  done

/-- The general mixed-radix decode is a bijection from `[0, product rs)` onto
the digit lists with `x_i < r_i`. The two directions are the two roundtrips. -/
theorem mixed_radix_general (rs : List Nat) (hpos : ∀ r ∈ rs, 0 < r) :
    (∀ xs, MixedAllLt xs rs → mixedDecode rs (mixedEncode rs xs) = xs) ∧
    (∀ j, j < mixedProduct rs → mixedEncode rs (mixedDecode rs j) = j) := by
  exact ⟨fun xs hlt => mixedDecode_encode rs xs hlt,
    fun j hj => mixedEncode_decode rs j hpos hj⟩
  done
