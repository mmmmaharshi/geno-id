import Genoid.Bytes

/-- Optional per-field value constraint.
Mirrors `Constraint` in `crates/genoid/src/structured.rs`
(`fixed` covers the `Fixed` field-type overwrite). -/
structure Constraint where
  fixed : Option Nat
  allowed : List Nat
  lo : Option Nat
  hi : Option Nat

/-- Valid constraint: bounded ranges are ordered (enforced by `validate_layout`). -/
def CValid (c : Constraint) : Prop :=
  match c.lo, c.hi with
  | some lo, some hi => lo ≤ hi
  | _, _ => True

/-- One repairable field: width plus constraint plus monotonic skip. -/
structure RField where
  width : Nat
  skip : Bool
  c : Constraint

/-- One bounded redraw from the allowed list (identity when already allowed).
The index `next` is an abstract in-range index supplied by the shipped exact
bounded draw; the modulo here encodes an index, not the legacy modulo repair.
This model proves membership; the uniformity argument is the keep-plus-redraw
identity in the paper, not a theorem of this file. -/
def redraw (c : Constraint) (v next : Nat) : Nat :=
  match c.allowed with
  | [] => v
  | a :: rest =>
    if v ∈ (a :: rest) then v
    else (a :: rest)[next % (rest.length + 1)]'(by rw [List.length_cons]; exact Nat.mod_lt _ (by omega))

theorem redraw_mem (c : Constraint) (v next : Nat) (hne : c.allowed ≠ []) :
    redraw c v next ∈ c.allowed := by
  cases c with
  | mk fixed allowed lo hi =>
    cases allowed with
    | nil => exact absurd rfl hne
    | cons a rest =>
      by_cases hmem : v ∈ (a :: rest)
      · simp only [redraw, hmem]
        exact hmem
      · simp only [redraw, hmem]
        exact List.getElem_mem _
  done

/-- Redraw-then-clamp repair of one value.
Mirrors the non-fixed arm of `repair_constraints`. -/
def repairValue (c : Constraint) (v next : Nat) : Nat :=
  match c.lo, c.hi with
  | some lo, some hi => min hi (max lo (redraw c v next))
  | some lo, none => max lo (redraw c v next)
  | none, some hi => min hi (redraw c v next)
  | none, none => redraw c v next

/-- Range part of admissibility. -/
def rangeOk (c : Constraint) (v : Nat) : Prop :=
  (match c.lo with | some lo => lo ≤ v | none => True)
  ∧ (match c.hi with | some hi => v ≤ hi | none => True)

/-- Clamping always establishes the range (for valid constraints). -/
theorem repairValue_range (c : Constraint) (hv : CValid c) (v next : Nat) :
    rangeOk c (repairValue c v next) := by
  cases c with
  | mk fixed allowed lo hi =>
    cases lo with
    | none =>
      cases hi with
      | none => simp only [rangeOk]; exact ⟨True.intro, True.intro⟩
      | some hi => simp only [repairValue, rangeOk]; exact ⟨True.intro, Nat.min_le_left _ _⟩
    | some lo =>
      cases hi with
      | none => simp only [repairValue, rangeOk]; exact ⟨Nat.le_max_left _ _, True.intro⟩
      | some hi =>
        simp only [repairValue, rangeOk, CValid] at hv ⊢
        exact ⟨Nat.le_min.mpr ⟨hv, Nat.le_max_left _ _⟩, Nat.min_le_left _ _⟩
  done

theorem max_mem_or (a b : Nat) : max a b = a ∨ max a b = b := by
  by_cases h : a ≤ b
  · exact Or.inr (Nat.max_eq_right h)
  · exact Or.inl (Nat.max_eq_left (by omega))
  done

theorem min_mem_or (a b : Nat) : min a b = a ∨ min a b = b := by
  by_cases h : a ≤ b
  · exact Or.inl (Nat.min_eq_left h)
  · exact Or.inr (Nat.min_eq_right (by omega))
  done

