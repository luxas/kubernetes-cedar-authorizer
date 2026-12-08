import FromParts

/-!
# Sample run for the three-way comparison (real Go / golean interpreter / Lean model)

Prints, for a grid of inputs, one line per input:

* `I <line>`: the driver `Observe` (drivers/fromparts/fromparts.go), which calls the real
  `ConditionsAwareDecisionFromParts`, run by golean's interpreter on the lowered program;
* `M <line>`: the same observation computed from the Lean model (only for the three decisions
  the model has).

`run.sh` runs the same driver with real Go (`drivers/fromparts/main.go.txt`) and compares the
three outputs as text. This is a test on samples; the statement for all inputs is
`Poc.FromParts.go_eq_lean`.
-/

open GoLean GoLean.GoCore Poc.FromParts

namespace Poc.FromPartsDiff

def decisions : List Int := [-1, 0, 1, 2, 3, 7]
def reasons : List String := ["", "allowed by RBAC", "naïve reason ✓"]
def errs : List (Option String) := [none, some "boom", some ""]

def showB (b : Bool) : String := if b then "true" else "false"

def fromGo (s : GoString) : String := (String.fromUTF8? ⟨s.bytes⟩).getD "<invalid utf-8>"

def line (d : Int) (r : String) (e : Option String) (kind : Int) (reason : String) (errNil : Bool)
    (errText : String) : String :=
  s!"{d}|{r}|{showB e.isSome}|{e.getD ""} => {kind}|{reason}|{showB errNil}|{errText}"

/-- The driver run by golean's interpreter. -/
def interp (d : Int) (r : String) (e : Option String) : String :=
  match Machine.runProgramPoolOutM fuel prog "Observe"
      #[.int d, encString r, .bool e.isSome, encString (e.getD "")] with
  | .ok ro =>
    match ro.values.toList with
    | [.int kind _, .string reason, .bool errNil, .string errText] =>
      line d r e kind (fromGo reason) errNil (fromGo errText)
    | _ => s!"{d}|{r}: unexpected readout"
  | .error (stop, _) => s!"{d}|{r}: {repr stop}"

/-- The same observation from the Lean model. -/
def model (di : Int) (d : authorizer.Decision) (r : String) (e : Option String) : String :=
  let c := authorizer.ConditionsAwareDecisionFromParts d r e
  let kind : Int :=
    if c.IsAllow then 1 else if c.IsNoOpinion then 2 else if c.IsDeny then 3
    else if c.IsConditionsMap then 4 else 5
  line di r e kind c.Reason c.Error.isNone (c.Error.getD "")

def modelDecision : Int → Option authorizer.Decision
  | 0 => some .Deny
  | 1 => some .Allow
  | 2 => some .NoOpinion
  | _ => none

def main : IO Unit := do
  for d in decisions do
    for r in reasons do
      for e in errs do
        IO.println s!"I {interp d r e}"
        if let some md := modelDecision d then
          IO.println s!"M {model d md r e}"

#eval main

end Poc.FromPartsDiff
