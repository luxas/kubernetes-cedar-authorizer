import KcaAeneas.ConditionsMap
import CedarK8s.Spec.Authorizer

/-!
# `KcaAeneas.Authorizer`: `crates/core/src/authorizer.rs` = `CedarK8s/Spec/Authorizer.lean`

The Cedar calls of the Rust authorizer go through `cedar_adapter.rs`, which Aeneas does not translate
(it names `cedar-policy` items). Where an equivalence passes such a call, what the call returns is a
**named hypothesis** relating it to the Cedar spec function the Lean authorizer uses.
-/

namespace KcaAeneas

open Aeneas Aeneas.Std Result kca_core

def toEffect : cedar_adapter.Effect → Cedar.Spec.Effect
  | .Permit => .permit
  | .Forbid => .forbid

/-- **Named hypothesis (Cedar boundary)** about `Policies::outcomes` (`cedar_adapter.rs`): the list it
returns has, for each policy in order, its effect and `CedarK8s.policyOutcome` of the policy on the
request and entities: Cedar's evaluation of the policy, read as true, false or an error. -/
def OutcomesOfPolicies (outcomes : List (cedar_adapter.Effect × decision.BooleanOrError))
    (policies : List Cedar.Spec.Policy) (req : Cedar.Spec.Request) (es : Cedar.Spec.Entities) : Prop :=
  outcomes.map (fun o => (toEffect o.1, toBooleanOrError o.2)) =
    policies.map (fun p => (p.effect, CedarK8s.policyOutcome p req es))

/-- **`full_decision` is `fullDecision`**: Deny if a `forbid` is satisfied or errors, else Allow if a
`permit` is satisfied, else NoOpinion, given that the outcomes are those of the policies. -/
theorem fullDecision_eq (outcomes : Slice (cedar_adapter.Effect × decision.BooleanOrError))
    (policies : List Cedar.Spec.Policy) (req : Cedar.Spec.Request) (es : Cedar.Spec.Entities)
    (houtcomes : OutcomesOfPolicies outcomes.val policies req es) :
    toDecision <$> authorizer.full_decision outcomes = ok (CedarK8s.fullDecision policies req es) := by
  let denies : cedar_adapter.Effect × decision.BooleanOrError → Bool := fun o =>
    toEffect o.1 == .forbid && ((toBooleanOrError o.2).isTrue || (toBooleanOrError o.2).isError)
  let allows : cedar_adapter.Effect × decision.BooleanOrError → Bool := fun o =>
    toEffect o.1 == .permit && (toBooleanOrError o.2).isTrue
  have hdenies : ∀ o, authorizer.full_decision.closure.Insts.CoreOpsFunctionFnMutTupleShared1PairEffectBooleanOrErrorBool.call_mut
      () o = ok (denies o, ()) := by
    rintro ⟨e, b⟩
    cases e <;> cases b <;>
      simp [authorizer.full_decision.closure.Insts.CoreOpsFunctionFnMutTupleShared1PairEffectBooleanOrErrorBool.call_mut,
        cedar_adapter.Effect.Insts.CoreCmpPartialEqEffect.eq, decision.BooleanOrError.is_true,
        decision.BooleanOrError.is_error, denies, toEffect, toBooleanOrError, Std.Discriminant.read_discriminant, cedar_adapter.Effect.read_discriminant, K8sAuthz.BooleanOrError.isTrue, K8sAuthz.BooleanOrError.isError]
  have hallows : ∀ o, authorizer.full_decision.closure_1.Insts.CoreOpsFunctionFnMutTupleShared1PairEffectBooleanOrErrorBool.call_mut
      () o = ok (allows o, ()) := by
    rintro ⟨e, b⟩
    cases e <;> cases b <;>
      simp [authorizer.full_decision.closure_1.Insts.CoreOpsFunctionFnMutTupleShared1PairEffectBooleanOrErrorBool.call_mut,
        cedar_adapter.Effect.Insts.CoreCmpPartialEqEffect.eq, decision.BooleanOrError.is_true,
        allows, toEffect, toBooleanOrError, Std.Discriminant.read_discriminant, cedar_adapter.Effect.read_discriminant, K8sAuthz.BooleanOrError.isTrue, K8sAuthz.BooleanOrError.isError]
  obtain ⟨_, hd⟩ := slice_iter_any_eq
    authorizer.full_decision.closure.Insts.CoreOpsFunctionFnMutTupleShared1PairEffectBooleanOrErrorBool
    outcomes denies () (fun o _ => hdenies o)
  obtain ⟨_, ha⟩ := slice_iter_any_eq
    authorizer.full_decision.closure_1.Insts.CoreOpsFunctionFnMutTupleShared1PairEffectBooleanOrErrorBool
    outcomes allows () (fun o _ => hallows o)
  -- the two predicates read through the correspondence are the spec's, on the policies
  have hD : outcomes.val.any denies = policies.any (fun p => p.effect == .forbid &&
      ((CedarK8s.policyOutcome p req es).isTrue || (CedarK8s.policyOutcome p req es).isError)) := by
    have := congrArg (List.any · (fun o => o.1 == Cedar.Spec.Effect.forbid && (o.2.isTrue || o.2.isError))) houtcomes
    simpa [List.any_map, Function.comp_def, denies] using this
  have hA : outcomes.val.any allows = policies.any (fun p => p.effect == .permit &&
      (CedarK8s.policyOutcome p req es).isTrue) := by
    have := congrArg (List.any · (fun o => o.1 == Cedar.Spec.Effect.permit && o.2.isTrue)) houtcomes
    simpa [List.any_map, Function.comp_def, allows] using this
  simp only [authorizer.full_decision, slice_iter_eq, Std.bind_ok, hd, ha, CedarK8s.fullDecision]
  rw [← hD, ← hA]
  generalize outcomes.val.any denies = D
  generalize outcomes.val.any allows = A
  cases D <;> cases A <;> simp [toDecision]

end KcaAeneas
