import Mathlib.Data.Fintype.Vector
import Mathlib.Data.Fintype.Option
import Mathlib.Data.Fintype.BigOperators
import Mathlib.Data.Fintype.Prod
import Mathlib.Tactic

open Finset

namespace GenoidWidth

/-- A frontier key for a fixed frontier of width `w`: one value per variable. -/
abbrev FrontierKey (d w : Nat) := List.Vector (Fin d) w

theorem card_frontierKey (d w : Nat) :
    Fintype.card (FrontierKey d w) = d ^ w := by
  simp [FrontierKey, card_vector, Fintype.card_fin]

theorem nodup_keys_length_le (d w : Nat) (keys : List (FrontierKey d w))
    (h : keys.Nodup) :
    keys.length ≤ d ^ w := by
  have hle := List.Nodup.length_le_card h
  simpa [card_frontierKey] using hle

theorem level_bound (d w : Nat) (hd : 0 < d) (keys : List (FrontierKey d w))
    (h : keys.Nodup) :
    keys.length ≤ d ^ (w + 1) := by
  have h1 := nodup_keys_length_le d w keys h
  have h2 : d ^ w ≤ d ^ (w + 1) := by
    exact Nat.pow_le_pow_right hd (by omega)
  exact Nat.le_trans h1 h2

theorem memo_levels_bound (d w : Nat) (hd : 0 < d)
    (levels : List (List (FrontierKey d w)))
    (h : ∀ keys, keys ∈ levels → keys.Nodup) :
    (levels.map List.length).sum ≤ levels.length * d ^ (w + 1) := by
  induction levels with
  | nil => simp
  | cons keys rest ih =>
    have hkeys : keys.length ≤ d ^ (w + 1) :=
      level_bound d w hd keys (h keys (by simp))
    have hrest : (rest.map List.length).sum ≤ rest.length * d ^ (w + 1) :=
      ih (fun ks hks => h ks (by simp [hks]))
    simp only [List.map_cons, List.length_cons, List.sum_cons]
    calc
      keys.length + (rest.map List.length).sum
          ≤ d ^ (w + 1) + rest.length * d ^ (w + 1) :=
            Nat.add_le_add hkeys hrest
      _ = (rest.length + 1) * d ^ (w + 1) := by ring_nf


/-- Min-fill width: the largest frontier length in the elimination order. -/
def minFillWidth (frontiers : List Nat) : Nat :=
  frontiers.foldr max 0

theorem length_le_minFillWidth (frontiers : List Nat) (w : Nat)
    (hw : w ∈ frontiers) :
    w ≤ minFillWidth frontiers := by
  induction frontiers with
  | nil => simp at hw
  | cons x xs ih =>
    simp only [minFillWidth, List.foldr_cons]
    rcases List.mem_cons.mp hw with rfl | hmem
    · exact Nat.le_max_left w (xs.foldr max 0)
    · exact Nat.le_trans (ih hmem) (Nat.le_max_right x (xs.foldr max 0))

theorem memo_state_bound (n d w : Nat) (hd : 0 < d)
    (levels : List (List (FrontierKey d w)))
    (hn : levels.length = n)
    (h : ∀ keys, keys ∈ levels → keys.Nodup) :
    (levels.map List.length).sum ≤ n * d ^ (w + 1) := by
  rw [← hn]
  exact memo_levels_bound d w hd levels h

end GenoidWidth
