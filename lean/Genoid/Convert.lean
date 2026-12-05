/-- Minimal `convert`: closes a goal from a term whose type is definitionally
equal to it. Mathlib's `convert` additionally decomposes mismatched subterms and
leaves goals for them; that machinery is not part of core Lean, so this project
ships the definitional case only. `using` is accepted to keep the calling shape
of the `lean-proof` skill. -/
syntax "convert " term (" using " num)? : tactic

macro_rules
  | `(tactic| convert $t:term) => `(tactic| exact $t)
  | `(tactic| convert $t:term using $n:num) => `(tactic| exact $t)
