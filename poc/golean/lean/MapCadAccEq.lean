import Heap

/-!
# `ConditionsAwareDecision` on a `ConditionsMap` decision: accessors and possible outcomes

Second part of `MapCadEq.lean`; its header states what is assumed about the representation.
-/

open GoLean GoLean.GoCore GoLean.GoCore.Machine

namespace Poc.Core

/-! ## Accessors -/

theorem mapReason_eq (m : authorizer.ConditionsMap) (h : Small 2 m) :
    values (onMap m "Reason") = some [encString (mapDec m).Reason] := by
  small_map m h

theorem mapError_eq (m : authorizer.ConditionsMap) (h : Small 2 m) :
    values (onMap m "Error") = some [encErr (mapDec m).Error] := by
  small_map m h

/-- `ConditionsMap()` returns the map struct, pointing at the same heap cells. -/
theorem mapConditionsMap_eq (m : authorizer.ConditionsMap) (h : Small 2 m) :
    values (onMap m "ConditionsMap") = some [(encMap heapBase (mapDec m).ConditionsMap).2] := by
  small_map m h

/-! ## Possible outcomes -/

theorem mapContainsUnconditionalAllowOrDeny_eq (m : authorizer.ConditionsMap) (h : Small 2 m) :
    values (onMap m "ContainsUnconditionalAllowOrDeny")
      = some [encBool (mapDec m).ContainsUnconditionalAllowOrDeny] := by
  small_map m h

theorem mapCadPossibleDecisions_eq (m : authorizer.ConditionsMap) (h : Small 2 m) :
    (resultStore (onMap m "PossibleDecisions")).bind (fun p => readSet p.2 p.1)
      = some (mapDec m).PossibleDecisions := by
  small_map m h

theorem mapCadFailureDecision_eq (m : authorizer.ConditionsMap) (h : Small 2 m) :
    values (onMap m "FailureDecision") = some [encDecision (mapDec m).FailureDecision] := by
  small_map m h

end Poc.Core
