import SpecRepr
import MapEq
import MapCadEq
import MapCadAccEq
import MapCadSplitEq
import MapCadFailClosedEq

/-!
# The lowered `authorizer` core against the spec `K8sAuthz.Spec` (`ConditionsMap`, up to a bound)

The Lean side is the spec of `lean/K8sAuthz/Spec/ConditionsMap.lean` and
`ConditionsAwareDecision.lean`. Each theorem holds for every spec `ConditionsMap` with at most 2
conditions per effect (at most 1 for `specMapCadFoldDown_failClosed_eq`), for every `ConditionsData`
type and every ID, type, condition text and description of the conditions.

How they are proved. No new kernel evaluation of the Go code: each theorem follows from the
theorem about the same Go function against the mirror (`MapEq.lean`, `MapCad*.lean`) and a lemma
that the mirror's function and the spec's function agree on the map (`…_agree`). Those lemmas hold
for every map, without a bound; the bound comes from the Go side only.

Representation: `SpecRepr.lean`. The spec's `Condition.evaluate` (a function the condition may
carry) is NOT represented: the Go struct gets no `EvaluateFunc`. None of the Go methods below
calls it. The limits of `Repr.lean`, `MapEq.lean` (slice shapes) and `MapCadEq.lean` (the struct
of a map decision is assumed to be what the constructor builds) apply. Nothing here is about the
spec's `wellFormed` and `ofConditionsMap`, which describe the constructor.

| Go | spec |
|---|---|
| `ConditionsMap.PossibleDecisions` | `ConditionsMap.possibleDecisions` |
| `ConditionsMap.FailureDecision` | `ConditionsMap.failureDecision` |
| `IsUnconditional`, `PossibleDecisions`, `ContainsUnconditionalAllowOrDeny`, `FailureDecision` on a map decision | the same on `.conditionsMap m` |
| `UnconditionalPartsOrError` on a map decision: first result only | `foldDown` |
| `UnconditionalPartsOrFailClosed` on a map decision: first result only, bound 1 | `foldDown` |

The reason and the error the two splitters also return have no counterpart in the spec; what holds
for them is in the mirror theorems (`MapCadSplitEq.lean`, `MapCadFailClosedEq.lean`).
-/

open GoLean GoLean.GoCore GoLean.GoCore.Machine

namespace Poc.Core

variable {D : Type}

/-! ## Mirror and spec agree on a map (no bound) -/

theorem small_specMap {k : Nat} {m : K8sAuthz.ConditionsMap D} (h : SpecSmall k m) : Small k (specMap m) := by
  obtain ⟨hd, hn, hw⟩ := h
  exact ⟨by simpa [specMap] using hd, by simpa [specMap] using hn, by simpa [specMap] using hw⟩

theorem specMap_possibleDecisions_agree (m : K8sAuthz.ConditionsMap D) :
    toSpecSet (specMap m).PossibleDecisions = m.possibleDecisions := by
  obtain ⟨ds, ns, ws⟩ := m
  cases ds <;> cases ws <;> kernel_rfl

theorem specMap_failureDecision_agree (m : K8sAuthz.ConditionsMap D) :
    encDecision (specMap m).FailureDecision = encSpecDecision m.failureDecision := by
  obtain ⟨ds, ns, ws⟩ := m
  cases ds <;> cases ws <;> kernel_rfl

theorem specMapDec_isUnconditional_agree (m : K8sAuthz.ConditionsMap D) :
    (mapDec (specMap m)).IsUnconditional = (specMapDec m).isUnconditional := by
  kernel_rfl

theorem specMapDec_containsUnconditionalAllowOrDeny_agree (m : K8sAuthz.ConditionsMap D) :
    (mapDec (specMap m)).ContainsUnconditionalAllowOrDeny = (specMapDec m).containsUnconditionalAllowOrDeny := by
  kernel_rfl

theorem specMapDec_possibleDecisions_agree (m : K8sAuthz.ConditionsMap D) :
    toSpecSet (mapDec (specMap m)).PossibleDecisions = (specMapDec m).possibleDecisions := by
  obtain ⟨ds, ns, ws⟩ := m
  cases ds <;> cases ws <;> kernel_rfl

theorem specMapDec_failureDecision_agree (m : K8sAuthz.ConditionsMap D) :
    encDecision (mapDec (specMap m)).FailureDecision = encSpecDecision (specMapDec m).failureDecision := by
  obtain ⟨ds, ns, ws⟩ := m
  cases ds <;> cases ws <;> kernel_rfl

/-- The decision both mirror splitters return on a map decision is the spec's `foldDown`. -/
theorem specMapDec_foldDown_agree (m : K8sAuthz.ConditionsMap D) :
    encDecision (mapDec (specMap m)).UnconditionalPartsOrError.1 = encSpecDecision (specMapDec m).foldDown
    ∧ encDecision (mapDec (specMap m)).UnconditionalPartsOrFailClosed.1 = encSpecDecision (specMapDec m).foldDown := by
  obtain ⟨ds, ns, ws⟩ := m
  cases ds <;> cases ws <;> exact ⟨by kernel_rfl, by kernel_rfl⟩

/-! ## From a read-back as the mirror's set to a read-back as the spec's set -/

