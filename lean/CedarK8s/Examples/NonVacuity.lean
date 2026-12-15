import CedarK8s.Proofs.Audit

/-!
# `CedarK8s.Examples.NonVacuity`: the authorizer issues every kind of decision

A concrete configuration (`example`), and residual policies of every kind Cedar's partial
evaluation can produce: decided (`true`, `false`, `error`) and undecided (a residual that is
evaluated only with the concrete data). `issueFromResiduals` is the decision issued for them; for the
empty policy set the whole authorizer, Cedar's partial evaluation included, is computed.

Cedar's partial evaluation itself is defined by well-founded recursion, so the kernel cannot run it
on a non-empty policy set; that part is exercised end to end in the Rust tests of
`crates/core` instead. The residual policies below have the shapes it produces.
-/

namespace CedarK8s.Examples

open K8sAuthz

open Cedar.Spec (Residual Prim Value Effect Request Entities)

abbrev boolType : Cedar.Validation.CedarType := .bool .anyBool

def trueResidual : Residual := .val (.prim (.bool true)) boolType
def falseResidual : Residual := .val (.prim (.bool false)) boolType
def errorResidual : Residual := .error boolType
/-- Undecided, true on every data: `!false`. -/
def openTrue : Residual := .unaryApp .not falseResidual boolType
/-- Undecided, false on every data: `!true`. -/
def openFalse : Residual := .unaryApp .not trueResidual boolType
/-- Undecided, an error on every data: `!"x"` is a type error. -/
def openError : Residual := .unaryApp .not (.val (.prim (.string "x")) .string) boolType

def forbidTrue : Cedar.TPE.ResidualPolicy := ⟨"forbidTrue", .forbid, trueResidual⟩
def forbidFalse : Cedar.TPE.ResidualPolicy := ⟨"forbidFalse", .forbid, falseResidual⟩
def forbidError : Cedar.TPE.ResidualPolicy := ⟨"forbidError", .forbid, errorResidual⟩
def forbidOpenTrue : Cedar.TPE.ResidualPolicy := ⟨"forbidOpenTrue", .forbid, openTrue⟩
def forbidOpenFalse : Cedar.TPE.ResidualPolicy := ⟨"forbidOpenFalse", .forbid, openFalse⟩
def forbidOpenError : Cedar.TPE.ResidualPolicy := ⟨"forbidOpenError", .forbid, openError⟩
def permitTrue : Cedar.TPE.ResidualPolicy := ⟨"permitTrue", .permit, trueResidual⟩
def permitFalse : Cedar.TPE.ResidualPolicy := ⟨"permitFalse", .permit, falseResidual⟩
def permitError : Cedar.TPE.ResidualPolicy := ⟨"permitError", .permit, errorResidual⟩
def permitOpenTrue : Cedar.TPE.ResidualPolicy := ⟨"permitOpenTrue", .permit, openTrue⟩
def permitOpenError : Cedar.TPE.ResidualPolicy := ⟨"permitOpenError", .permit, openError⟩

/-- Not in the table: the codec cannot carry it. Undecided, false on every data. -/
def forbidUnencodable : Cedar.TPE.ResidualPolicy := ⟨"forbidUnencodable", .forbid, openFalse⟩
/-- Not in the table: the codec cannot carry it. Undecided, true on every data. -/
def permitUnencodable : Cedar.TPE.ResidualPolicy := ⟨"permitUnencodable", .permit, openTrue⟩

/-- The residual policies the codec can carry; a stand-in for the Cedar JSON policy format. -/
def table : List Cedar.TPE.ResidualPolicy :=
  [forbidTrue, forbidFalse, forbidError, forbidOpenTrue, forbidOpenFalse, forbidOpenError,
   permitTrue, permitFalse, permitError, permitOpenTrue, permitOpenError]

/-- Carries exactly the table, under the policy id as text. -/
noncomputable def tableCodec : ResidualCodec where
  encode r := @ite _ (r ∈ table) (Classical.propDecidable _) (some r.id) none
  decode s := table.find? (fun r => r.id == s)
  conditionId id := "kubernetes.cedarpolicy.com/p-" ++ id
  roundTrip := by
    intro r s h
    by_cases hr : r ∈ table
    · simp only [hr, ite_true, Option.some.injEq] at h
      subst h
      refine ⟨r, ?_, sameResidualPolicy_refl r⟩
      simp only [table, List.mem_cons, List.not_mem_nil, or_false] at hr
      rcases hr with rfl | rfl | rfl | rfl | rfl | rfl | rfl | rfl | rfl | rfl | rfl <;> rfl
    · simp [hr] at h

/-- A configuration with no policies (the policies are given as residuals below) and one request. -/
def toyBuilder : EntityBuilder where
  isRead := fun _ => false
  selectionDefined := fun _ h => Bool.noConfusion h
  Attributes := Unit
  ConditionsData := Unit
  toPartial _ := some (default, default)
  toConcrete _ := some (default, default)

noncomputable def toyConfiguration (conditionLimit : Nat) : CedarConfiguration where
  schema := default
  policies := []
  builder := toyBuilder
  codec := tableCodec
  conditionLimit := conditionLimit

@[simp] theorem toyConfiguration_conditionLimit (limit : Nat) : (toyConfiguration limit).conditionLimit = limit := rfl

/-- The one data of the toy configuration. -/
abbrev toyData (limit : Nat) : (cedarWorld (toyConfiguration limit)).ConditionsData := ()

