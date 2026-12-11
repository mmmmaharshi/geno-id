import Std

namespace Genoid.Conditioning

abbrev Partial := List (Option Nat)

def setAt : Partial → Nat → Nat → Partial
  | [], _, _ => []
  | _ :: xs, 0, x => some x :: xs
  | y :: xs, n + 1, x => y :: setAt xs n x

def getAt : Partial → Nat → Option Nat
  | [], _ => none
  | x :: _, 0 => x
  | _ :: xs, n + 1 => getAt xs n

/-- A factor becomes decided when its scope is assigned. Once it is false,
further assignments cannot revive it. -/
structure Factor where
  scope : List Nat
  eval : Partial → Option Bool
  mono : ∀ a v x, getAt a v = none → eval a = some false → eval (setAt a v x) = some false
  scope_local : ∀ a b, (∀ v, v ∈ scope → getAt a v = getAt b v) → eval a = eval b
  undecided : ∀ a v, v ∈ scope → getAt a v = none → eval a = none
  decided : ∀ a, (∀ v, v ∈ scope → getAt a v ≠ none) → ∃ b, eval a = some b

/-- A factor is active when its scope still contains a variable to eliminate. -/
def active (f : Factor) (order : List Nat) : Bool :=
  f.scope.any (fun v => order.contains v)

/-- Variables already assigned that an active factor can still observe. This is
 the memoization separator. -/
def frontier (fs : List Factor) (order : List Nat) : List Nat :=
  (fs.filter (fun f => active f order)).flatMap
    (fun f => f.scope.filter (fun v => !order.contains v))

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
    (hv : getAt a v = none) (h : factorsOK fs a = false) :
    factorsOK fs (setAt a v x) = false := by
  induction fs with
  | nil => simp [factorsOK] at h
  | cons f rest ih =>
    simp only [factorsOK] at h ⊢
    cases hf : factorOK f a
    · have heval : f.eval a = some false := (factorOK_false_iff f a).mp hf
      have heval' : f.eval (setAt a v x) = some false := f.mono a v x hv heval
      have hok : factorOK f (setAt a v x) = false :=
        (factorOK_false_iff f (setAt a v x)).mpr heval'
      simp [hok]
    · have hr : factorsOK rest a = false := by simp [hf] at h; exact h
      have hir := ih hr
      simp [hir]
  done

/-- Every variable in an active factor's scope is either still to be
 eliminated or appears in the frontier. The frontier therefore separates the
 active factors from the eliminated past. -/
theorem active_scope_subset_frontier (fs : List Factor) (order : List Nat)
    (f : Factor) (hf : f ∈ fs) (hactive : active f order = true) :
    ∀ v, v ∈ f.scope → v ∈ frontier fs order ∨ v ∈ order := by
  intro v hv
  by_cases hord : order.contains v
  · exact Or.inr (List.contains_iff_mem.mp hord)
  · left
    apply List.mem_flatMap.mpr
    refine ⟨f, ?_, ?_⟩
    · apply List.mem_filter.mpr
      exact ⟨hf, hactive⟩
    · apply List.mem_filter.mpr
      refine ⟨hv, ?_⟩
      simpa using hord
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
theorem getAt_setAt_same (a : Partial) (v x : Nat) (h : v < a.length) :
    getAt (setAt a v x) v = some x := by
  induction v generalizing a with
  | zero =>
    cases a with
    | nil => simp at h
    | cons y ys => rfl
  | succ n ih =>
    cases a with
    | nil => simp at h
    | cons y ys =>
      apply ih ys
      simpa using h
  done

theorem getAt_setAt_ne (a : Partial) (v w x : Nat) (h : v ≠ w) :
    getAt (setAt a v x) w = getAt a w := by
  induction v generalizing a w with
  | zero =>
    cases w with
    | zero => contradiction
    | succ m => cases a <;> rfl
  | succ n ih =>
    cases w with
    | zero => cases a <;> rfl
    | succ m =>
      cases a with
      | nil => rfl
      | cons y ys => exact ih ys m (by omega)
  done

theorem countFrom_eq_noPrune (d : Nat) (order : List Nat) (fs : List Factor)
    (a : Partial) (hnd : order.Nodup)
    (hord : ∀ v, v ∈ order → getAt a v = none) :
    countFrom d order fs a = countNoPrune d order fs a := by
  induction order generalizing a with
  | nil =>
    simp [countFrom, countNoPrune]
  | cons v rest ih =>
    have hvrest : v ∉ rest := (List.nodup_cons.mp hnd).1
    have hnd_rest : rest.Nodup := (List.nodup_cons.mp hnd).2
    by_cases h : factorsOK fs a
    · simp only [countFrom, countNoPrune, h]
      apply sum_map_congr
      intro x _
      apply ih (setAt a v x) hnd_rest
      intro w hw
      have hwv : v ≠ w := by
        intro hvw
        apply hvrest
        simpa [hvw] using hw
      rw [getAt_setAt_ne a v w x hwv]
      exact hord w (by simp [hw])
    · have hf : factorsOK fs a = false := by
        cases hb : factorsOK fs a <;> simp_all
      have hv : getAt a v = none := hord v (by simp)
      have hchild : ∀ x, countNoPrune d rest fs (setAt a v x) = 0 := by
        intro x
        have hfx : factorsOK fs (setAt a v x) = false :=
          factorsOK_false_persists fs a v x hv hf
        have hc : countFrom d rest fs (setAt a v x) = 0 := by
          unfold countFrom
          rw [hfx]
          simp
        have hord_child : ∀ w, w ∈ rest → getAt (setAt a v x) w = none := by
          intro w hw
          have hwv : v ≠ w := by
            intro hvw
            apply hvrest
            simpa [hvw] using hw
          rw [getAt_setAt_ne a v w x hwv]
          exact hord w (by simp [hw])
        rw [← ih (setAt a v x) hnd_rest hord_child]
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

