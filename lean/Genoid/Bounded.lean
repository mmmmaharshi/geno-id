import Genoid.Bytes

/-!
Exact Lemire bounded draw.

The Rust primitive (`bounded_u64` in `crates/genoid/src/bounded.rs`) maps a
uniform 64-bit word `x` and a positive bound `n <= 2^64` to

  high = (x * n) / 2^64
  low  = (x * n) % 2^64

and rejects the draw when `low < 2^64 % n`. This module proves that the
accepted inputs are in bijection with `{y < n} x {j < 2^64 / n}`: every
output value has exactly `2^64 / n` accepted preimages. No divisibility
condition and no residue class is assumed.
-/

/-- 2^64, the Lemire word size. -/
def U64 : Nat := 2 ^ 64

theorem u64_pos : 0 < U64 := by
  decide
  done

/-- Ceiling division for positive divisors. -/
def ceilDiv (a n : Nat) : Nat :=
  if a % n = 0 then a / n else a / n + 1

theorem ceilDiv_mul_ge (a n : Nat) (hn : 0 < n) : a ≤ ceilDiv a n * n := by
  unfold ceilDiv
  have hd : (a / n) * n + a % n = a := by
    have h := Nat.div_add_mod a n
    rw [Nat.mul_comm n (a / n)] at h
    exact h
  by_cases h : a % n = 0
  · simp [h]
    omega
  · simp [h, Nat.add_mul, Nat.one_mul]
    have hp : 0 < a % n := Nat.pos_of_ne_zero h
    have hlt : a % n < n := Nat.mod_lt _ hn
    omega
  done

theorem ceilDiv_mul_lt (a n : Nat) (hn : 0 < n) : ceilDiv a n * n < a + n := by
  unfold ceilDiv
  have hd : (a / n) * n + a % n = a := by
    have h := Nat.div_add_mod a n
    rw [Nat.mul_comm n (a / n)] at h
    exact h
  by_cases h : a % n = 0
  · simp [h]
    omega
  · simp [h, Nat.add_mul, Nat.one_mul]
    have hp : 0 < a % n := Nat.pos_of_ne_zero h
    have hlt : a % n < n := Nat.mod_lt _ hn
    omega
  done

theorem lt_of_mul_lt_mul_right_core {a b c : Nat} (_ha : 0 < a) (h : b * a < c * a) :
    b < c := by
  apply Nat.lt_of_not_ge
  intro hbc
  have hle : c * a ≤ b * a := Nat.mul_le_mul_right a hbc
  omega
  done

theorem ceilDiv_le_of_le {a n x : Nat} (hn : 0 < n) (h : a ≤ x * n) :
    ceilDiv a n ≤ x := by
  unfold ceilDiv
  have hd : (a / n) * n + a % n = a := by
    have h := Nat.div_add_mod a n
    rw [Nat.mul_comm n (a / n)] at h
    exact h
  by_cases hz : a % n = 0
  · simp [hz]
    have h1 : (a / n) * n ≤ x * n := by omega
    exact Nat.le_of_mul_le_mul_right h1 hn
  · simp [hz]
    have hp : 0 < a % n := Nat.pos_of_ne_zero hz
    have h1 : (a / n) * n < x * n := by omega
    have h2 : a / n < x := lt_of_mul_lt_mul_right_core hn h1
    omega
  done

theorem ceilDiv_add_mul (a n q : Nat) (hn : 0 < n) :
    ceilDiv (a + q * n) n = ceilDiv a n + q := by
  unfold ceilDiv
  have hmod : (a + q * n) % n = a % n := by
    rw [Nat.add_mul_mod_self_right]
  have hdiv : (a + q * n) / n = a / n + q := by
    rw [Nat.add_mul_div_right _ _ hn]
  rw [hmod, hdiv]
  by_cases h : a % n = 0
  · simp [h]
  · simp [h]
    omega
  done