/-- What the residual policies come to on the one request. -/
noncomputable def issued (rps : List Cedar.TPE.ResidualPolicy) (conditionLimit : Nat := 128) :=
  issueFromResiduals (toyConfiguration conditionLimit) rps

/-- No residual policy of the table reads the action. -/
theorem table_does_not_mention_action (r : Cedar.TPE.ResidualPolicy) (h : r ∈ table) :
    Adapter.mentionsAction r.residual = false := by
  simp only [table, List.mem_cons, List.not_mem_nil, or_false] at h
  rcases h with rfl | rfl | rfl | rfl | rfl | rfl | rfl | rfl | rfl | rfl | rfl <;>
    simp [Adapter.mentionsAction, forbidTrue, forbidFalse, forbidError, forbidOpenTrue, forbidOpenFalse,
      forbidOpenError, permitTrue, permitFalse, permitError, permitOpenTrue, permitOpenError,
      trueResidual, falseResidual, errorResidual, openTrue, openFalse, openError]

/-- Every residual policy of the table is encodable, under its id. -/
theorem table_encoded (conditionLimit : Nat) (r : Cedar.TPE.ResidualPolicy) (h : r ∈ table) :
    encodeResidualPolicy (toyConfiguration conditionLimit) r = some r.id := by
  simp [encodeResidualPolicy, table_does_not_mention_action r h, toyConfiguration, tableCodec, h]

theorem table_encodable (r : Cedar.TPE.ResidualPolicy) (h : r ∈ table) :
    (encodeResidualPolicy (toyConfiguration 128) r).isSome = true := by
  simp [table_encoded 128 r h]

/-- The concrete request and entities of the toy data. -/
theorem toyConcrete (limit : Nat) :
    (toyConfiguration limit).builder.toConcrete (toyData limit) = some (default, default) := rfl

/-- What the partial evaluation of the condition of a table entry decided. -/
theorem static_of_table (conditionLimit : Nat) (r : Cedar.TPE.ResidualPolicy) (h : r ∈ table) :
    staticConditionResult (toyConfiguration conditionLimit) (conditionOf (toyConfiguration conditionLimit) r) =
      staticResult r := by
  rw [staticConditionResult_conditionOf, table_encoded conditionLimit r h]
  rfl

@[simp] theorem effect_beq_permit_forbid : (Effect.permit == Effect.forbid) = false := by decide
@[simp] theorem effect_beq_forbid_permit : (Effect.forbid == Effect.permit) = false := by decide
@[simp] theorem effect_beq_forbid_forbid : (Effect.forbid == Effect.forbid) = true := by decide
@[simp] theorem effect_beq_permit_permit : (Effect.permit == Effect.permit) = true := by decide

theorem mem_table_forbidTrue : forbidTrue ∈ table := by simp [table]
@[simp] theorem effect_forbidTrue : forbidTrue.effect = .forbid := rfl
@[simp] theorem isFalse_forbidTrue : forbidTrue.isFalse = false := by
  simp [forbidTrue, Cedar.TPE.ResidualPolicy.isFalse, Cedar.Spec.Residual.isFalse, trueResidual, falseResidual, errorResidual, openTrue, openFalse, openError]
@[simp] theorem static_forbidTrue (limit : Nat) :
    staticConditionResult (toyConfiguration limit) (conditionOf (toyConfiguration limit) forbidTrue) = .true := by
  rw [static_of_table _ _ mem_table_forbidTrue]
  simp [staticResult, forbidTrue, Cedar.TPE.ResidualPolicy.satisfied, Cedar.TPE.ResidualPolicy.isFalse, Cedar.TPE.ResidualPolicy.hasError,
    Cedar.Spec.Residual.isTrue, Cedar.Spec.Residual.isFalse, Cedar.Spec.Residual.isError, trueResidual, falseResidual, errorResidual, openTrue, openFalse, openError]
@[simp] theorem outcome_forbidTrue (limit : Nat) :
    conditionOutcome (toyConfiguration limit) (toyData limit) (conditionOf (toyConfiguration limit) forbidTrue) = .true := by
  rw [conditionOutcome_conditionOf (toyConfiguration limit) (toyConcrete limit) default,
    table_encoded limit _ mem_table_forbidTrue]
  simp [residualOutcome, forbidTrue, Adapter.withAction, Cedar.Spec.Residual.evaluate, Cedar.Spec.apply₁,
    Adapter.evaluationOutcome, trueResidual, falseResidual, errorResidual, openTrue, openFalse, openError]

theorem mem_table_forbidFalse : forbidFalse ∈ table := by simp [table]
@[simp] theorem effect_forbidFalse : forbidFalse.effect = .forbid := rfl
@[simp] theorem isFalse_forbidFalse : forbidFalse.isFalse = true := by
  simp [forbidFalse, Cedar.TPE.ResidualPolicy.isFalse, Cedar.Spec.Residual.isFalse, trueResidual, falseResidual, errorResidual, openTrue, openFalse, openError]
@[simp] theorem static_forbidFalse (limit : Nat) :
    staticConditionResult (toyConfiguration limit) (conditionOf (toyConfiguration limit) forbidFalse) = .false := by
  rw [static_of_table _ _ mem_table_forbidFalse]
  simp [staticResult, forbidFalse, Cedar.TPE.ResidualPolicy.satisfied, Cedar.TPE.ResidualPolicy.isFalse, Cedar.TPE.ResidualPolicy.hasError,
    Cedar.Spec.Residual.isTrue, Cedar.Spec.Residual.isFalse, Cedar.Spec.Residual.isError, trueResidual, falseResidual, errorResidual, openTrue, openFalse, openError]
