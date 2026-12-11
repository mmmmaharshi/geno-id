import Genoid.CacheSound
import Genoid.MemoRun

namespace Genoid.Conditioning

theorem foldMemo_sound (d : Nat) (fs : List Factor)
    (f : Nat → Cache → Nat × Cache) (g : Nat → Nat)
    (xs : List Nat) (acc : Nat × Cache)
    (hacc : CacheSound d fs acc.2)
    (h : ∀ x, x ∈ xs → ∀ cache, CacheSound d fs cache →
      ∃ c', f x cache = (g x, c') ∧ CacheSound d fs c') :
    ∃ c', foldMemo d f xs acc = (acc.1 + (xs.map g).sum, c') ∧
      CacheSound d fs c' := by
  induction xs generalizing acc with
  | nil => exact ⟨acc.2, rfl, hacc⟩
  | cons x rest ih =>
    obtain ⟨c1, hf, hc1⟩ := h x (by simp) acc.2 hacc
    obtain ⟨c2, hfold, hc2⟩ := ih (acc.1 + g x, c1) hc1
      (fun y hy cache hc => h y (by simp [hy]) cache hc)
    refine ⟨c2, ?_, hc2⟩
    simp only [foldMemo, hf, hfold, List.map_cons, List.sum_cons]
    rw [Nat.add_assoc]
  done

end Genoid.Conditioning