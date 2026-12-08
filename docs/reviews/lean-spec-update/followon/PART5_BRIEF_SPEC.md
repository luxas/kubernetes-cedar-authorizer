# Brief S: the new spec statements, their strength, mutations and instances

Read `/local/home/luxask/code/wt/kca-review/followon/PART5_COMMON.md` first; it is part of this brief.

Central question: **are the new spec statements true for the right reasons, as strong as they
read, matched to the Go code where they claim to be, and pinned down by their definitions?**

1. For each new or changed definition and statement under `lean/K8sAuthz/Spec/` in
   `e4778d8..823bfb7`: does the formal statement say what its doc comment says? Vacuous,
   trivially true, weaker than it reads, a missing or superfluous premise? Try to refute
   suspicious ones in scratch. In particular:
   - `Sound.selfEvaluationAgrees`: does every existing instance of `Sound` (union, examples) still
     mean what it did? Is the clause satisfiable by a union whose members carry self-evaluating
     conditions?
   - `effectiveConditionEvaluationResult` against Go `evalCond` (`evaluate.go:122-131`), including
     a nil function and a condition whose own `Evaluate` errors.
   - `SoundOfPlain`, `LawfulOfPlainOn`: are the premises the weakest that give the conclusion, or
     can one be dropped? Do they allow an authorizer that is exact only on a domain and fails
     closed outside it?
   - `unaware` against Go `AuthorizerFunc` (`interfaces.go:133-145`); `LawfulOfUnaware`.
   - `servedWith`, `RequestEnforcementForward`, `RequestEnforcementExact`,
     `CommittedEnforcementForward`: do they use `ConsistencyEstablished`, `EvaluatorIsIssuer`,
     `CommittedIsValidated` for something, or would they hold without them? (Try dropping each.)
   - The decision-level `PartiallyEvaluatePossibleDecisions` (P-25), `PartiallyEvaluateGood`,
     `PartiallyEvaluateIdempotent` (P-31), `PartiallyEvaluateBooleanOrError` (P-28): compare with
     the KEP text (`review/kep.md`, search for P-25, P-28, P-31 and "idempot") and with the
     mirror's `P_25_monotone`, `P_28_total_is_full`, `P_31_idempotent`. Is anything the KEP or the
     mirror says missing (for example P-28's equality with full evaluation)?
2. Mutations, deterministic, at least 20, on a scratch copy of
   `lean/K8sAuthz/{Spec,Proofs,Examples}` (it builds without the mirror with the `lakefile.toml`
   and `lean-toolchain` in `docs/reviews/lean-spec-update/mutations/`): one-line semantic changes
   to `effectiveConditionEvaluationResult`, `unaware`, `servedWith`, `partiallyEvaluate` /
   `partiallyEvaluateChildren` / `buildUnion` / `addUntilUnconditionalAllowOrDeny`, and dropping a
   premise of each new statement. For each: which proofs stop compiling, and whether a statement
   or example becomes provably false (write the negation in scratch, or repair the broken proofs
   and see if everything is green). **A mutation after which every statement and example can be
   re-proved is a finding.**
3. Non-vacuity: for every new statement with premises, is there a compiled instance that
   satisfies all of them at once with non-trivial data (a conditional decision, a `full` that can
   be Deny, a non-trivial `Domain`, an evaluator that differs from the issuer)? List those without
   one and try to build one in scratch. A statement whose premises are unsatisfiable is a BLOCKER.
4. The counterexamples added in `Examples/Counterexamples.lean`: does each satisfy every premise
   but the one it claims to show necessary?
5. `scripts/check.sh` and the environment audit: introduce, on a full scratch copy, a `sorry`, an
   `axiom`, a `native_decide`, a theorem under `Spec/`, a statement without a proof and an import
   from `Spec/` to `Examples/`, each in the least visible spelling you can find (modules nothing
   imports, multi-line imports, data that carries a proof, `def ... : Prop`), and run `check.sh`.
   Report every one that passes.

Write the report to `/local/home/luxask/code/wt/kca-review/followon/part5-round1-spec.md`, with
one table of all mutations: definition, edit, what broke, whether a statement or example is
provably false under it.