@[simp] theorem outcome_forbidFalse (limit : Nat) :
    conditionOutcome (toyConfiguration limit) (toyData limit) (conditionOf (toyConfiguration limit) forbidFalse) = .false := by
  rw [conditionOutcome_conditionOf (toyConfiguration limit) (toyConcrete limit) default,
    table_encoded limit _ mem_table_forbidFalse]
  simp [residualOutcome, forbidFalse, Adapter.withAction, Cedar.Spec.Residual.evaluate, Cedar.Spec.apply₁,
    Adapter.evaluationOutcome, trueResidual, falseResidual, errorResidual, openTrue, openFalse, openError]

theorem mem_table_forbidError : forbidError ∈ table := by simp [table]
@[simp] theorem effect_forbidError : forbidError.effect = .forbid := rfl
@[simp] theorem isFalse_forbidError : forbidError.isFalse = false := by
  simp [forbidError, Cedar.TPE.ResidualPolicy.isFalse, Cedar.Spec.Residual.isFalse, trueResidual, falseResidual, errorResidual, openTrue, openFalse, openError]
@[simp] theorem static_forbidError (limit : Nat) :
    staticConditionResult (toyConfiguration limit) (conditionOf (toyConfiguration limit) forbidError) = .error := by
  rw [static_of_table _ _ mem_table_forbidError]
  simp [staticResult, forbidError, Cedar.TPE.ResidualPolicy.satisfied, Cedar.TPE.ResidualPolicy.isFalse, Cedar.TPE.ResidualPolicy.hasError,
    Cedar.Spec.Residual.isTrue, Cedar.Spec.Residual.isFalse, Cedar.Spec.Residual.isError, trueResidual, falseResidual, errorResidual, openTrue, openFalse, openError]
@[simp] theorem outcome_forbidError (limit : Nat) :
    conditionOutcome (toyConfiguration limit) (toyData limit) (conditionOf (toyConfiguration limit) forbidError) = .error := by
  rw [conditionOutcome_conditionOf (toyConfiguration limit) (toyConcrete limit) default,
    table_encoded limit _ mem_table_forbidError]
  simp [residualOutcome, forbidError, Adapter.withAction, Cedar.Spec.Residual.evaluate, Cedar.Spec.apply₁,
    Adapter.evaluationOutcome, trueResidual, falseResidual, errorResidual, openTrue, openFalse, openError]

theorem mem_table_forbidOpenTrue : forbidOpenTrue ∈ table := by simp [table]
@[simp] theorem effect_forbidOpenTrue : forbidOpenTrue.effect = .forbid := rfl
@[simp] theorem isFalse_forbidOpenTrue : forbidOpenTrue.isFalse = false := by
  simp [forbidOpenTrue, Cedar.TPE.ResidualPolicy.isFalse, Cedar.Spec.Residual.isFalse, trueResidual, falseResidual, errorResidual, openTrue, openFalse, openError]
@[simp] theorem static_forbidOpenTrue (limit : Nat) :
    staticConditionResult (toyConfiguration limit) (conditionOf (toyConfiguration limit) forbidOpenTrue) = .unevaluatable := by
  rw [static_of_table _ _ mem_table_forbidOpenTrue]
  simp [staticResult, forbidOpenTrue, Cedar.TPE.ResidualPolicy.satisfied, Cedar.TPE.ResidualPolicy.isFalse, Cedar.TPE.ResidualPolicy.hasError,
    Cedar.Spec.Residual.isTrue, Cedar.Spec.Residual.isFalse, Cedar.Spec.Residual.isError, trueResidual, falseResidual, errorResidual, openTrue, openFalse, openError]
@[simp] theorem outcome_forbidOpenTrue (limit : Nat) :
    conditionOutcome (toyConfiguration limit) (toyData limit) (conditionOf (toyConfiguration limit) forbidOpenTrue) = .true := by
  rw [conditionOutcome_conditionOf (toyConfiguration limit) (toyConcrete limit) default,
    table_encoded limit _ mem_table_forbidOpenTrue]
  simp [residualOutcome, forbidOpenTrue, Adapter.withAction, Cedar.Spec.Residual.evaluate, Cedar.Spec.apply₁,
    Adapter.evaluationOutcome, trueResidual, falseResidual, errorResidual, openTrue, openFalse, openError]

theorem mem_table_forbidOpenFalse : forbidOpenFalse ∈ table := by simp [table]
@[simp] theorem effect_forbidOpenFalse : forbidOpenFalse.effect = .forbid := rfl
@[simp] theorem isFalse_forbidOpenFalse : forbidOpenFalse.isFalse = false := by
  simp [forbidOpenFalse, Cedar.TPE.ResidualPolicy.isFalse, Cedar.Spec.Residual.isFalse, trueResidual, falseResidual, errorResidual, openTrue, openFalse, openError]
@[simp] theorem static_forbidOpenFalse (limit : Nat) :
    staticConditionResult (toyConfiguration limit) (conditionOf (toyConfiguration limit) forbidOpenFalse) = .unevaluatable := by
  rw [static_of_table _ _ mem_table_forbidOpenFalse]
  simp [staticResult, forbidOpenFalse, Cedar.TPE.ResidualPolicy.satisfied, Cedar.TPE.ResidualPolicy.isFalse, Cedar.TPE.ResidualPolicy.hasError,
    Cedar.Spec.Residual.isTrue, Cedar.Spec.Residual.isFalse, Cedar.Spec.Residual.isError, trueResidual, falseResidual, errorResidual, openTrue, openFalse, openError]
