import Lean
import conditionsenforcer.conditionsenforcer_properties
import webhook.webhook_properties
import authorizer.evaluate_properties
import authorizer.conditions_properties
import Cedar.Thm.TPE
import K8sAuthz
import CedarK8s

/-! Axiom audit, run by `scripts/check.sh` via `lake env lean scripts/Axioms.lean`.
Expected: only `propext`, `Classical.choice`, `Quot.sound` for Cedar; the mirror theorems
may additionally list the named axioms/opaques of the Go model (see mirror/STATUS.md). -/

#print axioms Cedar.Thm.reauthorize_is_sound
#print axioms conditionsenforcer.end_to_end_safety
#print axioms conditionsenforcer.served_safety_classified
#print axioms webhook.P_49_legacy_shape
#print axioms authorizer.P_27_counterexample
#print axioms webhook.P_49_legacy_conditional_not_allow

/-! K8sAuthz theorems: must not list `sorryAx`. `scripts/check.sh` checks that every proof named in
`Proofs/Audit.lean` and every theorem under `Examples/` has a line here. Statements are in `lean/K8sAuthz/Spec`,
proofs in `lean/K8sAuthz/Proofs`; `docs/properties.md` says what each one is. -/

-- what a condition and a map mean; partial evaluation
#print axioms K8sAuthz.ConditionsMap.evaluate_mem_possibleDecisions
#print axioms K8sAuthz.ConditionsMap.refines_refl
#print axioms K8sAuthz.ConditionsMap.partiallyEvaluate_refines
#print axioms K8sAuthz.ConditionsMap.partiallyEvaluate_decides_early
#print axioms K8sAuthz.ConditionsMap.partiallyEvaluate_does_not_preserve_errorCount
#print axioms K8sAuthz.ConditionsMap.partiallyEvaluate_residual
#print axioms K8sAuthz.ConditionsMap.partiallyEvaluate_keeps_errorCount_in_allowEffect
#print axioms K8sAuthz.ConditionsMap.partiallyEvaluate_booleanOrError_errorCount
#print axioms K8sAuthz.ConditionsMap.partiallyEvaluate_booleanOrError
#print axioms K8sAuthz.ConditionsMap.partiallyEvaluate_possibleDecisions
#print axioms K8sAuthz.ConditionsMap.partiallyEvaluate_good
#print axioms K8sAuthz.ConditionsMap.partiallyEvaluate_idempotent
#print axioms K8sAuthz.ConditionsAwareDecision.partiallyEvaluate_possibleDecisions
#print axioms K8sAuthz.ConditionsAwareDecision.partiallyEvaluate_good
#print axioms K8sAuthz.ConditionsAwareDecision.partiallyEvaluate_idempotent
#print axioms K8sAuthz.ConditionsAwareDecision.partiallyEvaluate_booleanOrError
#print axioms K8sAuthz.ConditionsAwareDecision.failureDecision_ne_allow
#print axioms K8sAuthz.ConditionsAwareDecision.possibleDecisions_of_containsUnconditionalAllowOrDeny
#print axioms K8sAuthz.ConditionsAwareDecision.good_buildUnion
#print axioms K8sAuthz.ConditionsAwareDecision.buildUnion_of_invalidNames
#print axioms K8sAuthz.ConditionsAwareDecision.foldDown_buildUnion
-- the contract
#print axioms K8sAuthz.guard_guarded
#print axioms K8sAuthz.guard_inert
#print axioms K8sAuthz.guard_sound
#print axioms K8sAuthz.guard_lawful
#print axioms K8sAuthz.selfEvaluationAgrees_of_evaluate_none
#print axioms K8sAuthz.lawful_of_plain
#print axioms K8sAuthz.lawful_of_unaware
#print axioms K8sAuthz.unaware_evaluateConditions
#print axioms K8sAuthz.sound_of_plain
#print axioms K8sAuthz.lawful_of_plain_on
#print axioms K8sAuthz.conditionsMap_means_fold
#print axioms K8sAuthz.plain_partialEvaluationSafe
#print axioms K8sAuthz.effectiveResult_eq_interpretation
#print axioms K8sAuthz.effectiveConditionEvaluationResult_agreesWithInterpretation
#print axioms K8sAuthz.effectiveResult_eq_effectiveConditionEvaluationResult
#print axioms K8sAuthz.lawful_of_empty_consistent
#print axioms K8sAuthz.lawful_of_issued_only
#print axioms K8sAuthz.partialEvaluation_exact
#print axioms K8sAuthz.partialEvaluation_allowSound
-- the union
#print axioms K8sAuthz.union_evaluateConditions_clamped
#print axioms K8sAuthz.union_sound
#print axioms K8sAuthz.union_lawful
#print axioms K8sAuthz.union_partialEvaluationSafe
#print axioms K8sAuthz.unionOfPlain_partialEvaluationSafe
#print axioms K8sAuthz.firstNonNoOpinion_notMorePermissive
#print axioms K8sAuthz.firstNonNoOpinion_allowSound
#print axioms K8sAuthz.fail_closed_to_noOpinion_is_fail_open
-- enforcement
#print axioms K8sAuthz.enforcement_forward
#print axioms K8sAuthz.enforcement_exact
#print axioms K8sAuthz.union_enforcement_forward
#print axioms K8sAuthz.union_enforcement_exact
#print axioms K8sAuthz.unaware_fail_closed
#print axioms K8sAuthz.unaware_allow_is_full
#print axioms K8sAuthz.failClosedIsDeny_of_sound
#print axioms K8sAuthz.servedWith_self
#print axioms K8sAuthz.servedWith_needs_allow_possible
#print axioms K8sAuthz.servedWith_of_evaluatorIsIssuer
#print axioms K8sAuthz.servedWith_of_unconditional
#print axioms K8sAuthz.servedWith_of_evaluateConditions
#print axioms K8sAuthz.request_enforcement_forward
#print axioms K8sAuthz.request_enforcement_exact
#print axioms K8sAuthz.committed_enforcement_forward
-- non-vacuity
#print axioms K8sAuthz.Examples.toyWorld_consistent_nontrivial
#print axioms K8sAuthz.Examples.toyAuthorizer_lawful
#print axioms K8sAuthz.Examples.toyAuthorizer_selfEvaluationAgrees
#print axioms K8sAuthz.Examples.toyAuthorizer_selfEvaluationSafe
#print axioms K8sAuthz.Examples.toyAuthorizer_partialEvaluationSafe_as_go
#print axioms K8sAuthz.Examples.toyAuthorizer_enforcement
#print axioms K8sAuthz.Examples.strictAuthorizer_lawful
#print axioms K8sAuthz.Examples.noOpinionAuthorizer_lawful
#print axioms K8sAuthz.Examples.twoMembers_lawful
#print axioms K8sAuthz.Examples.twoMembers_enforcement
#print axioms K8sAuthz.Examples.threeMembers_lawful
#print axioms K8sAuthz.Examples.threeMembers_selfEvaluationSafe
#print axioms K8sAuthz.Examples.threeMembers_partialEvaluationExact
#print axioms K8sAuthz.Examples.threeMembers_partialEvaluationAllowSound
#print axioms K8sAuthz.Examples.nestedMembers_lawful
#print axioms K8sAuthz.Examples.forwarding_lawful
#print axioms K8sAuthz.Examples.forwardingMembers_lawful
#print axioms K8sAuthz.Examples.setAuthorizer_lawful
#print axioms K8sAuthz.Examples.unsetAuthorizer_lawful
#print axioms K8sAuthz.Examples.differingMembers_lawful
#print axioms K8sAuthz.Examples.failsClosedAuthorizer_lawful
#print axioms K8sAuthz.Examples.failsClosedAuthorizer_not_lawful_everywhere
-- counterexamples
#print axioms K8sAuthz.Examples.good_needs_more_than_wellFormed
#print axioms K8sAuthz.Examples.partiallyEvaluate_possibleDecisions_needs_valid_names
#print axioms K8sAuthz.Examples.partiallyEvaluate_possibleDecisions_needs_wellFormed_children
#print axioms K8sAuthz.Examples.partiallyEvaluate_good_needs_wellFormed
#print axioms K8sAuthz.Examples.union_needs_valid_names
#print axioms K8sAuthz.Examples.union_needs_good_members
#print axioms K8sAuthz.Examples.union_evaluateConditions_unconditional_is_failureDecision
#print axioms K8sAuthz.Examples.partialEvaluation_needs_agreement_with_every_member
#print axioms K8sAuthz.Examples.constantAuthorizer_soundExceptDenyFaithful
#print axioms K8sAuthz.Examples.union_needs_denyFaithful
#print axioms K8sAuthz.Examples.failureDecision_rank_le_evaluate
#print axioms K8sAuthz.Examples.remoteAuthorizer_evaluateConditions
#print axioms K8sAuthz.Examples.remoteAuthorizer_lawful
#print axioms K8sAuthz.Examples.remoteAuthorizer_not_lawful_everywhere
#print axioms K8sAuthz.Examples.unawareMembers_lawful
#print axioms K8sAuthz.Examples.request_enforcement_forward_needs_evaluatorIsIssuer
#print axioms K8sAuthz.Examples.liar_not_selfEvaluationAgrees
#print axioms K8sAuthz.Examples.request_enforcement_forward_needs_same_evaluateConditions
#print axioms K8sAuthz.Examples.request_enforcement_forward_needs_consistency
#print axioms K8sAuthz.Examples.committed_enforcement_forward_needs_validated
#print axioms K8sAuthz.Examples.request_enforcement_exact_needs_domain
#print axioms K8sAuthz.Examples.sound_of_plain_needs_selfEvaluationAgrees
#print axioms K8sAuthz.Examples.toyEvaluator_evaluatorIsIssuer
#print axioms K8sAuthz.Examples.toyEvaluator_ne
#print axioms K8sAuthz.Examples.toy_consistencyEstablished
#print axioms K8sAuthz.Examples.request_enforcement_forward_toy
#print axioms K8sAuthz.Examples.request_enforcement_exact_toy
#print axioms K8sAuthz.Examples.committed_enforcement_forward_toy
#print axioms K8sAuthz.Examples.remoteEvaluator_evaluatorIsIssuer
#print axioms K8sAuthz.Examples.remote_consistencyEstablished
#print axioms K8sAuthz.Examples.request_enforcement_exact_remote
#print axioms K8sAuthz.Examples.sound_of_plain_remote
#print axioms K8sAuthz.Examples.denyFirstMembers_lawful
#print axioms K8sAuthz.Examples.allowFirstMembers_lawful
#print axioms K8sAuthz.Examples.lostDenyAuthorizer_not_sound
#print axioms K8sAuthz.Examples.tooPermissiveAuthorizer_not_sound
#print axioms K8sAuthz.Examples.stricterAuthorizer_authorizeNotMorePermissive
#print axioms K8sAuthz.Examples.unclampedAuthorizer_not_sound
-- bridge to the Go mirror
#print axioms K8sAuthz.Bridge.possibleDecisions_toConditionsAwareDecision
#print axioms K8sAuthz.Bridge.failureDecision_toConditionsAwareDecision
#print axioms K8sAuthz.Bridge.isUnconditional_toConditionsAwareDecision
#print axioms K8sAuthz.Bridge.wellFormed_toConditionsAwareDecision
#print axioms K8sAuthz.Bridge.good_toConditionsAwareDecision
#print axioms K8sAuthz.Bridge.evaluate_toConditionsMap
#print axioms K8sAuthz.Bridge.partiallyEvaluateConditionsMapInternal_toConditionsMap
#print axioms K8sAuthz.Bridge.error_partiallyEvaluateConditionsMapInternal
#print axioms K8sAuthz.Bridge.error_evaluate_toConditionsMap
#print axioms K8sAuthz.Bridge.partiallyEvaluateConditionsAwareDecision_toConditionsAwareDecision
#print axioms K8sAuthz.Bridge.partiallyEvaluateConditionsAwareDecision_toConditionsAwareDecision_of_noError
#print axioms K8sAuthz.Bridge.partiallyEvaluate_diverges_with_errors
#print axioms K8sAuthz.Bridge.partiallyEvaluate_diverges_of_allowErrorWithUnevaluatable

