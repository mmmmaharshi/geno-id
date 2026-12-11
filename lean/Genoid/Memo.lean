import Genoid.Conditioning

namespace Genoid.Conditioning

def OrderedNone (order : List Nat) (a : Partial) : Prop :=
  ∀ v, v ∈ order → getAt a v = none

def AssignedOutside (order : List Nat) (a : Partial) : Prop :=
  ∀ v, v ∉ order → getAt a v ≠ none

def FrontierAgree (fs : List Factor) (order : List Nat) (a b : Partial) : Prop :=
  ∀ v, v ∈ frontier fs order → getAt a v = getAt b v

theorem factorOK_child_eq (fs : List Factor) (order : List Nat) (a b : Partial)
    (v x : Nat) (f : Factor) (hf : f ∈ fs)
    (hv : v ∈ order)
    (hboundA : ∀ w, w ∈ order → w < a.length)
    (hboundB : ∀ w, w ∈ order → w < b.length)
    (hordA : OrderedNone order a) (hordB : OrderedNone order b)
    (hassA : AssignedOutside order a) (hassB : AssignedOutside order b)
    (hconsA : factorsOK fs a = true) (hconsB : factorsOK fs b = true)
    (hfront : FrontierAgree fs order a b) :
    factorOK f (setAt a v x) = factorOK f (setAt b v x) := by
  have hfokA : factorOK f a = true := factorsOK_true_all fs a hconsA f hf
  have hfokB : factorOK f b = true := factorsOK_true_all fs b hconsB f hf
  by_cases hactive : active f order = true
  · have hscope : ∀ w, w ∈ f.scope → getAt (setAt a v x) w = getAt (setAt b v x) w := by
      intro w hw
      by_cases hwv : w = v
      · subst w
        rw [getAt_setAt_same a v x (hboundA v hv)]
        rw [getAt_setAt_same b v x (hboundB v hv)]
      · rw [getAt_setAt_ne a v w x (Ne.symm hwv)]
        rw [getAt_setAt_ne b v w x (Ne.symm hwv)]
        by_cases hwo : w ∈ order
        · rw [hordA w hwo, hordB w hwo]
        · apply hfront
          rw [mem_frontier_iff]
          refine ⟨f, hf, hactive, hw, ?_⟩
          cases hc : order.contains w with
          | false => rfl
          | true => exact False.elim (hwo (List.contains_iff_mem.mp hc))
    rw [factorOK_congr f (setAt a v x) (setAt b v x) hscope]
  · have hact : active f order = false := by
      cases h : active f order <;> simp_all
    have hnotmem : v ∉ f.scope := by
      intro hvs
      exact (active_false_not_mem f order hact v hvs) hv
    have hevalA : f.eval a = some true := by
      rcases factorOK_true_eval f a hfokA with hnone | htrue
      · exfalso
        have hall : ∀ w, w ∈ f.scope → getAt a w ≠ none := by
          intro w hw
          exact hassA w (active_false_not_mem f order hact w hw)
        obtain ⟨bval, hbval⟩ := f.decided a hall
        rw [hnone] at hbval
        contradiction
      · exact htrue
    have hevalB : f.eval b = some true := by
      rcases factorOK_true_eval f b hfokB with hnone | htrue
      · exfalso
        have hall : ∀ w, w ∈ f.scope → getAt b w ≠ none := by
          intro w hw
          exact hassB w (active_false_not_mem f order hact w hw)
        obtain ⟨bval, hbval⟩ := f.decided b hall
        rw [hnone] at hbval
        contradiction
      · exact htrue
    unfold factorOK
    rw [eval_setAt_not_mem f a v x hnotmem]
    rw [eval_setAt_not_mem f b v x hnotmem]
    rw [hevalA, hevalB]
  done


theorem factorsOK_congr_each (fs : List Factor) (a b : Partial)
    (h : ∀ f, f ∈ fs → factorOK f a = factorOK f b) :
    factorsOK fs a = factorsOK fs b := by
  induction fs with
  | nil => rfl
  | cons f rest ih =>
    simp [factorsOK]
    rw [h f (by simp)]
    rw [ih (fun g hg => h g (by simp [hg]))]
  done

theorem factorsOK_child_eq (fs : List Factor) (order : List Nat) (a b : Partial)
    (v x : Nat)
    (hv : v ∈ order)
    (hboundA : ∀ w, w ∈ order → w < a.length)
    (hboundB : ∀ w, w ∈ order → w < b.length)
    (hordA : OrderedNone order a) (hordB : OrderedNone order b)
    (hassA : AssignedOutside order a) (hassB : AssignedOutside order b)
    (hconsA : factorsOK fs a = true) (hconsB : factorsOK fs b = true)
    (hfront : FrontierAgree fs order a b) :
    factorsOK fs (setAt a v x) = factorsOK fs (setAt b v x) := by
  apply factorsOK_congr_each
  intro f hf
  exact factorOK_child_eq fs order a b v x f hf hv hboundA hboundB hordA hordB hassA hassB hconsA hconsB hfront
  done