theorem bind_readSpecSet {o : Option (GoValue × Store)} {s : authorizer.DecisionSet}
    (h : o.bind (fun p => readSet p.2 p.1) = some s) :
    o.bind (fun p => readSpecSet p.2 p.1) = some (toSpecSet s) := by
  cases o with
  | none => simp at h
  | some p =>
    simp only [Option.bind_some] at h
    simp [readSpecSet, h]

theorem take_one_of_take_two {vs : List GoValue} {a b : GoValue} (h : vs.take 2 = [a, b]) :
    vs.take 1 = [a] := by
  match vs, h with
  | x :: y :: rest, h => simp at h; simp [h.1]

/-! ## `ConditionsMap` -/

theorem specMapPossibleDecisions_eq (m : K8sAuthz.ConditionsMap D) (h : SpecSmall 2 m) :
    (resultStore (onSpecMapValue m "PossibleDecisions")).bind (fun p => readSpecSet p.2 p.1)
      = some m.possibleDecisions := by
  rw [← specMap_possibleDecisions_agree]
  exact bind_readSpecSet (mapPossibleDecisions_eq (specMap m) (small_specMap h))

theorem specMapFailureDecision_eq (m : K8sAuthz.ConditionsMap D) (h : SpecSmall 2 m) :
    values (onSpecMapValue m "FailureDecision") = some [encSpecDecision m.failureDecision] := by
  rw [← specMap_failureDecision_agree]
  exact mapFailureDecision_eq (specMap m) (small_specMap h)

/-! ## `ConditionsAwareDecision` on a map decision -/

theorem specMapCadIsUnconditional_eq (m : K8sAuthz.ConditionsMap D) (h : SpecSmall 2 m) :
    values (onMap (specMap m) "IsUnconditional") = some [encBool (specMapDec m).isUnconditional] := by
  rw [← specMapDec_isUnconditional_agree]
  exact mapIsUnconditional_eq (specMap m) (small_specMap h)

theorem specMapCadPossibleDecisions_eq (m : K8sAuthz.ConditionsMap D) (h : SpecSmall 2 m) :
    (resultStore (onMap (specMap m) "PossibleDecisions")).bind (fun p => readSpecSet p.2 p.1)
      = some (specMapDec m).possibleDecisions := by
  rw [← specMapDec_possibleDecisions_agree]
  exact bind_readSpecSet (mapCadPossibleDecisions_eq (specMap m) (small_specMap h))

theorem specMapCadContainsUnconditionalAllowOrDeny_eq (m : K8sAuthz.ConditionsMap D) (h : SpecSmall 2 m) :
    values (onMap (specMap m) "ContainsUnconditionalAllowOrDeny")
      = some [encBool (specMapDec m).containsUnconditionalAllowOrDeny] := by
  rw [← specMapDec_containsUnconditionalAllowOrDeny_agree]
  exact mapContainsUnconditionalAllowOrDeny_eq (specMap m) (small_specMap h)

theorem specMapCadFailureDecision_eq (m : K8sAuthz.ConditionsMap D) (h : SpecSmall 2 m) :
    values (onMap (specMap m) "FailureDecision") = some [encSpecDecision (specMapDec m).failureDecision] := by
  rw [← specMapDec_failureDecision_agree]
  exact mapCadFailureDecision_eq (specMap m) (small_specMap h)

/-- `foldDown` of a map decision is the first result of `UnconditionalPartsOrError`. -/
theorem specMapCadFoldDown_orError_eq (m : K8sAuthz.ConditionsMap D) (h : SpecSmall 2 m) :
    (values (onMap (specMap m) "UnconditionalPartsOrError")).map (·.take 1)
      = some [encSpecDecision (specMapDec m).foldDown] := by
  have key := mapUnconditionalPartsOrError_eq (specMap m) (small_specMap h)
  rw [← (specMapDec_foldDown_agree m).1]
  generalize values (onMap (specMap m) "UnconditionalPartsOrError") = o at key ⊢
  cases o with
  | none => simp at key
  | some vs =>
    simp only [Option.map_some, Option.some.injEq, Prod.mk.injEq] at key ⊢
    exact take_one_of_take_two key.1

/-- `foldDown` of a map decision is the first result of `UnconditionalPartsOrFailClosed`, which is
what a caller that does not understand conditions uses. Bound 1, as for the mirror
(`MapCadFailClosedA.lean` says why). -/
theorem specMapCadFoldDown_failClosed_eq (m : K8sAuthz.ConditionsMap D) (h : SpecSmall 1 m) :
    (values (onMap (specMap m) "UnconditionalPartsOrFailClosed")).map (·.take 1)
      = some [encSpecDecision (specMapDec m).foldDown] := by
  have key : FailClosedAgrees (specMap m) := mapUnconditionalPartsOrFailClosed_eq (specMap m) (small_specMap h)
  rw [← (specMapDec_foldDown_agree m).2]
  unfold FailClosedAgrees at key
  generalize values (onMap (specMap m) "UnconditionalPartsOrFailClosed") = o at key ⊢
  cases o with
  | none => simp at key
  | some vs =>
    simp only [Option.map_some, Option.some.injEq, Prod.mk.injEq] at key ⊢
    exact key.1

end Poc.Core