@[simp] theorem outcome_forbidOpenFalse (limit : Nat) :
    conditionOutcome (toyConfiguration limit) (toyData limit) (conditionOf (toyConfiguration limit) forbidOpenFalse) = .false := by
  rw [conditionOutcome_conditionOf (toyConfiguration limit) (toyConcrete limit) default,
    table_encoded limit _ mem_table_forbidOpenFalse]
  simp [residualOutcome, forbidOpenFalse, Adapter.withAction, Cedar.Spec.Residual.evaluate, Cedar.Spec.apply₁,
    Adapter.evaluationOutcome, trueResidual, falseResidual, errorResidual, openTrue, openFalse, openError]

theorem mem_table_forbidOpenError : forbidOpenError ∈ table := by simp [table]
@[simp] theorem effect_forbidOpenError : forbidOpenError.effect = .forbid := rfl
@[simp] theorem isFalse_forbidOpenError : forbidOpenError.isFalse = false := by
  simp [forbidOpenError, Cedar.TPE.ResidualPolicy.isFalse, Cedar.Spec.Residual.isFalse, trueResidual, falseResidual, errorResidual, openTrue, openFalse, openError]
@[simp] theorem static_forbidOpenError (limit : Nat) :
    staticConditionResult (toyConfiguration limit) (conditionOf (toyConfiguration limit) forbidOpenError) = .unevaluatable := by
  rw [static_of_table _ _ mem_table_forbidOpenError]
  simp [staticResult, forbidOpenError, Cedar.TPE.ResidualPolicy.satisfied, Cedar.TPE.ResidualPolicy.isFalse, Cedar.TPE.ResidualPolicy.hasError,
    Cedar.Spec.Residual.isTrue, Cedar.Spec.Residual.isFalse, Cedar.Spec.Residual.isError, trueResidual, falseResidual, errorResidual, openTrue, openFalse, openError]
@[simp] theorem outcome_forbidOpenError (limit : Nat) :
    conditionOutcome (toyConfiguration limit) (toyData limit) (conditionOf (toyConfiguration limit) forbidOpenError) = .error := by
  rw [conditionOutcome_conditionOf (toyConfiguration limit) (toyConcrete limit) default,
    table_encoded limit _ mem_table_forbidOpenError]
  simp [residualOutcome, forbidOpenError, Adapter.withAction, Cedar.Spec.Residual.evaluate, Cedar.Spec.apply₁,
    Adapter.evaluationOutcome, trueResidual, falseResidual, errorResidual, openTrue, openFalse, openError]

theorem mem_table_permitTrue : permitTrue ∈ table := by simp [table]
@[simp] theorem effect_permitTrue : permitTrue.effect = .permit := rfl
@[simp] theorem isFalse_permitTrue : permitTrue.isFalse = false := by
  simp [permitTrue, Cedar.TPE.ResidualPolicy.isFalse, Cedar.Spec.Residual.isFalse, trueResidual, falseResidual, errorResidual, openTrue, openFalse, openError]
@[simp] theorem static_permitTrue (limit : Nat) :
    staticConditionResult (toyConfiguration limit) (conditionOf (toyConfiguration limit) permitTrue) = .true := by
  rw [static_of_table _ _ mem_table_permitTrue]
  simp [staticResult, permitTrue, Cedar.TPE.ResidualPolicy.satisfied, Cedar.TPE.ResidualPolicy.isFalse, Cedar.TPE.ResidualPolicy.hasError,
    Cedar.Spec.Residual.isTrue, Cedar.Spec.Residual.isFalse, Cedar.Spec.Residual.isError, trueResidual, falseResidual, errorResidual, openTrue, openFalse, openError]
@[simp] theorem outcome_permitTrue (limit : Nat) :
    conditionOutcome (toyConfiguration limit) (toyData limit) (conditionOf (toyConfiguration limit) permitTrue) = .true := by
  rw [conditionOutcome_conditionOf (toyConfiguration limit) (toyConcrete limit) default,
    table_encoded limit _ mem_table_permitTrue]
  simp [residualOutcome, permitTrue, Adapter.withAction, Cedar.Spec.Residual.evaluate, Cedar.Spec.apply₁,
    Adapter.evaluationOutcome, trueResidual, falseResidual, errorResidual, openTrue, openFalse, openError]

theorem mem_table_permitFalse : permitFalse ∈ table := by simp [table]
@[simp] theorem effect_permitFalse : permitFalse.effect = .permit := rfl
@[simp] theorem isFalse_permitFalse : permitFalse.isFalse = true := by
  simp [permitFalse, Cedar.TPE.ResidualPolicy.isFalse, Cedar.Spec.Residual.isFalse, trueResidual, falseResidual, errorResidual, openTrue, openFalse, openError]
@[simp] theorem static_permitFalse (limit : Nat) :
    staticConditionResult (toyConfiguration limit) (conditionOf (toyConfiguration limit) permitFalse) = .false := by
  rw [static_of_table _ _ mem_table_permitFalse]
  simp [staticResult, permitFalse, Cedar.TPE.ResidualPolicy.satisfied, Cedar.TPE.ResidualPolicy.isFalse, Cedar.TPE.ResidualPolicy.hasError,
    Cedar.Spec.Residual.isTrue, Cedar.Spec.Residual.isFalse, Cedar.Spec.Residual.isError, trueResidual, falseResidual, errorResidual, openTrue, openFalse, openError]
