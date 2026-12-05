import Genoid.Compose

/-- A declared field lies inside the 128-bit UUID. -/
def inRange (f : Field) : Prop := f.start + f.length ≤ 128

def inRangeB (f : Field) : Bool := decide (f.start + f.length ≤ 128)

theorem inRangeB_sound {f : Field} (h : inRangeB f = true) : inRange f := by
  unfold inRangeB at h
  unfold inRange
  exact of_decide_eq_true h
  done

/-- Bits forced by `force_version_variant`; a declared field must not cover them. -/
def forcedBits : List Nat := [48, 49, 50, 51, 64, 65]

def hitsForcedB (f : Field) : Bool :=
  forcedBits.any (fun b => decide (f.start ≤ b ∧ b < f.start + f.length))

theorem hitsForcedB_sound {f : Field} (h : hitsForcedB f = true) :
    ∃ b, b ∈ forcedBits ∧ f.start ≤ b ∧ b < f.start + f.length := by
  rcases List.any_eq_true.mp h with ⟨b, hb, hd⟩
  exact ⟨b, hb, of_decide_eq_true hd⟩
  done

/-- Pairwise-disjointness check, equivalent to the bit-coverage scan in
`validate_layout` (an interval set has no bit collision iff all pairs are disjoint). -/
def disjointB (f g : Field) : Bool :=
  decide (f.start + f.length ≤ g.start) || decide (g.start + g.length ≤ f.start)

theorem disjointB_true_iff (f g : Field) :
    disjointB f g = true ↔ Field.Disjoint f g := by
  unfold disjointB Field.Disjoint
  by_cases h1 : f.start + f.length ≤ g.start
  · simp [h1]
  · by_cases h2 : g.start + g.length ≤ f.start
    · simp [h1, h2]
    · simp [h1, h2]
  done

def noOverlapB : List Field → Bool
  | [] => true
  | f :: rest => rest.all (fun g => disjointB f g) && noOverlapB rest

/-- Checker soundness: a passed overlap scan means the layout is pairwise disjoint. -/
theorem noOverlapB_sound : ∀ (l : List Field), noOverlapB l = true →
    ∀ f ∈ l, ∀ g ∈ l, f ≠ g → Field.Disjoint f g := by
  intro l
  induction l with
  | nil =>
    intro h f hf
    exact absurd hf (List.not_mem_nil)
  | cons hd tl ih =>
    intro h f hf g hg hne
    simp only [noOverlapB, Bool.and_eq_true] at h
    obtain ⟨h1, h2⟩ := h
    rcases List.mem_cons.mp hf with rfl | hf'
    · rcases List.mem_cons.mp hg with rfl | hg'
      · exact absurd rfl hne
      · exact (disjointB_true_iff _ _).mp ((List.all_eq_true.mp h1) g hg')
    · rcases List.mem_cons.mp hg with hg_eq | hg'
      · cases hg_eq
        have hdj : Field.Disjoint hd f :=
          (disjointB_true_iff _ _).mp ((List.all_eq_true.mp h1) f hf')
        unfold Field.Disjoint at hdj ⊢
        rcases hdj with hh | hh
        · exact Or.inr hh
        · exact Or.inl hh
      · exact ih h2 f hf' g hg' hne
  done

/-- The validation predicate, mirroring the checks in `validate_layout`
(bounds, forced-bit reservation, no overlap; names/widths are checked separately). -/
def layoutOKB (l : List Field) : Bool :=
  l.all inRangeB && l.all (fun f => !hitsForcedB f) && noOverlapB l

/-- Validation soundness: a layout that passes the checker has every field in range,
reserves the forced bits, and is pairwise disjoint. -/
theorem layoutOKB_sound (l : List Field) (h : layoutOKB l = true) :
    (∀ f ∈ l, inRange f)
    ∧ (∀ f ∈ l, ¬ hitsForcedB f = true)
    ∧ (∀ f ∈ l, ∀ g ∈ l, f ≠ g → Field.Disjoint f g) := by
  simp only [layoutOKB, Bool.and_eq_true] at h
  obtain ⟨⟨hr, hf⟩, ho⟩ := h
  refine ⟨fun f hf' => inRangeB_sound ((List.all_eq_true.mp hr) f hf'), ?_, noOverlapB_sound l ho⟩
  intro f hf' hcontra
  have := (List.all_eq_true.mp hf) f hf'
  simp [hcontra] at this
  done

/-- Counter values emitted within one tick: strictly increasing. -/
def counters : Nat → Nat → List Nat
  | _, 0 => []
  | c, n + 1 => c :: counters (c + 1) n

theorem counters_ge : ∀ (c n y : Nat), y ∈ counters c n → c ≤ y := by
  intro c n
  induction n generalizing c with
  | zero =>
    intro y hy
    simp only [counters, List.not_mem_nil] at hy
  | succ k ih =>
    intro y hy
    have hdef : counters c (k + 1) = c :: counters (c + 1) k := rfl
    rw [hdef] at hy
    rcases List.mem_cons.mp hy with rfl | hy'
    · omega
    · have := ih (c + 1) y hy'
      omega
  done

/-- Monotonic counters: within a tick, later IDs have strictly larger counter values. -/
theorem counters_strict : ∀ (c n : Nat), (counters c n).Pairwise (· < ·) := by
  intro c n
  induction n generalizing c with
  | zero => simp only [counters, List.Pairwise.nil]
  | succ k ih =>
    have hdef : counters c (k + 1) = c :: counters (c + 1) k := rfl
    rw [hdef]
    apply List.Pairwise.cons
    · intro y hy
      have h1 : c + 1 ≤ y := counters_ge (c + 1) k y hy
      omega
    · exact ih (c + 1)
  done
