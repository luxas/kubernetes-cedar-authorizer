import K8sAuthz.Spec.Union
open K8sAuthz

/-- Under mutation 5 (`buildUnion` without the name check) the counterexample
`Examples.union_needs_valid_names` is false: with an empty member name the builder no longer fails
closed, so `authorize` and the folded-down decision agree. -/
abbrev boolWorld : World := ⟨Option Bool, Bool, fun a d => a = none ∨ a = some d⟩
def constantAuthorizer (authorize : Decision) (decision : ConditionsAwareDecision Bool) : Authorizer boolWorld where
  authorize _ := authorize
  conditionsAwareAuthorize _ := decision
  evaluateConditions x _ := x.failureDecision
  interpretation _ := none

theorem valid_names_counterexample_false :
    ¬ ((union [⟨"", constantAuthorizer .allow (.unconditional .allow)⟩,
            ⟨"b", constantAuthorizer .noOpinion (.unconditional .noOpinion)⟩]).authorize none ≠
      ((union [⟨"", constantAuthorizer .allow (.unconditional .allow)⟩,
               ⟨"b", constantAuthorizer .noOpinion (.unconditional .noOpinion)⟩]).conditionsAwareAuthorize
        none).foldDown) := by
  decide
#print axioms valid_names_counterexample_false
