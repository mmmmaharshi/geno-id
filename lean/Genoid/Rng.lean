import Genoid.Bytes

/-- Seeded RNG (exact port of `SeededRng` in `crates/genoid/src/rng.rs`).
State is an unbounded `Nat`; every step wraps modulo 2^32 (u32 arithmetic).
`>> k` is ` / 2 ^ k` (identical for unsigned values).
Determinism holds by construction: pure functions of the state; the only
trusted source is the OS CSPRNG (see the Verification axiom in GLOSSARY.md). -/
def rngInit (seed0 seed1 : Nat) : Nat :=
  (seed0 * 0x9E3779B9 + seed1) % 2 ^ 32

/-- One step: new state paired with output word. -/
def rngNext (s : Nat) : Nat × Nat :=
  let s1 := (s + 0x9E3779B9) % 2 ^ 32
  let z1 := ((s1 ^^^ (s1 / 2 ^ 15)) * 0x85EBCB6B) % 2 ^ 32
  let z2 := ((z1 ^^^ (z1 / 2 ^ 13)) * 0xC2B2AE35) % 2 ^ 32
  let z3 := z2 ^^^ (z2 / 2 ^ 16)
  (s1, z3)

/-- States and outputs stay in u32 range: the wrapping model is sound. -/
theorem rngNext_bound (s : Nat) :
    (rngNext s).1 < 2 ^ 32 ∧ (rngNext s).2 < 2 ^ 32 := by
  unfold rngNext
  refine ⟨Nat.mod_lt _ (by omega), Nat.xor_lt_two_pow (n := 32) ?_ ?_⟩
  · exact Nat.mod_lt _ (by omega)
  · exact Nat.lt_of_le_of_lt (Nat.div_le_self _ _) (Nat.mod_lt _ (by omega))
  done

/-- Golden: seed (0, 0) initializes to 0 (Rust ground truth). -/
theorem rng_golden_init_zero : rngInit 0 0 = 0 := by
  decide
  done

/-- Golden: first step from seed (0, 0) (Rust ground truth). -/
theorem rng_golden_00_a : rngNext (rngInit 0 0) = (2654435769, 3140639042) := by
  decide
  done

/-- Golden: second step from seed (0, 0) (Rust ground truth). -/
theorem rng_golden_00_b : rngNext 2654435769 = (1013904242, 2614113004) := by
  decide
  done

/-- Golden: init from the export golden seeds (Rust ground truth). -/
theorem rng_golden_dead_init : rngInit 0xDEADBEEF 0x4F15F00D = 3778863556 := by
  decide
  done

/-- Golden: first step from the export golden seeds (Rust ground truth). -/
theorem rng_golden_dead_a : rngNext 3778863556 = (2138332029, 3126139716) := by
  decide
  done

/-- Golden: second step from the export golden seeds (Rust ground truth). -/
theorem rng_golden_dead_b : rngNext 2138332029 = (497800502, 1389193734) := by
  decide
  done
