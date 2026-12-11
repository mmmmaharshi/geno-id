import Std

namespace Genoid.Conditioning

abbrev Partial := List (Option Nat)

def setAt : Partial → Nat → Nat → Partial
  | [], _, _ => []
  | _ :: xs, 0, x => some x :: xs
  | y :: xs, n + 1, x => y :: setAt xs n x

/-- A factor becomes decided when its scope is assigned. Once it is false,
further assignments cannot revive it. -/
structure Factor where
  scope : List Nat
  eval : Partial → Option Bool
  mono : ∀ a v x, eval a = some false → eval (setAt a v x) = some false

/-- A factor is active when its scope still contains a variable to eliminate. -/
def active (f : Factor) (order : List Nat) : Bool :=
  f.scope.any (fun v => order.contains v)

/-- Variables already assigned that an active factor can still observe. This is
 the memoization separator. -/
def frontier (fs : List Factor) (order : List Nat) : List Nat :=
  (fs.filter (fun f => active f order)).flatMap
    (fun f => f.scope.filter (fun v => !order.contains v))

def factorOK (f : Factor) (a : Partial) : Bool :=
  match f.eval a with
  | some b => b
  | none => true

def factorsOK : List Factor → Partial → Bool
  | [], _ => true
  | f :: rest, a => factorOK f a && factorsOK rest a

def countFrom (d : Nat) (order : List Nat) (fs : List Factor) (a : Partial) : Nat :=
  if factorsOK fs a then
    match order with
    | [] => 1
    | v :: rest =>
      ((List.range d).map (fun x => countFrom d rest fs (setAt a v x))).sum
  else 0

def countNoPrune (d : Nat) (order : List Nat) (fs : List Factor) (a : Partial) : Nat :=
  match order with
  | [] => if factorsOK fs a then 1 else 0
  | v :: rest =>
    ((List.range d).map (fun x => countNoPrune d rest fs (setAt a v x))).sum

theorem factorOK_false_iff (f : Factor) (a : Partial) :
    factorOK f a = false ↔ f.eval a = some false := by
  unfold factorOK
  cases f.eval a with
  | none => simp
  | some b => cases b <;> simp
  done

theorem factorsOK_false_persists (fs : List Factor) (a : Partial) (v x : Nat)
    (h : factorsOK fs a = false) :
    factorsOK fs (setAt a v x) = false := by
  induction fs with
  | nil => simp [factorsOK] at h
  | cons f rest ih =>
    simp only [factorsOK] at h ⊢
    cases hf : factorOK f a
    · have heval : f.eval a = some false := (factorOK_false_iff f a).mp hf
      have heval' : f.eval (setAt a v x) = some false := f.mono a v x heval
      have hok : factorOK f (setAt a v x) = false :=
        (factorOK_false_iff f (setAt a v x)).mpr heval'
      simp [hok]
    · have hr : factorsOK rest a = false := by simp [hf] at h; exact h
      have hir := ih hr
      simp [hir]
  done

/-- Every variable in an active factor's scope is either still to be
 eliminated or appears in the frontier. The frontier therefore separates the
 active factors from the eliminated past. -/
theorem active_scope_subset_frontier (fs : List Factor) (order : List Nat)
    (f : Factor) (hf : f ∈ fs) (hactive : active f order = true) :
    ∀ v, v ∈ f.scope → v ∈ frontier fs order ∨ v ∈ order := by
  intro v hv
  by_cases hord : order.contains v
  · exact Or.inr (List.contains_iff_mem.mp hord)
  · left
    apply List.mem_flatMap.mpr
    refine ⟨f, ?_, ?_⟩
    · apply List.mem_filter.mpr
      exact ⟨hf, hactive⟩
    · apply List.mem_filter.mpr
      refine ⟨hv, ?_⟩
      simpa using hord
  done

theorem sum_map_congr (l : List Nat) (f g : Nat → Nat)
    (h : ∀ x, x ∈ l → f x = g x) :
    (l.map f).sum = (l.map g).sum := by
  induction l with
  | nil => rfl
  | cons x xs ih =>
    simp only [List.map_cons, List.sum_cons]
    rw [h x (by simp)]
    rw [ih (fun y hy => h y (by simp [hy]))]
  done

theorem sum_map_zero (l : List Nat) : (l.map (fun _ => 0)).sum = 0 := by
  induction l with
  | nil => rfl
  | cons x xs ih =>
    simp only [List.map_cons, List.sum_cons]
    rw [ih]
  done

/-- Early pruning in recursive conditioning does not change the count. This is
the correctness step for the sampler's factor checks; the frontier memoization
The complexity step is the frontier memoization theorem. -/
theorem countFrom_eq_noPrune (d : Nat) (order : List Nat) (fs : List Factor)
    (a : Partial) :
    countFrom d order fs a = countNoPrune d order fs a := by
  induction order generalizing a with
  | nil =>
    simp [countFrom, countNoPrune]
  | cons v rest ih =>
    by_cases h : factorsOK fs a
    · simp only [countFrom, countNoPrune, h]
      apply sum_map_congr
      intro x _
      exact ih (setAt a v x)
    · have hf : factorsOK fs a = false := by
        cases hb : factorsOK fs a <;> simp_all
      have hchild : ∀ x, countNoPrune d rest fs (setAt a v x) = 0 := by
        intro x
        have hfx : factorsOK fs (setAt a v x) = false := factorsOK_false_persists fs a v x hf
        have hc : countFrom d rest fs (setAt a v x) = 0 := by
          unfold countFrom
          rw [hfx]
          simp
        rw [← ih (setAt a v x)]
        exact hc
      have hzero : countFrom d (v :: rest) fs a = 0 := by
        simp [countFrom, hf]
      rw [hzero]
      rw [show countNoPrune d (v :: rest) fs a =
        (List.map (fun x => countNoPrune d rest fs (setAt a v x)) (List.range d)).sum by rfl]
      rw [sum_map_congr (List.range d) (fun x => countNoPrune d rest fs (setAt a v x))
        (fun _ => 0) (fun x _ => hchild x)]
      rw [sum_map_zero]
  done

end Genoid.Conditioning