import Std
set_option maxRecDepth 1000000

namespace Genoid.GraphCount

/-! Counting the measured GenoID constraint graphs. -/

def allowed (a b : Nat) : Bool := (a + b) % 3 != 0

def extensions (xs : List Nat) : List (List Nat) :=
  (List.range 3).map (fun x => xs ++ [x])

def paths : Nat → List (List Nat)
  | 0 => [[]]
  | n + 1 => (paths n).flatMap extensions

def adjacent : List Nat → Bool
  | [] => true
  | [_] => true
  | a :: b :: rest => allowed a b && adjacent (b :: rest)

def last? : List Nat → Option Nat
  | [] => none
  | [x] => some x
  | _ :: rest => last? rest

def cycleOK (xs : List Nat) : Bool :=
  adjacent xs &&
    match xs with
    | [] => true
    | first :: _ =>
      match last? xs with
      | some last => allowed last first
      | none => true

def nth (xs : List Nat) (i : Nat) : Nat := xs.getD i 0

def countWhere (n : Nat) (p : List Nat → Bool) : Nat :=
  ((paths n).filter p).length

def pathCount (n : Nat) : Nat := countWhere n adjacent
def cycleCount (n : Nat) : Nat := countWhere n cycleOK

/-- The path transfer recurrence. `pathDP n last` counts prefixes of length
`n + 1` ending in `last`. -/
def sum3 (f : Nat → Nat) : Nat := ((List.range 3).map f).sum

def pathDP : Nat → Nat → Nat
  | 0, _ => 1
  | n + 1, last => sum3 (fun prev => if allowed prev last then pathDP n prev else 0)

def pathCountDP (n : Nat) : Nat :=
  match n with
  | 0 => 1
  | n + 1 => sum3 (fun last => pathDP n last)

/-- The cycle recurrence: choose the first and last values, count the path
between them, and close the cycle. -/
def pathFrom (first : Nat) : Nat → Nat → Nat
  | 0, last => if last = first then 1 else 0
  | n + 1, last =>
    sum3 (fun prev => if allowed prev last then pathFrom first n prev else 0)

def cycleCountDP (n : Nat) : Nat :=
  match n with
  | 0 => 0
  | n + 1 =>
    sum3 (fun first =>
      sum3 (fun last =>
        if allowed last first then pathFrom first n last else 0))

/-- Rows of a 3x3 grid: triples with both horizontal edges admitted. -/
def rows : List (List Nat) := (paths 3).filter adjacent

def compatible (a b : List Nat) : Bool :=
  allowed (nth a 0) (nth b 0) &&
  allowed (nth a 1) (nth b 1) &&
  allowed (nth a 2) (nth b 2)

/-- Three compatible rows, i.e. exact counting by row elimination. -/
def gridCountDP : Nat :=
  (rows.flatMap (fun r1 =>
    rows.flatMap (fun r2 =>
      rows.filter (fun r3 => compatible r1 r2 && compatible r2 r3)))).length

/-- For K4,4 and three colors, a fixed left side with `u` distinct colors
leaves `3 - u` choices for each of the four right vertices. -/
def distinctCount (xs : List Nat) : Nat :=
  ((List.range 3).filter (fun c => xs.contains c)).length

def k44CountDP : Nat :=
  ((paths 4).map (fun left => (3 - distinctCount left) ^ 4)).sum

/-- The admissible set count for `P` relation tuples, `F` free-field values,
and `r` residual bits. This is the integer form of the capacity formula. -/
def admissibleCard (relation free random : Nat) : Nat :=
  relation * free * 2 ^ random

theorem admissibleCard_eq (relation free random : Nat) :
    admissibleCard relation free random = relation * free * 2 ^ random := by
  rfl
  done

theorem admissibleCard_pos (relation free random : Nat)
    (hR : 0 < relation) (hF : 0 < free) :
    0 < admissibleCard relation free random := by
  unfold admissibleCard
  exact Nat.mul_pos (Nat.mul_pos hR hF) (Nat.two_pow_pos random)
  done

theorem path8_brute_eq_dp : pathCount 8 = pathCountDP 8 := by
  decide
  done

theorem path8_count : pathCountDP 8 = 384 := by
  decide
  done

theorem cycle8_brute_eq_dp : cycleCount 8 = cycleCountDP 8 := by
  decide
  done

theorem cycle8_count : cycleCountDP 8 = 258 := by
  decide
  done

theorem grid3_count : gridCountDP = 246 := by
  decide
  done

theorem k44_count : k44CountDP = 90 := by
  decide
  done

end Genoid.GraphCount