/-- A repair either lands in the allowed set or is pinned to a declared bound.
This is the exact conditional guarantee: a clamp can leave the allowed list,
and when it does the value is visibly the `lo` or `hi` bound. -/
theorem repairValue_mem (c : Constraint) (v next : Nat) (hne : c.allowed ≠ []) :
    repairValue c v next ∈ c.allowed
    ∨ (∃ lo, c.lo = some lo ∧ repairValue c v next = lo)
    ∨ (∃ hi, c.hi = some hi ∧ repairValue c v next = hi) := by
  cases c with
  | mk fixed allowed lo hi =>
    have hr : redraw ⟨fixed, allowed, lo, hi⟩ v next ∈ allowed := redraw_mem _ _ _ hne
    cases lo with
    | none =>
      cases hi with
      | none =>
        simp only [repairValue]
        exact Or.inl hr
      | some hi =>
        rcases min_mem_or hi (redraw ⟨fixed, allowed, none, some hi⟩ v next) with h | h
        · exact Or.inr (Or.inr ⟨hi, rfl, by simp only [repairValue]; exact h⟩)
        · exact Or.inl (by simp only [repairValue] at h ⊢; rw [h]; exact hr)
    | some lo =>
      cases hi with
      | none =>
        rcases max_mem_or lo (redraw ⟨fixed, allowed, some lo, none⟩ v next) with h | h
        · exact Or.inr (Or.inl ⟨lo, rfl, by simp only [repairValue]; exact h⟩)
        · exact Or.inl (by simp only [repairValue] at h ⊢; rw [h]; exact hr)
      | some hi =>
        rcases min_mem_or hi (max lo (redraw ⟨fixed, allowed, some lo, some hi⟩ v next)) with hmin | hmin
        · exact Or.inr (Or.inr ⟨hi, rfl, by simp only [repairValue]; exact hmin⟩)
        · rcases max_mem_or lo (redraw ⟨fixed, allowed, some lo, some hi⟩ v next) with hmax | hmax
          · exact Or.inr (Or.inl ⟨lo, rfl, by simp only [repairValue] at hmin ⊢; rw [hmin, hmax]⟩)
          · exact Or.inl (by
              simp only [repairValue] at hmin hmax ⊢
              rw [hmin, hmax]
              exact hr)
  done

/-- One-field repair: monotonic skip, fixed overwrite, else redraw+clamp.
Mirrors `repair_constraints` per-field step. -/
def repairField (f : RField) (v next : Nat) : Nat :=
  match f.skip with
  | true => v
  | false => match f.c.fixed with
    | some w => w % (2 ^ f.width)
    | none => repairValue f.c v next

/-- Output admissibility: skip is vacuous, fixed is exact, else range holds. -/
def admitsOut (f : RField) (v : Nat) : Prop :=
  match f.skip with
  | true => True
  | false => match f.c.fixed with
    | some w => v = w % (2 ^ f.width)
    | none => rangeOk f.c v

/-- Every repaired field is admissible (for valid constraints). -/
theorem repairField_admits (f : RField) (hv : CValid f.c) (v next : Nat) :
    admitsOut f (repairField f v next) := by
  cases f with
  | mk width skip c =>
    cases c with
    | mk fixed allowed lo hi =>
      cases skip with
      | true => simp only [admitsOut]
      | false =>
        cases fixed with
        | some w => simp only [repairField, admitsOut]
        | none =>
          simp only [admitsOut]
          exact repairValue_range _ hv _ _
  done

/-- An admissible output either keeps the value, or names the bound/allowed source. -/
def inAdmissibleSet (f : RField) (v : Nat) : Prop :=
  match f.skip with
  | true => True
  | false => match f.c.fixed with
    | some w => v = w % (2 ^ f.width)
    | none => v ∈ f.c.allowed ∨ (∃ lo, f.c.lo = some lo ∧ v = lo)
      ∨ (∃ hi, f.c.hi = some hi ∧ v = hi)

