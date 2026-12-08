import Cedar.TPE
import Cedar.Thm.TPE
import K8sAuthz.Spec.Decision

/-!
# CedarK8s.Adapter

The ONLY file in this package that imports `Cedar.TPE` / `Cedar.Thm.TPE`. Everything else in
`CedarK8s` goes through the names defined here, so a change in the pinned Cedar API touches one
file. Rust counterpart: `crates/core/src/cedar_adapter.rs`.

It names the Cedar function that partially evaluates every policy (`residualPolicies`), the one Cedar
theorem the proofs rest on (`residualPolicies_equivalent`, which preserves the error outcome of every
policy), and what a residual evaluates to when Cedar's partial evaluation has already decided it.
-/

deriving instance DecidableEq for Cedar.TPE.ResidualPolicy

namespace CedarK8s.Adapter

/-- Cedar's partial evaluation of every policy (`TPE.isAuthorized` without the decision it derives, which
skips erroring policies and is not used). -/
abbrev residualPolicies := @Cedar.TPE.isAuthorized.evaluatePolicies

/-- Cedar's check that a concrete request and entities are valid for the schema and refine the partial ones. -/
abbrev isValidAndConsistent := @Cedar.TPE.isValidAndConsistent

/-- What a Cedar evaluation result means to Kubernetes: `true`, `false` (any other value) or an error. -/
def evaluationOutcome : Cedar.Spec.Result Cedar.Spec.Value → K8sAuthz.BooleanOrError
  | .ok (.prim (.bool true)) => .true
  | .ok _ => .false
  | .error _ => .error

/-- **Error preservation** (Cedar: `evaluatePolicies_residuals_equiv`, from
`partial_evaluate_policy_is_sound`): on a valid and consistent request, each residual evaluates to
the same value as its policy, or both fail (`Except.toOption`: true, false and error are each
preserved; only the error payload is not). -/
abbrev ResidualPoliciesEquivalent := @Cedar.Thm.ResidualPoliciesEquiv

theorem residualPolicies_equivalent
    {schema : Cedar.Validation.Schema} {policies : List Cedar.Spec.Policy}
    {residuals : List Cedar.TPE.ResidualPolicy}
    {req : Cedar.Spec.Request} {es : Cedar.Spec.Entities}
    {preq : Cedar.TPE.PartialRequest} {pes : Cedar.TPE.PartialEntities}
    (hv : isValidAndConsistent schema req es preq pes = .ok ())
    (h : residualPolicies schema policies preq pes = .ok residuals) :
    ResidualPoliciesEquivalent policies residuals req es :=
  Cedar.Thm.evaluatePolicies_residuals_equiv hv h