-- the mirror's union handler against the specification's union (BridgeUnion)
#print axioms K8sAuthz.Bridge.exists_corresponds_iff
#print axioms K8sAuthz.Bridge.readsReason_has_no_translation
#print axioms K8sAuthz.Bridge.new_ok_iff_namesAreValid
#print axioms K8sAuthz.Bridge.new_chain
#print axioms K8sAuthz.Bridge.new_of_namedCorresponds
#print axioms K8sAuthz.Bridge.authorize_toDecision
#print axioms K8sAuthz.Bridge.conditionsAwareAuthorize_toConditionsAwareDecision
#print axioms K8sAuthz.Bridge.conditionsAwareAuthorize_toConditionsAwareDecision_of_dns1123
#print axioms K8sAuthz.Bridge.conditionsAwareAuthorize_needs_dns1123
#print axioms K8sAuthz.Bridge.evaluateConditions_toDecision
#print axioms K8sAuthz.Bridge.evaluateConditions_needs_routing
#print axioms K8sAuthz.Bridge.corresponds_toAuthorizer
#print axioms K8sAuthz.Examples.unevaluatableOracle_noError
#print axioms K8sAuthz.Examples.oneAllowCondition_wellFormed
#print axioms K8sAuthz.Examples.unionOfThreeMembers_wellFormed
#print axioms K8sAuthz.Examples.unaware_partialEvaluationSafe
#print axioms K8sAuthz.Examples.conditionalSpecification_partialEvaluationSafe
#print axioms K8sAuthz.Examples.unionOfThreeUnionMembers_partialEvaluationSafe
#print axioms K8sAuthz.Examples.unionOfThreeMembers_partiallyEvaluate_is_full
#print axioms K8sAuthz.Examples.unionOfThreeMembers_partiallyEvaluate_stays_conditional
#print axioms K8sAuthz.Examples.unionOfThreeMembers_possibleDecisions_partiallyEvaluate
#print axioms K8sAuthz.Bridge.evaluateConditions_nonUnion_reportsError
#print axioms K8sAuthz.Bridge.evaluateConditions_unknownName_reportsError
#print axioms K8sAuthz.Bridge.evaluateAndClamp_reportsError
#print axioms K8sAuthz.Bridge.authorize_reportsError
#print axioms K8sAuthz.Examples.unionOfThreeMembers_clamp_reportsError
#print axioms K8sAuthz.Examples.unionOfThreeMembers_unknownName_reportsError
#print axioms K8sAuthz.Examples.unionOfThreeMembers_nonUnion_reportsError
#print axioms K8sAuthz.Examples.alwaysNoOpinionUnion_authorize_reportsNoError
#print axioms K8sAuthz.Examples.emptyWorldAuthorizer_lawful
#print axioms K8sAuthz.Examples.failsClosedUnion_lawful
#print axioms K8sAuthz.Examples.failsClosedUnion_enforcement
#print axioms K8sAuthz.Examples.failsClosedUnion_forward
#print axioms K8sAuthz.Examples.toyStrictUnion_selfEvaluationSafe
#print axioms K8sAuthz.Examples.unionOfThreeMembers_new
#print axioms K8sAuthz.Examples.alwaysNoOpinionMember_evaluatesByTranslation
#print axioms K8sAuthz.Examples.denyEverythingMember_evaluatesByTranslation
#print axioms K8sAuthz.Examples.unionOfThreeMembers_namedCorresponds
#print axioms K8sAuthz.Examples.unionOfThreeMembers_authorize
#print axioms K8sAuthz.Examples.unionOfThreeMembers_conditionsAwareAuthorize
#print axioms K8sAuthz.Examples.unionOfThreeMembers_conditionsAwareAuthorize_decision
#print axioms K8sAuthz.Examples.unionOfThreeMembers_evaluateConditions
#print axioms K8sAuthz.Examples.unionOfThreeMembers_corresponds
#print axioms K8sAuthz.Examples.nestedUnionMembers_new
#print axioms K8sAuthz.Examples.nestedUnionMembers_namedCorresponds
#print axioms K8sAuthz.Examples.nestedUnionMembers_corresponds
#print axioms K8sAuthz.Examples.nestedUnionMembers_decisions