@[simp] theorem outcome_permitFalse (limit : Nat) :
    conditionOutcome (toyConfiguration limit) (toyData limit) (conditionOf (toyConfiguration limit) permitFalse) = .false := by
  rw [conditionOutcome_conditionOf (toyConfiguration limit) (toyConcrete limit) default,
    table_encoded limit _ mem_table_permitFalse]
  simp [residualOutcome, permitFalse, Adapter.withAction, Cedar.Spec.Residual.evaluate, Cedar.Spec.apply₁,
    Adapter.evaluationOutcome, trueResidual, falseResidual, errorResidual, openTrue, openFalse, openError]

theorem mem_table_permitError : permitError ∈ table := by simp [table]
@[simp] theorem effect_permitError : permitError.effect = .permit := rfl
@[simp] theorem isFalse_permitError : permitError.isFalse = false := by
  simp [permitError, Cedar.TPE.ResidualPolicy.isFalse, Cedar.Spec.Residual.isFalse, trueResidual, falseResidual, errorResidual, openTrue, openFalse, openError]
@[simp] theorem static_permitError (limit : Nat) :
    staticConditionResult (toyConfiguration limit) (conditionOf (toyConfiguration limit) permitError) = .error := by
  rw [static_of_table _ _ mem_table_permitError]
  simp [staticResult, permitError, Cedar.TPE.ResidualPolicy.satisfied, Cedar.TPE.ResidualPolicy.isFalse, Cedar.TPE.ResidualPolicy.hasError,
    Cedar.Spec.Residual.isTrue, Cedar.Spec.Residual.isFalse, Cedar.Spec.Residual.isError, trueResidual, falseResidual, errorResidual, openTrue, openFalse, openError]
@[simp] theorem outcome_permitError (limit : Nat) :
    conditionOutcome (toyConfiguration limit) (toyData limit) (conditionOf (toyConfiguration limit) permitError) = .error := by
  rw [conditionOutcome_conditionOf (toyConfiguration limit) (toyConcrete limit) default,
    table_encoded limit _ mem_table_permitError]
  simp [residualOutcome, permitError, Adapter.withAction, Cedar.Spec.Residual.evaluate, Cedar.Spec.apply₁,
    Adapter.evaluationOutcome, trueResidual, falseResidual, errorResidual, openTrue, openFalse, openError]

theorem mem_table_permitOpenTrue : permitOpenTrue ∈ table := by simp [table]
@[simp] theorem effect_permitOpenTrue : permitOpenTrue.effect = .permit := rfl
@[simp] theorem isFalse_permitOpenTrue : permitOpenTrue.isFalse = false := by
  simp [permitOpenTrue, Cedar.TPE.ResidualPolicy.isFalse, Cedar.Spec.Residual.isFalse, trueResidual, falseResidual, errorResidual, openTrue, openFalse, openError]
@[simp] theorem static_permitOpenTrue (limit : Nat) :
    staticConditionResult (toyConfiguration limit) (conditionOf (toyConfiguration limit) permitOpenTrue) = .unevaluatable := by
  rw [static_of_table _ _ mem_table_permitOpenTrue]
  simp [staticResult, permitOpenTrue, Cedar.TPE.ResidualPolicy.satisfied, Cedar.TPE.ResidualPolicy.isFalse, Cedar.TPE.ResidualPolicy.hasError,
    Cedar.Spec.Residual.isTrue, Cedar.Spec.Residual.isFalse, Cedar.Spec.Residual.isError, trueResidual, falseResidual, errorResidual, openTrue, openFalse, openError]
@[simp] theorem outcome_permitOpenTrue (limit : Nat) :
    conditionOutcome (toyConfiguration limit) (toyData limit) (conditionOf (toyConfiguration limit) permitOpenTrue) = .true := by
  rw [conditionOutcome_conditionOf (toyConfiguration limit) (toyConcrete limit) default,
    table_encoded limit _ mem_table_permitOpenTrue]
  simp [residualOutcome, permitOpenTrue, Adapter.withAction, Cedar.Spec.Residual.evaluate, Cedar.Spec.apply₁,
    Adapter.evaluationOutcome, trueResidual, falseResidual, errorResidual, openTrue, openFalse, openError]

theorem mem_table_permitOpenError : permitOpenError ∈ table := by simp [table]
@[simp] theorem effect_permitOpenError : permitOpenError.effect = .permit := rfl
@[simp] theorem isFalse_permitOpenError : permitOpenError.isFalse = false := by
  simp [permitOpenError, Cedar.TPE.ResidualPolicy.isFalse, Cedar.Spec.Residual.isFalse, trueResidual, falseResidual, errorResidual, openTrue, openFalse, openError]
@[simp] theorem static_permitOpenError (limit : Nat) :
    staticConditionResult (toyConfiguration limit) (conditionOf (toyConfiguration limit) permitOpenError) = .unevaluatable := by
  rw [static_of_table _ _ mem_table_permitOpenError]
  simp [staticResult, permitOpenError, Cedar.TPE.ResidualPolicy.satisfied, Cedar.TPE.ResidualPolicy.isFalse, Cedar.TPE.ResidualPolicy.hasError,
    Cedar.Spec.Residual.isTrue, Cedar.Spec.Residual.isFalse, Cedar.Spec.Residual.isError, trueResidual, falseResidual, errorResidual, openTrue, openFalse, openError]