/-- High 64 bits of `x * n`. -/
def lemireHigh (x n : Nat) : Nat := (x * n) / U64

/-- Low 64 bits of `x * n`. -/
def lemireLow (x n : Nat) : Nat := (x * n) % U64

/-- Rejection threshold: `2^64 % n`, equal to `n.wrapping_neg() % n`. -/
def lemireThreshold (n : Nat) : Nat := U64 % n

/-- A draw is accepted when its low word is at least the threshold. -/
def lemireAccept (x n : Nat) : Prop := lemireLow x n ≥ lemireThreshold n

/-- First accepted input for output `y`. -/
def lemireStart (y n : Nat) : Nat := ceilDiv (y * U64 + lemireThreshold n) n

/-- Number of accepted inputs per output. -/
def lemireQ (n : Nat) : Nat := U64 / n

theorem threshold_lt (n : Nat) (hn : 0 < n) : lemireThreshold n < n := by
  unfold lemireThreshold
  exact Nat.mod_lt _ hn
  done

theorem u64_decomp (n : Nat) (_hn : 0 < n) :
    U64 = lemireQ n * n + lemireThreshold n := by
  unfold lemireQ lemireThreshold
  have h := Nat.div_add_mod U64 n
  rw [Nat.mul_comm n (U64 / n)] at h
  exact h.symm
  done

theorem start_mul_ge (y n : Nat) (hn : 0 < n) :
    y * U64 + lemireThreshold n ≤ lemireStart y n * n := by
  unfold lemireStart
  exact ceilDiv_mul_ge _ _ hn
  done

theorem start_mul_lt (y n : Nat) (hn : 0 < n) :
    lemireStart y n * n < y * U64 + lemireThreshold n + n := by
  unfold lemireStart
  exact ceilDiv_mul_lt _ _ hn
  done

theorem u64_succ_decomp (y n : Nat) (hn : 0 < n) :
    (y + 1) * U64 = y * U64 + lemireQ n * n + lemireThreshold n := by
  have hB := u64_decomp n hn
  rw [Nat.add_mul, Nat.one_mul, hB, Nat.mul_add]
  ac_rfl
  done

theorem start_add_q_mul_ge (y n : Nat) (hn : 0 < n) :
    (y + 1) * U64 ≤ (lemireStart y n + lemireQ n) * n := by
  have hs := start_mul_ge y n hn
  have hd := u64_succ_decomp y n hn
  rw [hd, Nat.add_mul]
  omega
  done

theorem start_add_q_mul_lt (y n : Nat) (hn : 0 < n) :
    (lemireStart y n + lemireQ n) * n < (y + 1) * U64 + n := by
  have hs := start_mul_lt y n hn
  have hd := u64_succ_decomp y n hn
  rw [hd, Nat.add_mul]
  omega
  done

theorem q_pos (n : Nat) (hn : 0 < n) (hnB : n ≤ U64) : 0 < lemireQ n := by
  unfold lemireQ
  exact Nat.div_pos hnB hn
  done

theorem lemire_high_lt (n x : Nat) (hn : 0 < n) (_hnB : n ≤ U64) (hx : x < U64) :
    lemireHigh x n < n := by
  unfold lemireHigh
  rw [Nat.div_lt_iff_lt_mul u64_pos]
  rw [Nat.mul_comm n U64]
  exact Nat.mul_lt_mul_of_pos_right hx hn
  done

theorem lemire_low_lt (x n : Nat) : lemireLow x n < U64 := by
  unfold lemireLow
  exact Nat.mod_lt _ u64_pos
  done

theorem lemire_decomp (x n : Nat) :
    lemireHigh x n * U64 + lemireLow x n = x * n := by
  unfold lemireHigh lemireLow
  have h := Nat.div_add_mod (x * n) U64
  rw [Nat.mul_comm U64 ((x * n) / U64)] at h
  exact h
  done