theorem factorOK_congr (f : Factor) (a b : Partial)
    (h : ∀ v, v ∈ f.scope → getAt a v = getAt b v) :
    factorOK f a = factorOK f b := by
  unfold factorOK
  rw [f.scope_local a b h]
  done

theorem mem_frontier_iff (fs : List Factor) (order : List Nat) (v : Nat) :
    v ∈ frontier fs order ↔
      ∃ f ∈ fs, active f order = true ∧ v ∈ f.scope ∧ (!order.contains v) = true := by
  unfold frontier
  rw [List.mem_flatMap]
  constructor
  · rintro ⟨f, hf, hv⟩
    rw [List.mem_filter] at hf hv
    exact ⟨f, hf.1, hf.2, hv.1, hv.2⟩
  · rintro ⟨f, hf, ha, hv, hn⟩
    refine ⟨f, ?_, ?_⟩
    · rw [List.mem_filter]
      exact ⟨hf, ha⟩
    · rw [List.mem_filter]
      exact ⟨hv, hn⟩
  done

theorem frontier_rest_subset (fs : List Factor) (order : List Nat) (w v : Nat) :
    v ∈ frontier fs order → v = w ∨ v ∈ frontier fs (w :: order) := by
  intro hv
  by_cases hvw : v = w
  · exact Or.inl hvw
  · right
    rw [mem_frontier_iff] at hv ⊢
    obtain ⟨f, hf, ha, hscope, hnot⟩ := hv
    refine ⟨f, hf, ?_, hscope, ?_⟩
    · rw [active] at ha ⊢
      rw [List.any_eq_true] at ha ⊢
      obtain ⟨u, hu, hcu⟩ := ha
      exact ⟨u, hu, List.contains_iff_mem.mpr (List.mem_cons.mpr (Or.inr (List.contains_iff_mem.mp hcu)))⟩
    · have hnot_rest : order.contains v = false := by
        cases h : order.contains v <;> simp_all
      have hmem_rest : v ∉ order := by
        intro hm
        have hc := List.contains_iff_mem.mpr hm
        rw [hnot_rest] at hc
        contradiction
      have hmem_cons : ¬ v ∈ w :: order := by
        intro hm
        rcases List.mem_cons.mp hm with hvw' | h
        · exact hvw hvw'
        · exact hmem_rest h
      have hfalse : (w :: order).contains v = false := by
        cases h : (w :: order).contains v <;> simp_all
      simpa using hfalse
  done


theorem eval_active_none (f : Factor) (order : List Nat) (a : Partial)
    (ha : active f order = true)
    (h : ∀ v, v ∈ order → getAt a v = none) :
    f.eval a = none := by
  rw [active] at ha
  rw [List.any_eq_true] at ha
  obtain ⟨v, hv, hc⟩ := ha
  exact f.undecided a v hv (h v (List.contains_iff_mem.mp hc))
  done

theorem factorOK_active_true (f : Factor) (order : List Nat) (a : Partial)
    (ha : active f order = true)
    (h : ∀ v, v ∈ order → getAt a v = none) :
    factorOK f a = true := by
  unfold factorOK
  rw [eval_active_none f order a ha h]
  done

theorem factorOK_true_eval (f : Factor) (a : Partial) (h : factorOK f a = true) :
    f.eval a = none ∨ f.eval a = some true := by
  unfold factorOK at h
  cases he : f.eval a with
  | none => exact Or.inl rfl
  | some b =>
    cases b with
    | false => simp [he] at h
    | true => exact Or.inr rfl
  done

theorem factorsOK_true_all (fs : List Factor) (a : Partial)
    (h : factorsOK fs a = true) :
    ∀ f, f ∈ fs → factorOK f a = true := by
  induction fs with
  | nil => intro f hf; simp at hf
  | cons f rest ih =>
    simp [factorsOK] at h
    intro g hg
    rcases List.mem_cons.mp hg with rfl | hg
    · exact h.1
    · exact ih h.2 g hg
  done

theorem active_false_not_mem (f : Factor) (order : List Nat)
    (h : active f order = false) :
    ∀ v, v ∈ f.scope → v ∉ order := by
  intro v hv hmem
  have htrue : active f order = true := by
    rw [active]
    exact List.any_eq_true.mpr ⟨v, hv, List.contains_iff_mem.mpr hmem⟩
  rw [htrue] at h
  contradiction
  done

theorem eval_setAt_not_mem (f : Factor) (a : Partial) (v x : Nat)
    (h : v ∉ f.scope) :
    f.eval (setAt a v x) = f.eval a := by
  apply f.scope_local
  intro w hw
  apply getAt_setAt_ne
  intro hvw
  apply h
  simpa [hvw] using hw
  done

end Genoid.Conditioning