@[simp] theorem outcome_permitOpenError (limit : Nat) :
    conditionOutcome (toyConfiguration limit) (toyData limit) (conditionOf (toyConfiguration limit) permitOpenError) = .error := by
  rw [conditionOutcome_conditionOf (toyConfiguration limit) (toyConcrete limit) default,
    table_encoded limit _ mem_table_permitOpenError]
  simp [residualOutcome, permitOpenError, Adapter.withAction, Cedar.Spec.Residual.evaluate, Cedar.Spec.apply₁,
    Adapter.evaluationOutcome, trueResidual, falseResidual, errorResidual, openTrue, openFalse, openError]

/-- **Allow**: no forbid is open and a permit is true. -/
theorem issues_allow : issued [forbidFalse, permitTrue] = .unconditional .allow := by
  simp [issued, issueFromResiduals, limitConditions, conditionsMapOfResiduals, List.filter,
    ConditionsMap.partiallyEvaluate, ConditionsMap.partiallyEvaluateWithErrorCount, ConditionEvaluationResult.isTrue]


/-- **Deny**: a forbid that errors when Cedar partially evaluates it denies, whatever else holds. -/
theorem issues_deny_for_erroring_forbid : issued [forbidError, permitTrue] = .unconditional .deny := by
  simp [issued, issueFromResiduals, limitConditions, conditionsMapOfResiduals, List.filter, ConditionsMap.partiallyEvaluate, ConditionsMap.partiallyEvaluateWithErrorCount, ConditionEvaluationResult.isTrue, ConditionEvaluationResult.isError, ConditionEvaluationResult.isUnevaluatable, ConditionsAwareDecision.ofConditionsMap, ConditionsMap.wellFormed, effect_beq_permit_forbid, effect_beq_forbid_permit, effect_beq_permit_permit, ConditionsMap.all, toyConfiguration_conditionLimit]

/-- **Deny**: a forbid that is true. -/
theorem issues_deny_for_true_forbid : issued [forbidTrue] = .unconditional .deny := by
  simp [issued, issueFromResiduals, limitConditions, conditionsMapOfResiduals, List.filter, ConditionsMap.partiallyEvaluate, ConditionsMap.partiallyEvaluateWithErrorCount, ConditionEvaluationResult.isTrue, ConditionEvaluationResult.isError, ConditionEvaluationResult.isUnevaluatable, ConditionsAwareDecision.ofConditionsMap, ConditionsMap.wellFormed, effect_beq_permit_forbid, effect_beq_forbid_permit, effect_beq_permit_permit, ConditionsMap.all, toyConfiguration_conditionLimit]

/-- **NoOpinion**: every forbid and every permit is false. -/
theorem issues_noOpinion : issued [forbidFalse, permitFalse] = .unconditional .noOpinion := by
  simp [issued, issueFromResiduals, limitConditions, conditionsMapOfResiduals, List.filter, ConditionsMap.partiallyEvaluate, ConditionsMap.partiallyEvaluateWithErrorCount, ConditionEvaluationResult.isTrue, ConditionEvaluationResult.isError, ConditionEvaluationResult.isUnevaluatable, ConditionsAwareDecision.ofConditionsMap, ConditionsMap.wellFormed, effect_beq_permit_forbid, effect_beq_forbid_permit, effect_beq_permit_permit, ConditionsMap.all, toyConfiguration_conditionLimit]

/-- **NoOpinion**: no policy at all. -/
theorem issues_noOpinion_for_no_policy : issued [] = .unconditional .noOpinion := by
  simp [issued, issueFromResiduals, limitConditions, conditionsMapOfResiduals, List.filter, ConditionsMap.partiallyEvaluate, ConditionsMap.partiallyEvaluateWithErrorCount, ConditionEvaluationResult.isTrue, ConditionEvaluationResult.isError, ConditionEvaluationResult.isUnevaluatable, ConditionsAwareDecision.ofConditionsMap, ConditionsMap.wellFormed, effect_beq_permit_forbid, effect_beq_forbid_permit, effect_beq_permit_permit, ConditionsMap.all, toyConfiguration_conditionLimit]

/-- **NoOpinion**: an erroring permit never allows. -/
theorem issues_noOpinion_for_erroring_permit : issued [permitError] = .unconditional .noOpinion := by
  simp [issued, issueFromResiduals, limitConditions, conditionsMapOfResiduals, List.filter, ConditionsMap.partiallyEvaluate, ConditionsMap.partiallyEvaluateWithErrorCount, ConditionEvaluationResult.isTrue, ConditionEvaluationResult.isError, ConditionEvaluationResult.isUnevaluatable, ConditionsAwareDecision.ofConditionsMap, ConditionsMap.wellFormed, effect_beq_permit_forbid, effect_beq_forbid_permit, effect_beq_permit_permit, ConditionsMap.all, toyConfiguration_conditionLimit]

/-- **ConditionsMap**, and an open forbid that is true on the data: the authorizer evaluates it to Deny. -/
theorem issues_conditionsMap_that_denies : ∃ m, issued [forbidOpenTrue, permitTrue] = .conditionsMap m ∧
    (cedarAuthorizer (toyConfiguration 128)).evaluateConditions (.conditionsMap m) (toyData 128) = .deny := by
  have h : issued [forbidOpenTrue, permitTrue] = .conditionsMap
      ⟨[conditionOf (toyConfiguration 128) forbidOpenTrue], [], [conditionOf (toyConfiguration 128) permitTrue]⟩ := by
    simp [issued, issueFromResiduals, limitConditions, conditionsMapOfResiduals, List.filter, ConditionsMap.partiallyEvaluate, ConditionsMap.partiallyEvaluateWithErrorCount, ConditionEvaluationResult.isTrue, ConditionEvaluationResult.isError, ConditionEvaluationResult.isUnevaluatable, ConditionsAwareDecision.ofConditionsMap, ConditionsMap.wellFormed, effect_beq_permit_forbid, effect_beq_forbid_permit, effect_beq_permit_permit, ConditionsMap.all, toyConfiguration_conditionLimit]
  exact ⟨_, h, by simp [cedarAuthorizer, evaluateConditions, ConditionsMap.evaluate, BooleanOrError.isTrue, BooleanOrError.isError]⟩

