/-! Minimal `convert`, the tactic the `lean-proof` skill prescribes for dependent
rewriting. Mathlib's version closes the goal when the term's type is definitionally
equal and otherwise keeps the type equality and splits it with congruence. Core
Lean has no such tactic, so this reproduces the mechanism: `exact` first, then
`refine Eq.mpr ?_ t` to keep the type equality, then `congr n` to split it into the
mismatched arguments, which are left for the caller. `using n` is the number of
congruence levels. -/

macro "convert " t:term " using " n:num : tactic =>
  `(tactic| (first | exact $t | (refine Eq.mpr ?_ $t; congr $n)))

/-- `convert t` without `using`: the whole type equality is left as a goal when
the types are not definitionally equal. -/
macro "convert " t:term : tactic =>
  `(tactic| (first | exact $t | refine Eq.mpr ?_ $t))
