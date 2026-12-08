import Repr

/-!
# Sample run for the three-way comparison of the core types (real Go / golean / Lean mirror)

The theorems of `CoreEq.lean` are about the lowered program. This file is the link to real Go,
on samples: it runs the driver `Observe` and `ObserveEval` (drivers/core/core.go), which call
the Kubernetes functions and read the results back through their methods, in golean's
interpreter (`I` lines), and computes the same observations from the mirror (`M` lines).
`run.sh` runs the same driver with real Go (drivers/core/main.go.txt) and compares the three
outputs as text.
-/

open GoLean GoLean.GoCore GoLean.GoCore.Machine Poc.Core

namespace Poc.CoreDiff

def reasons : List String := ["", "allowed by RBAC", "naïve reason ✓"]
def errs : List (Option String) := [none, some "boom", some ""]

def showB (b : Bool) : String := if b then "true" else "false"
def fromGo (s : GoString) : String := (String.fromUTF8? ⟨s.bytes⟩).getD "<invalid utf-8>"
def digits (bs : List Bool) : Nat := bs.foldl (fun n b => n * 10 + (if b then 1 else 0)) 0

def head (ctor d : Int) (r : String) (e : Option String) : String :=
  s!"{ctor}|{d}|{r}|{showB e.isSome}|{e.getD ""}"

/-- One value of a readout as text. -/
def cell : GoValue → String
  | .int v _ => toString v
  | .bool b => showB b
  | .string s => fromGo s
  | v => toString (repr v)

/-- `Observe` in the interpreter. -/
def interp (ctor d : Int) (r : String) (e : Option String) : String :=
  match runProgramPoolOutM fuel prog "Observe"
      #[.int ctor, .int d, encString r, .bool e.isSome, encString (e.getD "")] with
  | .ok ro => s!"{head ctor d r e} => {"|".intercalate (ro.values.toList.map cell)}"
  | .error (stop, _) => s!"{head ctor d r e} => {repr stop}"

def decNum : authorizer.Decision → Nat
  | .Deny => 0 | .Allow => 1 | .NoOpinion => 2

/-- The same observations from the mirror. -/
def model (ctor d : Int) (c : authorizer.ConditionsAwareDecision) (r : String) (e : Option String) : String :=
  let flags := digits [c.IsAllow, c.IsNoOpinion, c.IsDeny, c.IsConditionsMap, c.IsUnion, c.IsUnconditional,
    c.ContainsUnconditionalAllowOrDeny]
  let pd := c.PossibleDecisions
  let mask := (if pd.Has .Deny then 1 else 0) + (if pd.Has .Allow then 2 else 0) + (if pd.Has .NoOpinion then 4 else 0)
  let pe := c.UnconditionalPartsOrError
  let pf := c.UnconditionalPartsOrFailClosed
  let outs : List String :=
    [toString flags, c.Reason, showB c.Error.isNone, c.Error.getD "",
     toString (mask * 10 + pd.Len), toString (decNum c.FailureDecision), c.FailureDecision.String,
     toString (decNum pe.1), pe.2.1, showB pe.2.2.isNone,
     toString (decNum pf.1), pf.2.1, showB pf.2.2.isNone,
     toString c.ConditionsMap.Length]
  s!"{head ctor d r e} => {"|".intercalate outs}"

def modelDecision : Int → Option authorizer.Decision
  | 0 => some .Deny | 1 => some .Allow | 2 => some .NoOpinion | _ => none

def evalHead (ctor : Int) (b : Bool) (e : Option String) : String :=
  s!"eval {ctor}|{showB b}|{showB e.isSome}|{e.getD ""}"

def interpEval (ctor : Int) (b : Bool) (e : Option String) : String :=
  match runProgramPoolOutM fuel prog "ObserveEval"
      #[.int ctor, .bool b, .bool e.isSome, encString (e.getD "")] with
  | .ok ro => s!"{evalHead ctor b e} => {"|".intercalate (ro.values.toList.map cell)}"
  | .error (stop, _) => s!"{evalHead ctor b e} => {repr stop}"

def modelEval (ctor : Int) (b : Bool) (e : Option String) (r : authorizer.ConditionEvaluationResult) : String :=
  let flags := digits [r.IsTrue, r.IsFalse, r.IsError, r.IsUnevaluatable]
  let err : Option String := match r with | .error m => some m | _ => none
  s!"{evalHead ctor b e} => {flags}|{showB err.isNone}|{err.getD ""}"

def main : IO Unit := do
  for r in reasons do
    for e in errs do
      IO.println s!"I {interp 0 0 r e}"
      IO.println s!"M {model 0 0 (authorizer.ConditionsAwareDecisionDeny r e) r e}"
      IO.println s!"I {interp 1 0 r e}"
      IO.println s!"M {model 1 0 (authorizer.ConditionsAwareDecisionAllow r e) r e}"
      IO.println s!"I {interp 2 0 r e}"
      IO.println s!"M {model 2 0 (authorizer.ConditionsAwareDecisionNoOpinion r e) r e}"
      for d in [0, 1, 2, 7] do
        IO.println s!"I {interp 3 d r e}"
        if let some md := modelDecision d then
          IO.println s!"M {model 3 d (authorizer.ConditionsAwareDecisionFromParts md r e) r e}"
  for b in [true, false] do
    IO.println s!"I {interpEval 0 b none}"
    IO.println s!"M {modelEval 0 b none (authorizer.ConditionEvaluationResult.Boolean b)}"
  for e in errs do
    IO.println s!"I {interpEval 1 false e}"
    IO.println s!"M {modelEval 1 false e (authorizer.ConditionEvaluationResult.Error' e)}"
  IO.println s!"I {interpEval 2 false none}"
  IO.println s!"M {modelEval 2 false none authorizer.ConditionEvaluationResult.Unevaluatable}"

#eval main

end Poc.CoreDiff