theorem evaluationOutcome_congr {r r' : Cedar.Spec.Result Cedar.Spec.Value}
    (h : r.toOption = r'.toOption) : evaluationOutcome r = evaluationOutcome r' := by
  cases r <;> cases r' <;> simp_all [Except.toOption, evaluationOutcome]

/-- A residual that Cedar has already reduced to `true` evaluates to `true`. -/
theorem outcome_of_satisfied (rp : Cedar.TPE.ResidualPolicy) (req : Cedar.Spec.Request)
    (es : Cedar.Spec.Entities) (h : rp.satisfied = true) :
    evaluationOutcome (rp.residual.evaluate req es) = .true := by
  obtain ⟨id, effect, residual⟩ := rp
  cases residual <;> simp [Cedar.TPE.ResidualPolicy.satisfied, Cedar.Spec.Residual.isTrue] at h
  rename_i v ty
  cases v <;> try simp at h
  rename_i p; cases p <;> try simp at h
  rename_i b; cases b <;> simp at h
  simp [Cedar.Spec.Residual.evaluate, evaluationOutcome]

/-- A residual that Cedar has already reduced to `false` evaluates to `false`. -/
theorem outcome_of_isFalse (rp : Cedar.TPE.ResidualPolicy) (req : Cedar.Spec.Request)
    (es : Cedar.Spec.Entities) (h : rp.isFalse = true) :
    evaluationOutcome (rp.residual.evaluate req es) = .false := by
  obtain ⟨id, effect, residual⟩ := rp
  cases residual <;> simp [Cedar.TPE.ResidualPolicy.isFalse, Cedar.Spec.Residual.isFalse] at h
  rename_i v ty
  cases v <;> try simp at h
  rename_i p; cases p <;> try simp at h
  rename_i b; cases b <;> simp at h
  simp [Cedar.Spec.Residual.evaluate, evaluationOutcome]

/-- A residual that Cedar has already reduced to `error` evaluates to an error. -/
theorem outcome_of_hasError (rp : Cedar.TPE.ResidualPolicy) (req : Cedar.Spec.Request)
    (es : Cedar.Spec.Entities) (h : rp.hasError = true) :
    evaluationOutcome (rp.residual.evaluate req es) = .error := by
  obtain ⟨id, effect, residual⟩ := rp
  cases residual <;> simp [Cedar.TPE.ResidualPolicy.hasError, Cedar.Spec.Residual.isError] at h
  simp [Cedar.Spec.Residual.evaluate, evaluationOutcome]

/-- A residual that is an error is not `false`. -/
theorem not_isFalse_of_hasError (rp : Cedar.TPE.ResidualPolicy) (h : rp.hasError = true) : rp.isFalse = false := by
  obtain ⟨id, effect, residual⟩ := rp
  cases residual <;>
    simp_all [Cedar.TPE.ResidualPolicy.hasError, Cedar.TPE.ResidualPolicy.isFalse,
      Cedar.Spec.Residual.isError, Cedar.Spec.Residual.isFalse]

/-- A residual that is `true` is not `false`. -/
theorem not_isFalse_of_satisfied (rp : Cedar.TPE.ResidualPolicy) (h : rp.satisfied = true) : rp.isFalse = false := by
  obtain ⟨id, effect, residual⟩ := rp
  simp only [Cedar.TPE.ResidualPolicy.satisfied, Cedar.TPE.ResidualPolicy.isFalse,
    Cedar.Spec.Residual.isTrue, Cedar.Spec.Residual.isFalse] at h ⊢
  split at h <;> simp_all

/-- The request with another action. -/
def withAction (req : Cedar.Spec.Request) (action : Cedar.Spec.EntityUID) : Cedar.Spec.Request :=
  { req with action := action }

/-- The residual reads the action of the request. Cedar's partial evaluation substitutes the action of
the partial request into every policy, so its residuals do not. -/
def mentionsAction : Cedar.Spec.Residual → Bool
  | .val _ _ => false
  | .var v _ => v == .action
  | .ite c x y _ => mentionsAction c || mentionsAction x || mentionsAction y
  | .and x y _ => mentionsAction x || mentionsAction y
  | .or x y _ => mentionsAction x || mentionsAction y
  | .unaryApp _ e _ => mentionsAction e
  | .binaryApp _ x y _ => mentionsAction x || mentionsAction y
  | .getAttr e _ _ => mentionsAction e
  | .hasAttr e _ _ => mentionsAction e
  | .extHasAttr e _ _ _ => mentionsAction e
  | .set xs _ => xs.attach.any (fun x => mentionsAction x.val)
  | .record axs _ => axs.attach₂.any (fun ax => mentionsAction ax.val.snd)
  | .call _ xs _ => xs.attach.any (fun x => mentionsAction x.val)
  | .error _ => false
termination_by r => sizeOf r
decreasing_by
  all_goals simp_wf
  all_goals first
    | omega
    | (have := List.sizeOf_lt_of_mem x.property; omega)

/-- **A residual that does not read the action evaluates the same under every action.** -/
theorem evaluate_withAction (r : Cedar.Spec.Residual) (req : Cedar.Spec.Request) (es : Cedar.Spec.Entities)
    (action : Cedar.Spec.EntityUID) (h : mentionsAction r = false) :
    r.evaluate (withAction req action) es = r.evaluate req es := by
  unfold withAction
  fun_induction Cedar.Spec.Residual.evaluate r req es
  case case14 xs ty ih =>
    simp only [mentionsAction, List.any_eq_false] at h
    simp only [Cedar.Spec.Residual.evaluate]
    rw [List.mapM₁_eq_mapM (fun x => Cedar.Spec.Residual.evaluate x { req with action := action } es),
      List.mapM₁_eq_mapM (fun x => Cedar.Spec.Residual.evaluate x req es)]
    rw [List.mapM_congr (fun x hx => ih x hx (by simpa using h ⟨x, hx⟩ (by simp)))]
  case case15 axs ty ih =>
    simp only [mentionsAction, List.any_eq_false] at h
    simp only [Cedar.Spec.Residual.evaluate]
    rw [List.mapM₂_eq_mapM
        (fun x => Cedar.Spec.bindAttr x.fst (Cedar.Spec.Residual.evaluate x.snd { req with action := action } es)),
      List.mapM₂_eq_mapM (fun x => Cedar.Spec.bindAttr x.fst (Cedar.Spec.Residual.evaluate x.snd req es))]
    have hcongr : ∀ ax ∈ axs,
        Cedar.Spec.bindAttr ax.fst (Cedar.Spec.Residual.evaluate ax.snd { req with action := action } es) =
          Cedar.Spec.bindAttr ax.fst (Cedar.Spec.Residual.evaluate ax.snd req es) := by
      intro ax hax
      have hsize : sizeOf ax.snd < 1 + sizeOf axs := List.sizeOf_snd_lt_sizeOf_list hax
      have hno : mentionsAction ax.snd = false := by
        simpa using h ⟨ax, hsize⟩ (List.mem_attach₂_iff.mpr hax)
      rw [ih ax.fst ax.snd hsize hno]
    rw [List.mapM_congr hcongr]
  case case16 xfn xs ty ih =>
    simp only [mentionsAction, List.any_eq_false] at h
    simp only [Cedar.Spec.Residual.evaluate]
    rw [List.mapM₁_eq_mapM (fun x => Cedar.Spec.Residual.evaluate x { req with action := action } es),
      List.mapM₁_eq_mapM (fun x => Cedar.Spec.Residual.evaluate x req es)]
    rw [List.mapM_congr (fun x hx => ih x hx (by simpa using h ⟨x, hx⟩ (by simp)))]
  all_goals simp_all [Cedar.Spec.Residual.evaluate, mentionsAction]

end CedarK8s.Adapter
