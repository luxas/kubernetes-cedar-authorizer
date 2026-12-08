import Heap
import K8sAuthz.Spec.ConditionsAwareDecision

/-!
# How values of the spec `K8sAuthz.Spec` are represented in Go

The spec (`lean/K8sAuthz/Spec/`, branch `2-lean-interface`) is copied unchanged into the proof
package. It does not model reason and error text, so a spec decision `.unconditional d` is
represented by EVERY Go struct with the tag of `d`, whatever its reason and error; the theorems of
`SpecEq.lean` quantify over both. A spec `ConditionsMap` is laid out in the heap through the
mirror's record of the same four strings per condition (`specMap`, then `encMap` of `Heap.lean`);
the spec's `Condition.evaluate` is not represented.

Hand-written and trusted, like `Repr.lean` and `Heap.lean`.
-/

open GoLean GoLean.GoCore GoLean.GoCore.Machine

namespace Poc.Core

/-! ## Representation of spec values -/

/-- A spec `Decision` as the Go `int` (interfaces.go: `DecisionDeny = iota`, Allow, NoOpinion). -/
def encSpecDecision : K8sAuthz.Decision → GoValue
  | .deny => .int 0
  | .allow => .int 1
  | .noOpinion => .int 2

/-- The Go tag of an unconditional decision (conditions.go:31-48). -/
def specTag : K8sAuthz.Decision → Int
  | .deny => 0
  | .allow => 11
  | .noOpinion => 12

/-- The Go struct that represents a spec decision, given a reason and an error (which the spec
does not model). Only unconditional decisions are represented here. -/
def encSpecCAD {D : Type} (x : K8sAuthz.ConditionsAwareDecision D) (reason : String) (err : Option String) :
    Option GoValue :=
  match x with
  | .unconditional d => some (goCAD (specTag d) reason err)
  | .conditionsMap _ => none
  | .union _ => none

/-- The mirror's set of decisions as the spec's. Both are three booleans. -/
def toSpecSet (s : authorizer.DecisionSet) : K8sAuthz.DecisionSet := ⟨s.allow, s.deny, s.noOpinion⟩

/-- Read a Go `sets.Set[Decision]` from the heap as the spec's `DecisionSet` (see `readSet`). -/
def readSpecSet (s : Store) (v : GoValue) : Option K8sAuthz.DecisionSet := (readSet s v).map toSpecSet

/-- The Go tag of a spec `ConditionEvaluationResult` (evaluate.go: `…Unevaluatable = iota`, True,
False, Error). -/
def specResultTag : K8sAuthz.ConditionEvaluationResult → Int
  | .unevaluatable => 0
  | .true => 1
  | .false => 2
  | .error => 3

/-- The Go struct that represents a spec evaluation result. The spec's `error` carries no message;
`message` is the text of the Go error in that case and is ignored otherwise. -/
def encSpecResult (r : K8sAuthz.ConditionEvaluationResult) (message : String) : GoValue :=
  match r with
  | .error => encCER.cer 3 (some message)
  | .unevaluatable => encCER.cer 0 none
  | .true => encCER.cer 1 none
  | .false => encCER.cer 2 none

/-- Split a spec decision. For an unconditional one the hypothesis determines the Go value; split
on the decision and on error present or absent and let the kernel evaluate. -/
macro "spec_uncond " x:ident err:ident h:ident : tactic => `(tactic|
  (cases $x:ident with
   | unconditional d => cases $h:ident; cases d <;> cases $err:ident <;> kernel_rfl
   | conditionsMap m => cases $h:ident
   | union l => cases $h:ident))

abbrev SpecCAD (D : Type) := K8sAuthz.ConditionsAwareDecision D

/-! ## Maps -/

/-- A spec condition as the mirror's record of its four strings; `evaluate` is dropped. -/
def specCondition {D : Type} (c : K8sAuthz.Condition D) : authorizer.Condition :=
  { ID := c.id, CondType := c.type, Condition := c.condition, Description := c.description }

/-- A spec map as the mirror's record, for the heap layout `encMap`. -/
def specMap {D : Type} (m : K8sAuthz.ConditionsMap D) : authorizer.ConditionsMap :=
  ⟨m.denyConditions.map specCondition, m.noOpinionConditions.map specCondition,
   m.allowConditions.map specCondition⟩

/-- At most `k` conditions per effect. -/
def SpecSmall {D : Type} (k : Nat) (m : K8sAuthz.ConditionsMap D) : Prop :=
  m.denyConditions.length ≤ k ∧ m.noOpinionConditions.length ≤ k ∧ m.allowConditions.length ≤ k

/-- The spec decision `.conditionsMap m`. -/
abbrev specMapDec {D : Type} (m : K8sAuthz.ConditionsMap D) : K8sAuthz.ConditionsAwareDecision D :=
  .conditionsMap m

/-- Call a method of `ConditionsMap` on the heap layout of a spec map. -/
def onSpecMapValue {D : Type} (m : K8sAuthz.ConditionsMap D) (name : String) :
    Except (Stop × GoString) (Readout × Store) :=
  callHeap heapBase (encMap heapBase (specMap m)).1 (method "ConditionsMap" name) #[(encMap heapBase (specMap m)).2]

end Poc.Core
