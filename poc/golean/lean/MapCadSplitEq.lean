import Heap

/-!
# `ConditionsAwareDecision` on a `ConditionsMap` decision: the splitters

Third part of `MapCadEq.lean`; its header states what is assumed about the representation.
-/

open GoLean GoLean.GoCore GoLean.GoCore.Machine

namespace Poc.Core

/-! ## Splitters on a conditional decision: equal in the decision, different in text

`UnconditionalPartsOrError` (conditions.go:162-176) returns the failure decision, the reason
"failed closed" and an error. The mirror returns the same decision and reason. The ERROR TEXT
differs: Go says "tried to return an unexpected conditional decision during unconditional
authorization", the mirror "conditional decision cannot be split into unconditional parts". The
theorem covers the decision, the reason, and that the error is not nil.

`UnconditionalPartsOrFailClosed` (conditions.go:181-198) returns the failure decision, a reason
and a nil error. The REASON TEXT differs: Go's names the possible outcomes, the mirror's does
not. The theorem for the decision and the nil error is `mapUnconditionalPartsOrFailClosed_eq` in
`MapCadFailClosedEq.lean` (bound 1). Here the two texts are stated side by side for the map with
one deny condition. -/

-- 27 kernel evaluations in one declaration: more than the default budget
set_option maxHeartbeats 4000000 in
theorem mapUnconditionalPartsOrError_eq (m : authorizer.ConditionsMap) (h : Small 2 m) :
    (values (onMap m "UnconditionalPartsOrError")).map (fun vs => (vs.take 2, (vs.drop 2).map isNil))
      = some ([encDecision (mapDec m).UnconditionalPartsOrError.1,
               encString (mapDec m).UnconditionalPartsOrError.2.1],
              [(mapDec m).UnconditionalPartsOrError.2.2.isNone]) := by
  small_map m h

set_option maxHeartbeats 0 in
/-- What Go returns for a map with one deny condition. -/
theorem failClosed_text_go (c : authorizer.Condition) :
    values (onMap ⟨[c], [], []⟩ "UnconditionalPartsOrFailClosed")
      = some [encDecision authorizer.Decision.Deny,
              encString "failed closed from conditional decision (with possible outcomes [Deny NoOpinion]) to Deny during unconditional authorization",
              .nil] := by
  kernel_rfl

/-- What the mirror returns for the same map. -/
theorem failClosed_text_mirror (c : authorizer.Condition) :
    (mapDec ⟨[c], [], []⟩).UnconditionalPartsOrFailClosed
      = (authorizer.Decision.Deny,
         "failed closed from conditional decision to Deny during unconditional authorization", none) := by
  kernel_rfl

end Poc.Core
