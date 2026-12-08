import Heap

/-!
# The methods of `ConditionsAwareDecision` on a `ConditionsMap` decision, up to a bound

`CoreEq.lean` covers these methods on unconditional decisions. Here the receiver is the mirror
decision `.conditionsMap m`, represented as the Go struct with tag 13 around the heap layout of
`m` (`Heap.lean`: `goMapCAD`, `encMap`), for every `m` with at most 2 conditions per effect. The
limits at the top of `Repr.lean` and `MapEq.lean` apply. This file has the variant predicates;
`MapCadAccEq.lean` the accessors and possible outcomes; `MapCadSplitEq.lean` the splitters.

The representation is of the struct as the Go constructor is written to leave it: tag 13, empty
reason, nil error, slices cloned from the arguments. That the constructor
`ConditionsAwareDecisionConditionsMap` builds exactly this struct, with these slice shapes, is
ASSUMED here and not proved: the constructor validates IDs with regular expressions and is
outside this slice. For unconditional decisions the corresponding link is proved (`deny_eq`,
`allow_eq`, `noOpinion_eq` in `CoreEq.lean`). The accessor theorems below therefore say what the
methods do on this struct, not that Go ever holds this struct.

Two methods differ from the mirror on a conditional decision, in text only; see `MapCadSplitEq.lean`.
-/

open GoLean GoLean.GoCore GoLean.GoCore.Machine

namespace Poc.Core

/-! ## Variant predicates -/

theorem mapIsAllow_eq (m : authorizer.ConditionsMap) (h : Small 2 m) :
    values (onMap m "IsAllow") = some [encBool (mapDec m).IsAllow] := by
  small_map m h

theorem mapIsNoOpinion_eq (m : authorizer.ConditionsMap) (h : Small 2 m) :
    values (onMap m "IsNoOpinion") = some [encBool (mapDec m).IsNoOpinion] := by
  small_map m h

theorem mapIsDeny_eq (m : authorizer.ConditionsMap) (h : Small 2 m) :
    values (onMap m "IsDeny") = some [encBool (mapDec m).IsDeny] := by
  small_map m h

theorem mapIsConditionsMap_eq (m : authorizer.ConditionsMap) (h : Small 2 m) :
    values (onMap m "IsConditionsMap") = some [encBool (mapDec m).IsConditionsMap] := by
  small_map m h

theorem mapIsUnion_eq (m : authorizer.ConditionsMap) (h : Small 2 m) :
    values (onMap m "IsUnion") = some [encBool (mapDec m).IsUnion] := by
  small_map m h

theorem mapIsUnconditional_eq (m : authorizer.ConditionsMap) (h : Small 2 m) :
    values (onMap m "IsUnconditional") = some [encBool (mapDec m).IsUnconditional] := by
  small_map m h

end Poc.Core