theorem setAt_length (a : Partial) (v x : Nat) :
    (setAt a v x).length = a.length := by
  induction v generalizing a with
  | zero => cases a <;> rfl
  | succ n ih => cases a <;> simp [setAt, ih]
  done

theorem countFrom_frontier_congr (d : Nat) (order : List Nat) (fs : List Factor)
    (a b : Partial)
    (hnd : order.Nodup)
    (hboundA : ∀ w, w ∈ order → w < a.length)
    (hboundB : ∀ w, w ∈ order → w < b.length)
    (hordA : OrderedNone order a) (hordB : OrderedNone order b)
    (hassA : AssignedOutside order a) (hassB : AssignedOutside order b)
    (hconsA : factorsOK fs a = true) (hconsB : factorsOK fs b = true)
    (hfront : FrontierAgree fs order a b) :
    countFrom d order fs a = countFrom d order fs b := by
  induction order generalizing a b with
  | nil =>
    simp [countFrom, hconsA, hconsB]
  | cons v rest ih =>
    have hv : v ∈ v :: rest := by simp
    have hvrest : v ∉ rest := (List.nodup_cons.mp hnd).1
    have hnd_rest : rest.Nodup := (List.nodup_cons.mp hnd).2
    simp only [countFrom, hconsA, hconsB, if_true]
    apply sum_map_congr
    intro x _
    have hsetA : (setAt a v x).length = a.length := setAt_length a v x
    have hsetB : (setAt b v x).length = b.length := setAt_length b v x
    have hordA' : OrderedNone rest (setAt a v x) := by
      intro w hw
      have hwv : v ≠ w := by
        intro hvw
        apply hvrest
        simpa [hvw] using hw
      rw [getAt_setAt_ne a v w x hwv]
      exact hordA w (by simp [hw])
    have hordB' : OrderedNone rest (setAt b v x) := by
      intro w hw
      have hwv : v ≠ w := by
        intro hvw
        apply hvrest
        simpa [hvw] using hw
      rw [getAt_setAt_ne b v w x hwv]
      exact hordB w (by simp [hw])
    have hassA' : AssignedOutside rest (setAt a v x) := by
      intro w hw
      by_cases hwv : w = v
      · subst w
        rw [getAt_setAt_same a v x (hboundA v hv)]
        simp
      · have hwv' : v ≠ w := Ne.symm hwv
        rw [getAt_setAt_ne a v w x hwv']
        apply hassA w
        intro hmem
        rcases List.mem_cons.mp hmem with h | h
        · exact hwv h
        · exact hw h
    have hassB' : AssignedOutside rest (setAt b v x) := by
      intro w hw
      by_cases hwv : w = v
      · subst w
        rw [getAt_setAt_same b v x (hboundB v hv)]
        simp
      · have hwv' : v ≠ w := Ne.symm hwv
        rw [getAt_setAt_ne b v w x hwv']
        apply hassB w
        intro hmem
        rcases List.mem_cons.mp hmem with h | h
        · exact hwv h
        · exact hw h
    have hboundA' : ∀ w, w ∈ rest → w < (setAt a v x).length := by
      intro w hw
      rw [hsetA]
      exact hboundA w (by simp [hw])
    have hboundB' : ∀ w, w ∈ rest → w < (setAt b v x).length := by
      intro w hw
      rw [hsetB]
      exact hboundB w (by simp [hw])
    have hfront' : FrontierAgree fs rest (setAt a v x) (setAt b v x) := by
      intro w hw
      by_cases hwv : w = v
      · subst w
        rw [getAt_setAt_same a v x (hboundA v hv)]
        rw [getAt_setAt_same b v x (hboundB v hv)]
      · have hwv' : v ≠ w := Ne.symm hwv
        rw [getAt_setAt_ne a v w x hwv']
        rw [getAt_setAt_ne b v w x hwv']
        rcases frontier_rest_subset fs rest v w hw with hvw | hmem
        · exact False.elim (hwv hvw)
        · exact hfront w hmem
    by_cases hchild : factorsOK fs (setAt a v x) = true
    · have hchildB : factorsOK fs (setAt b v x) = true := by
        rw [← factorsOK_child_eq fs (v :: rest) a b v x hv hboundA hboundB hordA hordB hassA hassB hconsA hconsB hfront]
        exact hchild
      exact ih (setAt a v x) (setAt b v x) hnd_rest hboundA' hboundB' hordA' hordB' hassA' hassB' hchild hchildB hfront'
    · have hchildFalse : factorsOK fs (setAt b v x) = false := by
        have heq := factorsOK_child_eq fs (v :: rest) a b v x hv hboundA hboundB hordA hordB hassA hassB hconsA hconsB hfront
        rw [← heq]
        cases hb : factorsOK fs (setAt a v x) <;> simp_all
      have hfalseA : factorsOK fs (setAt a v x) = false := by
        cases hb : factorsOK fs (setAt a v x) <;> simp_all
      unfold countFrom
      rw [hfalseA, hchildFalse]
      simp
  done

end Genoid.Conditioning
