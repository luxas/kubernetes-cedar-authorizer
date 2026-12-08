import Heap

/-!
# `ConditionsMap` (conditionsmap.go): lowered Go = Lean mirror, up to a bound

The three methods of `ConditionsMap` that the mirror models and that only look at how many
conditions there are: `Length`, `PossibleDecisions`, `FailureDecision`.

Each theorem says: for every mirror `ConditionsMap` with at most 2 conditions per effect, and
for every ID, type, condition text and description of those conditions, running the lowered Go
method on the heap layout of that map (`Heap.lean`, `encMap`) returns the representation of what
the mirror's function returns. A condition is laid out as a `GenericCondition` value with no
`EvaluateFunc`; a pointer to one, another type that implements `Condition`, or a
`GenericCondition` with an `EvaluateFunc` is not covered.

The bound is on the number of conditions only. It is there because the kernel evaluates the
interpreter, and an unknown slice length stops the evaluation. Within the bound all 27
combinations of lengths are checked, each with the conditions left as variables. These Go bodies
never read a condition (they call `len` on the three slices), so the bound is the only limit.

The limits at the top of `Repr.lean` apply. In addition, a list is represented by a slice at
offset 0 of its own backing array, with length equal to capacity, or by the nil slice when empty.
An empty slice that is not nil, a slice into the middle of an array, and slices that share a
backing array are other Go values for the same lists and are not covered.

The theorems hold for every such map, including maps the Go constructor never builds (no
conditions at all, or only NoOpinion conditions).
-/

open GoLean GoLean.GoCore GoLean.GoCore.Machine

namespace Poc.Core

theorem genericCondition_is_GenericCondition :
    (prog.typeDefs[genericConditionIdx]?).map (·.1)
      = some ⟨"k8s_io/apiserver/pkg/authorization/authorizer.GenericCondition"⟩ := by
  kernel_rfl

/-- `ConditionsMap.Length` (conditionsmap.go:59-61). -/
theorem mapLength_eq (m : authorizer.ConditionsMap) (h : Small 2 m) :
    values (callHeap heapBase (encMap heapBase m).1 (method "ConditionsMap" "Length") #[(encMap heapBase m).2])
      = some [.int m.Length] := by
  small_map m h

/-- `ConditionsMap.PossibleDecisions` (conditionsmap.go:103-112). The result is a Go set in the
heap, read back with `readSet`. -/
theorem mapPossibleDecisions_eq (m : authorizer.ConditionsMap) (h : Small 2 m) :
    (resultStore (callHeap heapBase (encMap heapBase m).1 (method "ConditionsMap" "PossibleDecisions")
        #[(encMap heapBase m).2])).bind (fun p => readSet p.2 p.1)
      = some m.PossibleDecisions := by
  small_map m h

/-- `ConditionsMap.FailureDecision` (conditionsmap.go:50-56). -/
theorem mapFailureDecision_eq (m : authorizer.ConditionsMap) (h : Small 2 m) :
    values (callHeap heapBase (encMap heapBase m).1 (method "ConditionsMap" "FailureDecision")
        #[(encMap heapBase m).2])
      = some [encDecision m.FailureDecision] := by
  small_map m h

end Poc.Core
