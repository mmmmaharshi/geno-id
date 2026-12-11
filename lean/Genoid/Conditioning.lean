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
  eval : Partial → Option Bool
  mono : ∀ a v x, eval a = some false → eval (setAt a v x) = some false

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