theorem repairField_inAdmissibleSet (f : RField) (v next : Nat) (hne : f.c.allowed ≠ []) :
    inAdmissibleSet f (repairField f v next) := by
  cases f with
  | mk width skip c =>
    cases c with
    | mk fixed allowed lo hi =>
      cases skip with
      | true => simp only [inAdmissibleSet]
      | false =>
        cases fixed with
        | some w => simp only [repairField, inAdmissibleSet]
        | none =>
          simp only [inAdmissibleSet]
          exact repairValue_mem _ _ _ hne
  done

/-- Entropy draws to repair one field: one redraw, or none. -/
def repairDraws (f : RField) (v next : Nat) : Nat :=
  match f.skip with
  | true => 0
  | false => match f.c.fixed with
    | some _ => 0
    | none => if repairField f v next = v then 0 else 1

theorem repairDraws_le_one (f : RField) (v next : Nat) : repairDraws f v next ≤ 1 := by
  unfold repairDraws
  split
  · omega
  · split
    · omega
    · split <;> omega
  done

/-- Entropy budget over a layout: one bounded draw per field. -/
def repairCost : List (RField × Nat × Nat) → Nat
  | [] => 0
  | (f, v, n) :: rest => repairDraws f v n + repairCost rest

theorem repairCost_le (l : List (RField × Nat × Nat)) : repairCost l ≤ l.length := by
  induction l with
  | nil => simp only [repairCost, List.length_nil]; exact Nat.zero_le _
  | cons hd tl ih =>
    obtain ⟨f, v, n⟩ := hd
    simp only [repairCost, List.length_cons]
    have := repairDraws_le_one f v n
    omega
  done

/-- Expected trials for rejection sampling over `k` constrained 6-bit fields:
each draw satisfies a field with probability `1/64`, so the expected number of
full draws is `64^k`. (The expectation formula is the standard one; this model
does not formalize probability.) -/
def rejectionTrials (k : Nat) : Nat := 64 ^ k

/-- Constraint-guided repair is strictly cheaper than rejection sampling:
at most `k` draws versus `64^k` expected draws, for any non-empty layout. -/
theorem repair_beats_rejection (l : List (RField × Nat × Nat)) (hne : l ≠ []) :
    repairCost l < rejectionTrials l.length := by
  have hle : repairCost l ≤ l.length := repairCost_le l
  have hpos : 0 < l.length := by
    cases l with
    | nil => exact absurd rfl hne
    | cons hd tl => simp
  have hpow : l.length < 64 ^ l.length := Nat.lt_pow_self (n := l.length) (by omega)
  simp only [rejectionTrials]
  omega
  done

/-- Repair count over a layout: one bounded step per field. -/
def repairCount : List (RField × Nat × Nat) → Nat
  | [] => 0
  | (f, v, n) :: rest => (if repairField f v n == v then 0 else 1) + repairCount rest

/-- Repairs never exceed the field count. -/
theorem repairCount_le (l : List (RField × Nat × Nat)) :
    repairCount l ≤ l.length := by
  induction l with
  | nil => simp only [repairCount, List.length_nil]; exact Nat.zero_le _
  | cons hd tl ih =>
    obtain ⟨f, v, n⟩ := hd
    simp only [repairCount, List.length_cons]
    cases heq : (repairField f v n == v) with
    | true => simp; omega
    | false => simp; omega
  done

/-- Every field in the layout ends admissible (for valid constraints). -/
theorem repairAll_admits (l : List (RField × Nat × Nat))
    (hv : ∀ t ∈ l, CValid t.1.c) :
    ∀ t ∈ l, admitsOut t.1 (repairField t.1 t.2.1 t.2.2) := by
  intro t ht
  obtain ⟨f, v, n⟩ := t
  exact repairField_admits _ (hv _ ht) _ _
  done