-- the Go union's theorems from the specification's (BridgeUnionTheorems)
#print axioms K8sAuthz.Bridge.membersNamesAreValid
#print axioms K8sAuthz.Bridge.authorize_eq_foldDown_of_lawful
#print axioms K8sAuthz.Bridge.authorize_notMorePermissive_of_sound
#print axioms K8sAuthz.Bridge.evaluateConditions_in_possibleDecisions
#print axioms K8sAuthz.Bridge.allowed_is_full_allow_of_sound
#print axioms K8sAuthz.Bridge.decision_is_full_of_lawful
#print axioms K8sAuthz.Bridge.possibleDecisions_partiallyEvaluate
#print axioms K8sAuthz.Bridge.wellFormed_conditionsAwareAuthorize
#print axioms K8sAuthz.Bridge.partiallyEvaluate_is_full_of_lawful
#print axioms K8sAuthz.Examples.any_everyConditionTrue
#print axioms K8sAuthz.Examples.conditionalMember_corresponds
#print axioms K8sAuthz.Examples.unionOfThreeMembers_lawful
#print axioms K8sAuthz.Examples.unionOfThreeMembers_unionFull
#print axioms K8sAuthz.Examples.unionOfThreeMembers_unionDomain
#print axioms K8sAuthz.Examples.unionOfThreeMembers_authorize_eq_foldDown
#print axioms K8sAuthz.Examples.unionOfThreeMembers_authorize_notMorePermissive
#print axioms K8sAuthz.Examples.unionOfThreeMembers_evaluateConditions_in_possibleDecisions
#print axioms K8sAuthz.Examples.unionOfThreeMembers_allowed_is_full