theorem lemire_accept_iff (n x : Nat) (hn : 0 < n) (hnB : n ≤ U64) (hx : x < U64) :
    lemireAccept x n ↔
      lemireStart (lemireHigh x n) n ≤ x ∧
      x < lemireStart (lemireHigh x n) n + lemireQ n := by
  have hy : lemireHigh x n < n := lemire_high_lt n x hn hnB hx
  have hq : 0 < lemireQ n := q_pos n hn hnB
  have hdecomp := lemire_decomp x n
  have hsge := start_mul_ge (lemireHigh x n) n hn
  have hslt := start_mul_lt (lemireHigh x n) n hn
  have hnge := start_add_q_mul_ge (lemireHigh x n) n hn
  have hnlt := start_add_q_mul_lt (lemireHigh x n) n hn
  constructor
  · intro hacc
    have hlow : lemireLow x n ≥ lemireThreshold n := hacc
    have hxge : lemireStart (lemireHigh x n) n ≤ x := by
      have h1 : lemireHigh x n * U64 + lemireThreshold n ≤ x * n := by omega
      exact ceilDiv_le_of_le hn h1
    have hxlt : x * n < (lemireStart (lemireHigh x n) n + lemireQ n) * n := by
      have h1 : x * n < (lemireHigh x n + 1) * U64 := by
        have hl := lemire_low_lt x n
        rw [← hdecomp, Nat.add_mul, Nat.one_mul]
        omega
      omega
    have hxge_mul : lemireStart (lemireHigh x n) n * n ≤ x * n :=
      Nat.mul_le_mul_right n hxge
    exact ⟨Nat.le_of_mul_le_mul_right hxge_mul hn, lt_of_mul_lt_mul_right_core hn hxlt⟩
  · intro h
    rcases h with ⟨hge, hlt⟩
    have hxlt : x * n < (lemireHigh x n + 1) * U64 := by
      have hle : x ≤ lemireStart (lemireHigh x n) n + lemireQ n - 1 := by omega
      have hmul : x * n ≤ (lemireStart (lemireHigh x n) n + lemireQ n - 1) * n :=
        Nat.mul_le_mul_right n hle
      have hsubadd : (lemireStart (lemireHigh x n) n + lemireQ n - 1) * n + n
          = (lemireStart (lemireHigh x n) n + lemireQ n) * n := by
        have h1 : (lemireStart (lemireHigh x n) n + lemireQ n - 1) + 1
            = lemireStart (lemireHigh x n) n + lemireQ n := by omega
        calc
          (lemireStart (lemireHigh x n) n + lemireQ n - 1) * n + n
              = (lemireStart (lemireHigh x n) n + lemireQ n - 1) * n + 1 * n := by
                rw [Nat.one_mul]
          _ = ((lemireStart (lemireHigh x n) n + lemireQ n - 1) + 1) * n := by
                rw [← Nat.add_mul]
          _ = (lemireStart (lemireHigh x n) n + lemireQ n) * n := by
                rw [h1]
      have hpred : (lemireStart (lemireHigh x n) n + lemireQ n - 1) * n < (lemireHigh x n + 1) * U64 := by
        omega
      exact Nat.lt_of_le_of_lt hmul hpred
    have hxge : lemireHigh x n * U64 + lemireThreshold n ≤ x * n := by
      have h1 : lemireStart (lemireHigh x n) n * n ≤ x * n :=
        Nat.mul_le_mul_right n hge
      exact Nat.le_trans hsge h1
    have hle : lemireHigh x n * U64 ≤ x * n := by omega
    have hd : x * n - lemireHigh x n * U64 < U64 := by
      apply Nat.sub_lt_left_of_lt_add hle
      rw [Nat.add_mul, Nat.one_mul] at hxlt
      exact hxlt
    have hge_r : lemireThreshold n ≤ x * n - lemireHigh x n * U64 := by
      rw [Nat.le_sub_iff_add_le hle]
      rw [Nat.add_comm]
      exact hxge
    have hdadd : x * n - lemireHigh x n * U64 + lemireHigh x n * U64 = x * n :=
      Nat.sub_add_cancel hle
    have hd' : x * n - U64 * lemireHigh x n < U64 := by
      rw [Nat.mul_comm U64 (lemireHigh x n)]
      exact hd
    have hhigh : (x * n) / U64 = lemireHigh x n := by
      rw [← hdadd, Nat.mul_comm (lemireHigh x n) U64]
      rw [Nat.add_mul_div_left _ _ u64_pos]
      rw [Nat.div_eq_of_lt hd']
      omega
    have hlow : (x * n) % U64 = x * n - lemireHigh x n * U64 := by
      rw [← hdadd, Nat.mul_comm (lemireHigh x n) U64]
      rw [Nat.add_mul_mod_self_left]
      rw [Nat.mod_eq_of_lt hd']
      omega
    unfold lemireAccept lemireLow lemireThreshold
    rw [hlow]
    exact hge_r
  done

theorem start_step (y n : Nat) (hn : 0 < n) (hnB : n ≤ U64) :
    lemireStart y n + lemireQ n ≤ lemireStart (y + 1) n := by
  by_cases h : lemireStart y n + lemireQ n ≤ lemireStart (y + 1) n
  · exact h
  · exfalso
    have hle : lemireStart (y + 1) n + 1 ≤ lemireStart y n + lemireQ n := by omega
    have hmul : (lemireStart (y + 1) n + 1) * n ≤ (lemireStart y n + lemireQ n) * n :=
      Nat.mul_le_mul_right n hle
    have hs := start_mul_ge (y + 1) n hn
    have hlt := start_add_q_mul_lt y n hn
    have hq := q_pos n hn hnB
    rw [Nat.add_mul, Nat.one_mul] at hmul
    omega
  done

theorem start_le_add (n : Nat) (hn : 0 < n) (hnB : n ≤ U64) (y k : Nat) :
    lemireStart y n ≤ lemireStart (y + k) n := by
  induction k with
  | zero => simp
  | succ k ih =>
    have hs := start_step (y + k) n hn hnB
    have hq := q_pos n hn hnB
    rw [← Nat.add_assoc]
    omega
  done

theorem start_le_add_succ (n : Nat) (hn : 0 < n) (hnB : n ≤ U64) (y k : Nat) :
    lemireStart y n + lemireQ n ≤ lemireStart (y + (k + 1)) n := by
  induction k with
  | zero => simpa using start_step y n hn hnB
  | succ k ih =>
    have hs := start_step (y + (k + 1)) n hn hnB
    have hq := q_pos n hn hnB
    rw [← Nat.add_assoc]
    omega
  done

theorem start_le_of_le (n : Nat) (hn : 0 < n) (hnB : n ≤ U64) {y1 y2 : Nat}
    (h : y1 ≤ y2) : lemireStart y1 n ≤ lemireStart y2 n := by
  rcases Nat.exists_eq_add_of_le h with ⟨k, rfl⟩
  exact start_le_add n hn hnB y1 k
  done

theorem start_le_of_lt (n : Nat) (hn : 0 < n) (hnB : n ≤ U64) {y1 y2 : Nat}
    (h : y1 < y2) : lemireStart y1 n + lemireQ n ≤ lemireStart y2 n := by
  have hle : y1 + 1 ≤ y2 := h
  rcases Nat.exists_eq_add_of_le hle with ⟨k, hk⟩
  have hy : y2 = y1 + (k + 1) := by omega
  rw [hy]
  exact start_le_add_succ n hn hnB y1 k
  done

theorem start_last (n : Nat) (hn : 0 < n) (_hnB : n ≤ U64) :
    lemireStart (n - 1) n + lemireQ n ≤ U64 := by
  have hlt := start_add_q_mul_lt (n - 1) n hn
  have hn1 : (n - 1) + 1 = n := Nat.sub_add_cancel (by omega)
  have h1 : ((n - 1) + 1) * U64 + n = (U64 + 1) * n := by
    rw [hn1]
    rw [Nat.add_mul, Nat.one_mul]
    rw [Nat.mul_comm n U64]
  rw [h1] at hlt
  have h2 : lemireStart (n - 1) n + lemireQ n < U64 + 1 :=
    lt_of_mul_lt_mul_right_core hn hlt
  omega
  done

theorem start_add_lt_u64 (y n : Nat) (hn : 0 < n) (hnB : n ≤ U64) (hy : y < n) :
    lemireStart y n + lemireQ n ≤ U64 := by
  have hlast := start_last n hn hnB
  have hmono := start_le_of_le n hn hnB (by omega : y ≤ n - 1)
  omega
  done

theorem lemire_injective (n : Nat) (hn : 0 < n) (hnB : n ≤ U64) :
    ∀ y1 y2 j1 j2, y1 < n → y2 < n → j1 < lemireQ n → j2 < lemireQ n →
      lemireStart y1 n + j1 = lemireStart y2 n + j2 → y1 = y2 ∧ j1 = j2 := by
  intro y1 y2 j1 j2 hy1 hy2 hj1 hj2 heq
  by_cases h : y1 = y2
  · subst h
    constructor
    · rfl
    · omega
  · exfalso
    have hcases : y1 < y2 ∨ y2 < y1 := by omega
    rcases hcases with hlt | hlt
    · have hsep := start_le_of_lt n hn hnB hlt
      omega
    · have hsep := start_le_of_lt n hn hnB hlt
      omega
  done

theorem interval_high (n y x : Nat) (hn : 0 < n) (hnB : n ≤ U64) (_hx : x < U64)
    (hge : lemireStart y n ≤ x) (hlt : x < lemireStart y n + lemireQ n) :
    lemireHigh x n = y ∧ lemireAccept x n := by
  have hq : 0 < lemireQ n := q_pos n hn hnB
  have hnlt := start_add_q_mul_lt y n hn
  have hxlt : x * n < (y + 1) * U64 := by
    have hle : x ≤ lemireStart y n + lemireQ n - 1 := by omega
    have hmul : x * n ≤ (lemireStart y n + lemireQ n - 1) * n :=
      Nat.mul_le_mul_right n hle
    have hsubadd : (lemireStart y n + lemireQ n - 1) * n + n
        = (lemireStart y n + lemireQ n) * n := by
      have h1 : (lemireStart y n + lemireQ n - 1) + 1 = lemireStart y n + lemireQ n := by omega
      calc
        (lemireStart y n + lemireQ n - 1) * n + n
            = (lemireStart y n + lemireQ n - 1) * n + 1 * n := by
              rw [Nat.one_mul]
        _ = ((lemireStart y n + lemireQ n - 1) + 1) * n := by
              rw [← Nat.add_mul]
        _ = (lemireStart y n + lemireQ n) * n := by
              rw [h1]
    have hpred : (lemireStart y n + lemireQ n - 1) * n < (y + 1) * U64 := by
      omega
    exact Nat.lt_of_le_of_lt hmul hpred
  have hxge : y * U64 + lemireThreshold n ≤ x * n := by
    have h1 : lemireStart y n * n ≤ x * n := Nat.mul_le_mul_right n hge
    exact Nat.le_trans (start_mul_ge y n hn) h1
  have hle : y * U64 ≤ x * n := by omega
  have hd : x * n - y * U64 < U64 := by
    apply Nat.sub_lt_left_of_lt_add hle
    rw [Nat.add_mul, Nat.one_mul] at hxlt
    exact hxlt
  have hge_r : lemireThreshold n ≤ x * n - y * U64 := by
    rw [Nat.le_sub_iff_add_le hle]
    rw [Nat.add_comm]
    exact hxge
  have hdadd : x * n - y * U64 + y * U64 = x * n := Nat.sub_add_cancel hle
  have hd' : x * n - U64 * y < U64 := by
    rw [Nat.mul_comm U64 y]
    exact hd
  have hhigh : (x * n) / U64 = y := by
    rw [← hdadd, Nat.mul_comm y U64]
    rw [Nat.add_mul_div_left _ _ u64_pos]
    rw [Nat.div_eq_of_lt hd']
    omega
  have hlow : (x * n) % U64 = x * n - y * U64 := by
    rw [← hdadd, Nat.mul_comm y U64]
    rw [Nat.add_mul_mod_self_left]
    rw [Nat.mod_eq_of_lt hd']
    omega
  constructor
  · exact hhigh
  · unfold lemireAccept lemireLow lemireThreshold
    rw [hlow]
    exact hge_r
  done

theorem lemire_image_accept (n y j : Nat) (hn : 0 < n) (hnB : n ≤ U64)
    (hy : y < n) (hj : j < lemireQ n) :
    lemireAccept (lemireStart y n + j) n ∧ lemireStart y n + j < U64 := by
  have hxlt := start_add_lt_u64 y n hn hnB hy
  have hx : lemireStart y n + j < U64 := by omega
  have hge : lemireStart y n ≤ lemireStart y n + j := by omega
  have hlt : lemireStart y n + j < lemireStart y n + lemireQ n := by omega
  exact ⟨(interval_high n y (lemireStart y n + j) hn hnB hx hge hlt).2, hx⟩
  done

theorem lemire_accepted_image (n x : Nat) (hn : 0 < n) (hnB : n ≤ U64) (hx : x < U64)
    (hacc : lemireAccept x n) :
    ∃ y, y < n ∧ ∃ j, j < lemireQ n ∧ x = lemireStart y n + j := by
  have hy : lemireHigh x n < n := lemire_high_lt n x hn hnB hx
  have h := (lemire_accept_iff n x hn hnB hx).mp hacc
  refine ⟨lemireHigh x n, hy, x - lemireStart (lemireHigh x n) n, ?_, ?_⟩
  · omega
  · omega
  done

theorem lemire_bijection (n : Nat) (hn : 0 < n) (hnB : n ≤ U64) :
    ∀ x, x < U64 →
      (lemireAccept x n ↔
        ∃ y, y < n ∧ ∃ j, j < lemireQ n ∧ x = lemireStart y n + j) := by
  intro x hx
  constructor
  · intro hacc
    exact lemire_accepted_image n x hn hnB hx hacc
  · rintro ⟨y, hy, j, hj, rfl⟩
    exact (lemire_image_accept n y j hn hnB hy hj).1
  done

/-- Single-draw model of the Rust primitive: accepted draws return the high word. -/
def lemireAcceptB (x n : Nat) : Bool :=
  decide (lemireLow x n ≥ lemireThreshold n)

def lemire (x n : Nat) : Option Nat :=
  match lemireAcceptB x n with
  | true => some (lemireHigh x n)
  | false => none

theorem lemire_golden_n1_x0 : lemire 0 1 = some 0 := by
  decide
  done

theorem lemire_golden_n1_x1 : lemire 1 1 = some 0 := by
  decide
  done

theorem lemire_golden_n5_x0 : lemire 0 5 = none := by
  decide
  done

theorem lemire_golden_n5_x1 : lemire 1 5 = some 0 := by
  decide
  done

theorem lemire_golden_n5_x2 : lemire 2 5 = some 0 := by
  decide
  done

theorem lemire_golden_n_u64_x0 : lemire 0 U64 = some 0 := by
  decide
  done

theorem lemire_golden_n_u64_x1 : lemire 1 U64 = some 1 := by
  decide
  done
