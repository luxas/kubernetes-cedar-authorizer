import K8sAuthz.Spec.Union
open K8sAuthz

/-- Under mutation 4 (`evaluateChild` without `guard`) the statement `UnionEvaluateConditionsClamped`
is false: a member that answers Allow to everything gets an Allow out of a child that can only deny. -/
def unitWorld : World := ⟨Unit, Unit, fun _ _ => True⟩
def allowAll : Authorizer unitWorld :=
  ⟨fun _ => .allow, fun _ => .unconditional .allow, fun _ _ => .allow, fun _ => none⟩
def denyOnly : ConditionsAwareDecision Unit := .conditionsMap ⟨[{ id := "example.com/deny" }], [], []⟩

theorem clamp_statement_false : ¬ UnionEvaluateConditionsClamped := by
  intro h
  have h' := @h unitWorld [⟨"a", allowAll⟩] () [("a", denyOnly)] (by
    intro c hc
    simp only [List.mem_cons, List.mem_nil_iff, or_false] at hc
    subst hc
    decide)
  revert h'
  decide
#print axioms clamp_statement_false