/-- **ConditionsMap**, an open forbid that is false and an open permit that is true: Allow. -/
theorem issues_conditionsMap_that_allows : ∃ m, issued [forbidOpenFalse, permitOpenTrue] = .conditionsMap m ∧
    (cedarAuthorizer (toyConfiguration 128)).evaluateConditions (.conditionsMap m) (toyData 128) = .allow := by
  have h : issued [forbidOpenFalse, permitOpenTrue] = .conditionsMap
      ⟨[conditionOf (toyConfiguration 128) forbidOpenFalse], [], [conditionOf (toyConfiguration 128) permitOpenTrue]⟩ := by
    simp [issued, issueFromResiduals, limitConditions, conditionsMapOfResiduals, List.filter, ConditionsMap.partiallyEvaluate, ConditionsMap.partiallyEvaluateWithErrorCount, ConditionEvaluationResult.isTrue, ConditionEvaluationResult.isError, ConditionEvaluationResult.isUnevaluatable, ConditionsAwareDecision.ofConditionsMap, ConditionsMap.wellFormed, effect_beq_permit_forbid, effect_beq_forbid_permit, effect_beq_permit_permit, ConditionsMap.all, toyConfiguration_conditionLimit]
  exact ⟨_, h, by simp [cedarAuthorizer, evaluateConditions, ConditionsMap.evaluate, BooleanOrError.isTrue, BooleanOrError.isError]⟩

/-- **ConditionsMap**, an open forbid that is false and an open permit that errors: NoOpinion. -/
theorem issues_conditionsMap_that_has_no_opinion : ∃ m, issued [forbidOpenFalse, permitOpenError] = .conditionsMap m ∧
    (cedarAuthorizer (toyConfiguration 128)).evaluateConditions (.conditionsMap m) (toyData 128) = .noOpinion := by
  have h : issued [forbidOpenFalse, permitOpenError] = .conditionsMap
      ⟨[conditionOf (toyConfiguration 128) forbidOpenFalse], [], [conditionOf (toyConfiguration 128) permitOpenError]⟩ := by
    simp [issued, issueFromResiduals, limitConditions, conditionsMapOfResiduals, List.filter, ConditionsMap.partiallyEvaluate, ConditionsMap.partiallyEvaluateWithErrorCount, ConditionEvaluationResult.isTrue, ConditionEvaluationResult.isError, ConditionEvaluationResult.isUnevaluatable, ConditionsAwareDecision.ofConditionsMap, ConditionsMap.wellFormed, effect_beq_permit_forbid, effect_beq_forbid_permit, effect_beq_permit_permit, ConditionsMap.all, toyConfiguration_conditionLimit]
  exact ⟨_, h, by simp [cedarAuthorizer, evaluateConditions, ConditionsMap.evaluate, BooleanOrError.isTrue, BooleanOrError.isError]⟩

/-- **A forbid that errors when its condition is evaluated denies** (the evaluation phase). -/
theorem evaluation_of_erroring_forbid_denies : ∃ m, issued [forbidOpenError, permitTrue] = .conditionsMap m ∧
    (cedarAuthorizer (toyConfiguration 128)).evaluateConditions (.conditionsMap m) (toyData 128) = .deny := by
  have h : issued [forbidOpenError, permitTrue] = .conditionsMap
      ⟨[conditionOf (toyConfiguration 128) forbidOpenError], [], [conditionOf (toyConfiguration 128) permitTrue]⟩ := by
    simp [issued, issueFromResiduals, limitConditions, conditionsMapOfResiduals, List.filter, ConditionsMap.partiallyEvaluate, ConditionsMap.partiallyEvaluateWithErrorCount, ConditionEvaluationResult.isTrue, ConditionEvaluationResult.isError, ConditionEvaluationResult.isUnevaluatable, ConditionsAwareDecision.ofConditionsMap, ConditionsMap.wellFormed, effect_beq_permit_forbid, effect_beq_forbid_permit, effect_beq_permit_permit, ConditionsMap.all, toyConfiguration_conditionLimit]
  exact ⟨_, h, by simp [cedarAuthorizer, evaluateConditions, ConditionsMap.evaluate, BooleanOrError.isTrue, BooleanOrError.isError]⟩

/-- **Over the limit of conditions the authorizer fails closed**: Deny here, since a forbid is open. -/
theorem issues_deny_over_the_limit : issued [forbidOpenTrue, permitOpenTrue] 1 = .unconditional .deny := by
  simp [issued, issueFromResiduals, limitConditions, conditionsMapOfResiduals, List.filter, ConditionsMap.partiallyEvaluate, ConditionsMap.partiallyEvaluateWithErrorCount, ConditionEvaluationResult.isTrue, ConditionEvaluationResult.isError, ConditionEvaluationResult.isUnevaluatable, ConditionsAwareDecision.ofConditionsMap, ConditionsMap.wellFormed, effect_beq_permit_forbid, effect_beq_forbid_permit, effect_beq_permit_permit, ConditionsMap.all, toyConfiguration_conditionLimit, ConditionsAwareDecision.failureDecision,
    ConditionsAwareDecision.possibleDecisions, ConditionsMap.possibleDecisions]

