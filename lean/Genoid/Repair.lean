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

/-- Redraw-then-clamp repair of one value (allowed list, then min/max).
Mirrors the non-fixed arm of `repair_constraints`. -/
def repairValue (c : Constraint) (v next : Nat) : Nat :=
  let v1 := match c.allowed with
    | [] => v
    | a :: rest =>
      if v ∈ (a :: rest) then v
      else (a :: rest)[next % (rest.length + 1)]'(by rw [List.length_cons]; exact Nat.mod_lt _ (by omega))
  match c.lo, c.hi with
  | some lo, some hi => min hi (max lo v1)
  | some lo, none => max lo v1
  | none, some hi => min hi v1
  | none, none => v1

/-- Range part of admissibility. -/
def rangeOk (c : Constraint) (v : Nat) : Prop :=
  (match c.lo with | some lo => lo ≤ v | none => True)
  ∧ (match c.hi with | some hi => v ≤ hi | none => True)

/-- Clamping always establishes the range (for valid constraints). -/
theorem repairValue_range (c : Constraint) (hv : CValid c) (v next : Nat) :
    rangeOk c (repairValue c v next) := by
  cases c with
  | mk fixed allowed lo hi =>
    cases allowed with
    | nil =>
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
    | cons a rest =>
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

/-- Redraw establishes list membership when no range can move it back out. -/
theorem repairValue_allowed_norange (c : Constraint) (v next : Nat)
    (hlo : c.lo = none) (hhi : c.hi = none) :
    match c.allowed with | [] => True | _ :: _ => repairValue c v next ∈ c.allowed := by
  cases c with
  | mk fixed allowed lo hi =>
    have hlo2 : lo = none := hlo
    have hhi2 : hi = none := hhi
    subst hlo2; subst hhi2
    cases allowed with
    | nil => trivial
    | cons a rest =>
      by_cases hmem : v ∈ (a :: rest)
      · simp only [repairValue, hmem]
        exact hmem
      · simp only [repairValue, hmem]
        apply List.getElem_mem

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

/-- Repair count over a layout: one bounded step per field. -/
def repairCount : List (RField × Nat × Nat) → Nat
  | [] => 0
  | (f, v, n) :: rest => (if repairField f v n == v then 0 else 1) + repairCount rest

/-- Repairs never exceed the field count: O(k), not rejection sampling. -/
theorem repairCount_le (l : List (RField × Nat × Nat)) :
    repairCount l ≤ l.length := by
  induction l with
  | nil => simp only [repairCount, List.length_nil]; exact Nat.zero_le _
  | cons hd tl ih =>
    obtain ⟨f, v, n⟩ := hd
    simp only [repairCount, List.length_cons]
    cases heq : (repairField f v n == v) with
    | true => simp [heq]; omega
    | false => simp [heq]; omega

/-- Every field in the layout ends admissible (for valid constraints). -/
theorem repairAll_admits (l : List (RField × Nat × Nat))
    (hv : ∀ t ∈ l, CValid t.1.c) :
    ∀ t ∈ l, admitsOut t.1 (repairField t.1 t.2.1 t.2.2) := by
  intro t ht
  obtain ⟨f, v, n⟩ := t
  exact repairField_admits _ (hv _ ht) _ _
