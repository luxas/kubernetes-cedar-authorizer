import KcaAeneas.Correspondence

/-!
# `KcaAeneas.Iter`: `Iterator::any` on a slice is `List.any`

About the model of `Iter::any` in `Extracted/KcaCore/FunsExternal.lean` (trusted) and Aeneas's
`core.slice.Slice.iter`. A closure that does not change its state and never fails is a predicate.
-/

namespace KcaAeneas

open Aeneas Aeneas.Std Result

theorem anyLoop_eq {T F : Type _} (inst : core.ops.function.FnMut F T Bool) (slice : Slice T) (p : T → Bool)
    (st : F) : ∀ (l : List T), (∀ x ∈ l, inst.call_mut st x = ok (p x, st)) →
    ∀ (i : Nat), ∃ it, core.slice.iter.Iter.anyLoop inst slice l i st = ok (l.any p, it) := by
  intro l hcall
  induction l with
  | nil => intro i; exact ⟨_, rfl⟩
  | cons x rest ih =>
    intro i
    have ih := ih (fun y hy => hcall y (List.mem_cons_of_mem x hy))
    rw [core.slice.iter.Iter.anyLoop, hcall x List.mem_cons_self]
    simp only [List.any_cons]
    cases hp : p x
    · simpa using ih (i + 1)
    · exact ⟨⟨slice, i + 1⟩, by simp⟩

@[simp] theorem vec_deref_val {T : Type _} (v : alloc.vec.Vec T) : (alloc.vec.Vec.deref v).val = v.val := by
  simp [alloc.vec.Vec.deref]

@[simp] theorem slice_iter_eq {T : Type _} (s : Slice T) : core.slice.Slice.iter s = ok ⟨s, 0⟩ := rfl

/-- `slice.iter().any(f)` for a closure `f` that is the predicate `p`. -/
theorem slice_iter_any_eq {T F : Type _} (inst : core.ops.function.FnMut F T Bool) (s : Slice T) (p : T → Bool)
    (st : F) (hcall : ∀ x ∈ s.val, inst.call_mut st x = ok (p x, st)) :
    ∃ it, core.slice.iter.Iter.Insts.CoreIterTraitsIteratorIteratorSharedAT.any inst ⟨s, 0⟩ st =
      ok (s.val.any p, it) := by
  obtain ⟨it, h⟩ := anyLoop_eq inst s p st s.val hcall 0
  exact ⟨it, by simpa [core.slice.iter.Iter.Insts.CoreIterTraitsIteratorIteratorSharedAT.any] using h⟩

end KcaAeneas