/-! Environment audit: the same questions asked of the compiled environment instead of the source
text, so that a spelling of an import, a proof or an axiom that the text step does not know is still
seen. It sees only constants: an anonymous `example` is covered by the text step and the build log
(`declaration uses sorry`), and metaprogramming (`elab`, `macro`, `run_cmd`, `set_option debug.*`)
by the text step's ban on it; a declaration that skipped the kernel by the kernel replay
(`lean/scripts/KernelReplay.lean`). `scripts/check.sh` runs
this file with an import of every module under `lean/K8sAuthz` and `lean/CedarK8s` added, so that a
module nothing imports is audited too; it requires the summary line, no violation, as many
modules as there are files, and as many statements as `Proofs/Audit.lean` has lines. -/

open Lean Elab Command in
/-- Walks the compiled environment. For every declaration of a `K8sAuthz` or `CedarK8s` module:
it is not an `axiom`, and it depends on no axiom other than `propext`, `Classical.choice` and
`Quot.sound`. For every declaration of the mirror (`lean/mirror`, roots `authorizer`, `union`,
`webhook`, `encoding`, `filters`, `conditionsenforcer`, `cel`): the same, except for the mirror's
two named axioms about the CEL evaluator (`cel.oAuthor`, `cel.P_76_O3_builtin_agrees_with_author`,
see `lean/mirror/STATUS.md`). For the modules under `K8sAuthz.Spec`: they import only `K8sAuthz.Spec` modules;
they contain no proof (no theorem, and no definition or instance whose type is a proposition)
apart from the fields of the `Prop` structures; and every statement in them (a definition of type
`Prop` without parameters) is the type of a theorem outside `K8sAuthz.Spec`. -/
elab "#audit_own_declarations" : command => do
  let env ← getEnv
  let standard : Array Name := #[``propext, ``Classical.choice, ``Quot.sound]
  let mirrorRoots : Array Name := #[`authorizer, `union, `webhook, `encoding, `filters, `conditionsenforcer, `cel]
  let mirrorAxioms : Array Name := #[`cel.oAuthor, `cel.P_76_O3_builtin_agrees_with_author]
  let mut mirrorAudited : Nat := 0
  let mut audited : Nat := 0
  let mut statements : Nat := 0
  let mut violations : Array String := #[]
  let mut proved : NameSet := {}
  for (_, info) in env.constants.map₁.toList do
    if let .thmInfo theoremInfo := info then
      if let .const statement _ := theoremInfo.type then proved := proved.insert statement
  for (name, info) in env.constants.map₁.toList do
    let some index := env.getModuleIdxFor? name | continue
    let module := env.header.moduleNames[index.toNat]!
    if mirrorRoots.contains module.getRoot then
      mirrorAudited := mirrorAudited + 1
      if let .axiomInfo _ := info then
        unless mirrorAxioms.contains name do
          violations := violations.push s!"{name} is an axiom, declared in the mirror module {module}"
      for dependency in ← liftCoreM (collectAxioms name) do
        unless standard.contains dependency || mirrorAxioms.contains dependency do
          violations := violations.push s!"{name} (mirror) depends on the axiom {dependency}"
      continue
    unless module.getRoot == `K8sAuthz || module.getRoot == `CedarK8s do continue
    audited := audited + 1
    if let .axiomInfo _ := info then
      violations := violations.push s!"{name} is an axiom, declared in {module}"
    for dependency in ← liftCoreM (collectAxioms name) do
      unless standard.contains dependency do
        violations := violations.push s!"{name} depends on the axiom {dependency}"
    if (`K8sAuthz.Spec).isPrefixOf module then
      let userWritten := (← liftCoreM (findDeclarationRanges? name)).isSome
      let isField := match name with
        | .str parent field =>
          isStructure env parent && (getStructureFields env parent).contains (Name.mkSimple field)
        | _ => false
      if userWritten && !isField then
        let isProof ← match info with
          | .thmInfo _ => pure true
          | .defnInfo definition => liftTermElabM (Meta.isProp definition.type)
          | .opaqueInfo definition => liftTermElabM (Meta.isProp definition.type)
          | _ => pure false
        if isProof then
          violations := violations.push s!"{name} is a proof under Spec ({module})"
        if let .defnInfo definition := info then
          if definition.type.isProp then
            statements := statements + 1
            unless proved.contains name do
              violations := violations.push s!"statement {name} is not the type of any theorem"
  let mut specModules : Nat := 0
  let mut ownModules : Nat := 0
  let mut mirrorModules : Nat := 0
  for index in [0:env.header.moduleNames.size] do
    let module := env.header.moduleNames[index]!
    if module.getRoot == `K8sAuthz || module.getRoot == `CedarK8s then ownModules := ownModules + 1
    if mirrorRoots.contains module.getRoot then mirrorModules := mirrorModules + 1
    if (`K8sAuthz.Spec).isPrefixOf module then
      specModules := specModules + 1
      for imported in env.header.moduleData[index]!.imports do
        unless (`K8sAuthz.Spec).isPrefixOf imported.module || imported.module == `Init do
          violations := violations.push s!"{module} imports {imported.module}"
  logInfo m!"environment audit: {audited} declarations in {ownModules} modules of K8sAuthz and CedarK8s, {mirrorAudited} declarations in {mirrorModules} modules of the mirror, {specModules} modules under K8sAuthz.Spec, {statements} statements, {violations.size} violations"
  for violation in violations do
    logError m!"environment audit violation: {violation}"

#audit_own_declarations


/-! CedarK8s: every proof named in `CedarK8s/Proofs/Audit.lean`, and every theorem under `CedarK8s/Examples/`
(`scripts/check.sh` checks that none is missing). Statements are in `lean/CedarK8s/Spec`. -/
#print axioms CedarK8s.Adapter.residualPolicies_equivalent
#print axioms CedarK8s.conditionOf_carries_policy
#print axioms CedarK8s.fullDecision_le_isAuthorized
#print axioms CedarK8s.fullDecision_eq_isAuthorized_of_no_erroring_forbid
#print axioms CedarK8s.cedarAuthorizer_sound
#print axioms CedarK8s.cedarAuthorizer_lawful
#print axioms CedarK8s.cedarAuthorizer_guarded
#print axioms CedarK8s.staticConditionResult_agrees
#print axioms CedarK8s.cedar_selfEvaluationAgrees
#print axioms CedarK8s.cedarPartialEvaluationSafe
#print axioms CedarK8s.cedar_partialEvaluation_exact
#print axioms CedarK8s.cedar_partialEvaluation_allowSound
#print axioms CedarK8s.erroring_forbid_is_deny_at_authorization
#print axioms CedarK8s.erroring_deny_condition_is_deny_at_evaluation
#print axioms CedarK8s.partial_evaluation_failure_is_deny
#print axioms CedarK8s.out_of_scope_is_noOpinion
#print axioms CedarK8s.unbuildable_data_fails_closed
#print axioms CedarK8s.conditionOutcome_independent_of_action
#print axioms CedarK8s.cedar_enforcement_forward
#print axioms CedarK8s.cedar_enforcement_exact
#print axioms CedarK8s.cedarUnionMember_is
#print axioms CedarK8s.cedar_union_sound
#print axioms CedarK8s.cedar_union_lawful
-- examples (non-vacuity)
#print axioms CedarK8s.Examples.EndToEnd.consistent_iff
#print axioms CedarK8s.Examples.EndToEnd.domain_of_inDomain
#print axioms CedarK8s.Examples.toyConfiguration_conditionLimit
#print axioms CedarK8s.Examples.table_does_not_mention_action
#print axioms CedarK8s.Examples.table_encoded
#print axioms CedarK8s.Examples.table_encodable
#print axioms CedarK8s.Examples.toyConcrete
#print axioms CedarK8s.Examples.static_of_table
#print axioms CedarK8s.Examples.effect_beq_permit_forbid
#print axioms CedarK8s.Examples.effect_beq_forbid_permit
#print axioms CedarK8s.Examples.effect_beq_forbid_forbid
#print axioms CedarK8s.Examples.effect_beq_permit_permit
#print axioms CedarK8s.Examples.mem_table_forbidTrue
#print axioms CedarK8s.Examples.effect_forbidTrue
#print axioms CedarK8s.Examples.isFalse_forbidTrue
#print axioms CedarK8s.Examples.static_forbidTrue
#print axioms CedarK8s.Examples.outcome_forbidTrue
#print axioms CedarK8s.Examples.mem_table_forbidFalse
#print axioms CedarK8s.Examples.effect_forbidFalse
#print axioms CedarK8s.Examples.isFalse_forbidFalse
#print axioms CedarK8s.Examples.static_forbidFalse
#print axioms CedarK8s.Examples.outcome_forbidFalse
#print axioms CedarK8s.Examples.mem_table_forbidError
#print axioms CedarK8s.Examples.effect_forbidError
#print axioms CedarK8s.Examples.isFalse_forbidError
#print axioms CedarK8s.Examples.static_forbidError
#print axioms CedarK8s.Examples.outcome_forbidError
#print axioms CedarK8s.Examples.mem_table_forbidOpenTrue
#print axioms CedarK8s.Examples.effect_forbidOpenTrue
#print axioms CedarK8s.Examples.isFalse_forbidOpenTrue
#print axioms CedarK8s.Examples.static_forbidOpenTrue
#print axioms CedarK8s.Examples.outcome_forbidOpenTrue
#print axioms CedarK8s.Examples.mem_table_forbidOpenFalse
#print axioms CedarK8s.Examples.effect_forbidOpenFalse
#print axioms CedarK8s.Examples.isFalse_forbidOpenFalse
#print axioms CedarK8s.Examples.static_forbidOpenFalse
#print axioms CedarK8s.Examples.outcome_forbidOpenFalse
#print axioms CedarK8s.Examples.mem_table_forbidOpenError
#print axioms CedarK8s.Examples.effect_forbidOpenError
#print axioms CedarK8s.Examples.isFalse_forbidOpenError
#print axioms CedarK8s.Examples.static_forbidOpenError
#print axioms CedarK8s.Examples.outcome_forbidOpenError
#print axioms CedarK8s.Examples.mem_table_permitTrue
#print axioms CedarK8s.Examples.effect_permitTrue
#print axioms CedarK8s.Examples.isFalse_permitTrue
#print axioms CedarK8s.Examples.static_permitTrue
#print axioms CedarK8s.Examples.outcome_permitTrue
#print axioms CedarK8s.Examples.mem_table_permitFalse
#print axioms CedarK8s.Examples.effect_permitFalse
#print axioms CedarK8s.Examples.isFalse_permitFalse
#print axioms CedarK8s.Examples.static_permitFalse
#print axioms CedarK8s.Examples.outcome_permitFalse
#print axioms CedarK8s.Examples.mem_table_permitError
#print axioms CedarK8s.Examples.effect_permitError
#print axioms CedarK8s.Examples.isFalse_permitError
#print axioms CedarK8s.Examples.static_permitError
#print axioms CedarK8s.Examples.outcome_permitError
#print axioms CedarK8s.Examples.mem_table_permitOpenTrue
#print axioms CedarK8s.Examples.effect_permitOpenTrue
#print axioms CedarK8s.Examples.isFalse_permitOpenTrue
#print axioms CedarK8s.Examples.static_permitOpenTrue
#print axioms CedarK8s.Examples.outcome_permitOpenTrue
#print axioms CedarK8s.Examples.mem_table_permitOpenError
#print axioms CedarK8s.Examples.effect_permitOpenError
#print axioms CedarK8s.Examples.isFalse_permitOpenError
#print axioms CedarK8s.Examples.static_permitOpenError
#print axioms CedarK8s.Examples.outcome_permitOpenError
#print axioms CedarK8s.Examples.issues_allow
#print axioms CedarK8s.Examples.issues_deny_for_erroring_forbid
#print axioms CedarK8s.Examples.issues_deny_for_true_forbid
#print axioms CedarK8s.Examples.issues_noOpinion
#print axioms CedarK8s.Examples.issues_noOpinion_for_no_policy
#print axioms CedarK8s.Examples.issues_noOpinion_for_erroring_permit
#print axioms CedarK8s.Examples.issues_conditionsMap_that_denies
#print axioms CedarK8s.Examples.issues_conditionsMap_that_allows
#print axioms CedarK8s.Examples.issues_conditionsMap_that_has_no_opinion
#print axioms CedarK8s.Examples.evaluation_of_erroring_forbid_denies
#print axioms CedarK8s.Examples.issues_deny_over_the_limit
#print axioms CedarK8s.Examples.not_mem_table_forbidUnencodable
#print axioms CedarK8s.Examples.not_mem_table_permitUnencodable
#print axioms CedarK8s.Examples.effect_forbidUnencodable
#print axioms CedarK8s.Examples.effect_permitUnencodable
#print axioms CedarK8s.Examples.isFalse_forbidUnencodable
#print axioms CedarK8s.Examples.isFalse_permitUnencodable
#print axioms CedarK8s.Examples.static_forbidUnencodable
#print axioms CedarK8s.Examples.static_permitUnencodable
#print axioms CedarK8s.Examples.issues_deny_for_unencodable_forbid
#print axioms CedarK8s.Examples.issues_noOpinion_for_unencodable_permit
#print axioms CedarK8s.Examples.issues_allow_next_to_erroring_permit
#print axioms CedarK8s.Examples.condition_of_forbidOpenTrue
#print axioms CedarK8s.Examples.domain_inhabited

-- reads (Spec/Selectors.lean, Spec/Reads.lean, CedarK8s/Spec/Reads.lean)
#print axioms K8sAuthz.selectors_only_narrow
#print axioms K8sAuthz.exactMatch_is_named
#print axioms K8sAuthz.selectionOfKeptRequirements_coversAll
#print axioms K8sAuthz.read_served_isSubset
#print axioms K8sAuthz.read_served_isSubsetOfReturned
#print axioms K8sAuthz.read_deny_isVisible
#print axioms K8sAuthz.readDecision_allow_iff
#print axioms K8sAuthz.readDecision_noAnswer_neverAllows
#print axioms K8sAuthz.readDecision_deny_of_forbid
#print axioms K8sAuthz.readDecision_noOpinion_iff
#print axioms CedarK8s.write_issued_unchanged
#print axioms CedarK8s.read_is_unconditional
#print axioms CedarK8s.readOfUnconditional_is_itself
#print axioms CedarK8s.cedar_read_noAnswer_neverAllows
#print axioms CedarK8s.cedar_read_openForbid_isDeny
#print axioms CedarK8s.cedar_read_noOpenForbid_neverDenies
#print axioms CedarK8s.cedar_read_served_isSubset
#print axioms CedarK8s.cedar_read_deny_isVisible
#print axioms CedarK8s.cedar_union_read_served_isSubset
#print axioms CedarK8s.cedar_read_served_isSubsetOfReturned
#print axioms K8sAuthz.Examples.readWorld_readConsistencyEstablished
#print axioms CedarK8s.oracleSound_of_no_reads
#print axioms K8sAuthz.Examples.readAuthorizer_sound
#print axioms CedarK8s.Examples.Reads.consistent_iff
#print axioms CedarK8s.Examples.Reads.oracleSound_of_silent
