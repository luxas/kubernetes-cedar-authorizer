# Brief U: the union bridge and the Go port's theorems

Read `/local/home/luxask/code/wt/kca-review/followon/PART5_COMMON.md` first; it is part of this brief.

Central question: **is it true that the mirror's union handler and the spec union give the same
answers, exactly under the stated premises, and do the restated Go-port theorems say what the
mirror's originals say?**

1. For each of the four method theorems in `BridgeUnion.lean`: does the statement say "translating
   the mirror's inputs and running the spec union gives the translation of the mirror's output,
   as an equality"? Is every premise needed (is the counterexample for it real: does it satisfy
   all other premises)? Is any premise stronger than necessary? Is any premise unsatisfiable or
   satisfiable only degenerately (for example `NamedCorresponds` with an empty list, or
   `IsDNS1123Subdomain` hypotheses that cannot hold together)? Is `Corresponds` the right notion
   (it has an `evaluateConditions` clause only on translated decisions; is that enough for the
   union, which passes the member a mirror decision)? Check `EvaluatesByTranslation` and
   `exists_corresponds_iff`.
2. Does the mirror model the Go code at the points the bridge depends on? Read
   `lean/mirror/union/union.lean` against `union.go` (and `conditionsunion.go` for the builder):
   `New`, the loops of `Authorize`, `ConditionsAwareAuthorize`, `EvaluateConditions`, the clamp,
   the routing by name. A difference here makes the bridge prove a fact about the wrong function.
3. Mutations, deterministic, on a full scratch copy of `lean/`: at least eight one-line semantic
   mutations of `lean/mirror/union/union.lean` (stop condition of each loop, the clamp, the
   failure decision on an unknown name, the non-union input of `EvaluateConditions`, the checks
   in `New`, the order of members) and at least four of `lean/K8sAuthz/Spec/Union.lean`. For each:
   which theorem of `BridgeUnion.lean` or `BridgeUnionTheorems.lean` breaks. Note that the
   mirror's own property files may break first and hide the bridge; build `K8sAuthz.BridgeUnion`
   with the property files' failures out of the way (for example by replacing the broken mirror
   proofs with `sorry` in the scratch copy only). **A mutation after which every bridge theorem
   still compiles is a finding.**
4. `BridgeUnionTheorems.lean`: for each theorem, compare with the mirror theorem it restates.
   Is it at least as strong where the premises overlap? Are its premises satisfiable together
   (is there an instance)? Is it proved from the spec theorem plus the bridge, as the file says?
   P-27 there (`partiallyEvaluate_is_full_of_lawful`) has many premises; build a scratch instance
   that satisfies all of them with a conditional decision, or show none exists.
5. The instances in `Examples/BridgeUnionExamples.lean`: do they exercise a conditional middle
   member and nesting as claimed? Do any hold for a degenerate reason (the request type is opaque
   and possibly empty; an instance quantified over an empty type says nothing)? Is there a way to
   make them non-vacuous, and is that recorded?

Write the report to `/local/home/luxask/code/wt/kca-review/followon/part5-round1-bridge.md`.