theorem not_mem_table_forbidUnencodable : forbidUnencodable ∉ table := by decide
theorem not_mem_table_permitUnencodable : permitUnencodable ∉ table := by decide

@[simp] theorem effect_forbidUnencodable : forbidUnencodable.effect = .forbid := rfl
@[simp] theorem effect_permitUnencodable : permitUnencodable.effect = .permit := rfl
@[simp] theorem isFalse_forbidUnencodable : forbidUnencodable.isFalse = false := by
  simp [forbidUnencodable, Cedar.TPE.ResidualPolicy.isFalse, Cedar.Spec.Residual.isFalse, openFalse]
@[simp] theorem isFalse_permitUnencodable : permitUnencodable.isFalse = false := by
  simp [permitUnencodable, Cedar.TPE.ResidualPolicy.isFalse, Cedar.Spec.Residual.isFalse, openTrue]

@[simp] theorem static_forbidUnencodable (limit : Nat) :
    staticConditionResult (toyConfiguration limit) (conditionOf (toyConfiguration limit) forbidUnencodable) = .error := by
  rw [staticConditionResult_conditionOf]
  simp [encodeResidualPolicy, toyConfiguration, tableCodec, not_mem_table_forbidUnencodable]

@[simp] theorem static_permitUnencodable (limit : Nat) :
    staticConditionResult (toyConfiguration limit) (conditionOf (toyConfiguration limit) permitUnencodable) = .error := by
  rw [staticConditionResult_conditionOf]
  simp [encodeResidualPolicy, toyConfiguration, tableCodec, not_mem_table_permitUnencodable]

/-- **A forbid that cannot be encoded denies**, although it is false on every data and a permit is true:
off the domain the authorizer fails closed. -/
theorem issues_deny_for_unencodable_forbid :
    issued [forbidUnencodable, permitTrue] = .unconditional .deny := by
  simp [issued, issueFromResiduals, limitConditions, conditionsMapOfResiduals, List.filter, ConditionsMap.partiallyEvaluate, ConditionsMap.partiallyEvaluateWithErrorCount, ConditionEvaluationResult.isTrue, ConditionEvaluationResult.isError, ConditionEvaluationResult.isUnevaluatable, ConditionsAwareDecision.ofConditionsMap, ConditionsMap.wellFormed, effect_beq_permit_forbid, effect_beq_forbid_permit, effect_beq_permit_permit, ConditionsMap.all, toyConfiguration_conditionLimit]

/-- **A permit that cannot be encoded never allows**, although it is true on every data. -/
theorem issues_noOpinion_for_unencodable_permit :
    issued [permitUnencodable] = .unconditional .noOpinion := by
  simp [issued, issueFromResiduals, limitConditions, conditionsMapOfResiduals, List.filter, ConditionsMap.partiallyEvaluate, ConditionsMap.partiallyEvaluateWithErrorCount, ConditionEvaluationResult.isTrue, ConditionEvaluationResult.isError, ConditionEvaluationResult.isUnevaluatable, ConditionsAwareDecision.ofConditionsMap, ConditionsMap.wellFormed, effect_beq_permit_forbid, effect_beq_forbid_permit, effect_beq_permit_permit, ConditionsMap.all, toyConfiguration_conditionLimit]

/-- **An erroring permit next to a true permit: Allow.** The error of a permit takes nothing away. -/
theorem issues_allow_next_to_erroring_permit : issued [permitError, permitTrue] = .unconditional .allow := by
  simp [issued, issueFromResiduals, limitConditions, conditionsMapOfResiduals, List.filter, ConditionsMap.partiallyEvaluate, ConditionsMap.partiallyEvaluateWithErrorCount, ConditionEvaluationResult.isTrue, ConditionEvaluationResult.isError, ConditionEvaluationResult.isUnevaluatable, ConditionsAwareDecision.ofConditionsMap, ConditionsMap.wellFormed, effect_beq_permit_forbid, effect_beq_forbid_permit, effect_beq_permit_permit, ConditionsMap.all, toyConfiguration_conditionLimit]

/-- What a condition carries: the policy id as description, the condition id, the type, no evaluator. -/
theorem condition_of_forbidOpenTrue :
    (conditionOf (toyConfiguration 128) forbidOpenTrue).description = "forbidOpenTrue" ∧
    (conditionOf (toyConfiguration 128) forbidOpenTrue).id = "kubernetes.cedarpolicy.com/p-forbidOpenTrue" ∧
    (conditionOf (toyConfiguration 128) forbidOpenTrue).type = "kubernetes.cedarpolicy.com/residual-policy" ∧
    (conditionOf (toyConfiguration 128) forbidOpenTrue).evaluate = none := by
  have henc : (encodeResidualPolicy (toyConfiguration 128) forbidOpenTrue).isSome = true :=
    table_encodable _ mem_table_forbidOpenTrue
  obtain ⟨hid, hdescription, hevaluate, htype, _⟩ := conditionOf_carries_policy (toyConfiguration 128) forbidOpenTrue
  exact ⟨hdescription, hid, htype.mpr henc, hevaluate⟩

/-- **The domain is inhabited**: without policies Cedar's partial evaluation succeeds with no residual
policy, every one of which is trivially encodable, within the limit. -/
theorem domain_inhabited : Domain (toyConfiguration 128) () () :=
  ⟨rfl, (default, default), [], rfl, rfl, by simp, by simp [conditionsMapOfResiduals, ConditionsMap.all]⟩

end CedarK8s.Examples
