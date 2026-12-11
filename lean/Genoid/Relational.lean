/-!
# Relational layouts: the free-component bijection

A relational sample is a relation tuple, a value for every free field, and the
random residual. A deterministic derived field is computed from those values.
This file proves that the generator map is a bijection onto its admissible
outputs: every admissible output has exactly one preimage. That is the
counting argument behind exact uniformity for relational layouts.
-/

namespace Genoid.Relational

/-- The sample space: a relation tuple, free-field values, and random bits. -/
structure Sample (G H F R : Type) (rel : List (G × H)) where
  g : G
  h : H
  member : (g, h) ∈ rel
  free : F
  rand : R

/-- An admissible output: the same data plus one deterministic derived field. -/
structure Output (G H F D R : Type) (rel : List (G × H))
    (derive : G → H → F → D) where
  g : G
  h : H
  member : (g, h) ∈ rel
  free : F
  derived : D
  rand : R
  derived_eq : derived = derive g h free

/-- Draw a relation tuple, free fields, and random bits, then derive the tag. -/
def out {G H F D R : Type} {rel : List (G × H)}
    (derive : G → H → F → D) (x : Sample G H F R rel) :
    Output G H F D R rel derive :=
  { g := x.g
    h := x.h
    member := x.member
    free := x.free
    derived := derive x.g x.h x.free
    rand := x.rand
    derived_eq := rfl }

/-- Recover the sample from an admissible output. The derived field is dropped;
the relation membership is retained, so this is a total inverse. -/
def inv {G H F D R : Type} {rel : List (G × H)}
    (derive : G → H → F → D) (y : Output G H F D R rel derive) :
    Sample G H F R rel :=
  { g := y.g
    h := y.h
    member := y.member
    free := y.free
    rand := y.rand }

/-- Recovering a sample after generating it returns the original sample. -/
theorem inv_out {G H F D R : Type} {rel : List (G × H)}
    (derive : G → H → F → D) (x : Sample G H F R rel) :
    inv derive (out derive x) = x := by
  cases x
  rfl
  done

/-- Generating from a recovered sample returns the original admissible output. -/
theorem out_inv {G H F D R : Type} {rel : List (G × H)}
    (derive : G → H → F → D) (y : Output G H F D R rel derive) :
    out derive (inv derive y) = y := by
  cases y with
  | mk g h member free derived rand derived_eq =>
    simp only [out, inv]
    subst derived_eq
    rfl
  done

/-- The generator map is a bijection. Every admissible output has exactly one
preimage in the sample space, so a uniform draw on samples is uniform on
admissible outputs. -/
def Bijective {α β : Type} (f : α → β) : Prop :=
  Function.Injective f ∧ Function.Surjective f

theorem relational_bijection {G H F D R : Type} {rel : List (G × H)}
    (derive : G → H → F → D) :
    Bijective (out (G := G) (H := H) (F := F) (D := D) (R := R) (rel := rel) derive) := by
  constructor
  · intro x y h
    have hx := inv_out derive x
    have hy := inv_out derive y
    rw [← hx, ← hy]
    rw [h]
  · intro y
    exact ⟨inv derive y, out_inv derive y⟩
  done

/-- The output map is injective: distinct samples never collide. -/
theorem out_injective {G H F D R : Type} {rel : List (G × H)}
    (derive : G → H → F → D) :
    Function.Injective
      (out (G := G) (H := H) (F := F) (D := D) (R := R) (rel := rel) derive) := by
  exact (relational_bijection derive).1
  done

/-- The inverse map is surjective: every sample is recovered from some output. -/
theorem inv_surjective {G H F D R : Type} {rel : List (G × H)}
    (derive : G → H → F → D) :
    Function.Surjective
      (inv (G := G) (H := H) (F := F) (D := D) (R := R) (rel := rel) derive) := by
  intro x
  exact ⟨out derive x, inv_out derive x⟩
  done

end Genoid.Relational
