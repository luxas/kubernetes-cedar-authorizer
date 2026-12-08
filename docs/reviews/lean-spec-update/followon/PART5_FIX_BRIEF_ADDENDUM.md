# Addendum to PART5_FIX_BRIEF.md: findings of a second reviewer (part 1 mutation review)

Same rules as the brief. Scratch of this reviewer (read only):
`/home/luxask/.kiro/crew/scratch/c320b947/mutrev` (`muts.py` has the exact edits by id; `w/nv.lean`,
`w/nv2.lean` instances; `w/probe*.lean`, `w/ev1.lean`, `w/ev2.lean` witnesses). For each item, as
before, show that the addition fails under the named mutation.

9. **`evaluateErrorCount` is unpinned** (mutations M10, M11, M12, M13, M13b): add a statement in
   `Spec/Evaluate.lean` that relates it to partial evaluation with a total function: for
   `evaluateConditionFn`, `(m.partiallyEvaluateWithErrorCount (fun c => (evaluateConditionFn c).toConditionEvaluationResult)).2
   = m.evaluateErrorCount evaluateConditionFn` (check that it is true; if not, find the true form).
   Together with your item 2 this ties the three error counts. (The bridge side is done by
   someone else.)
10. **The Deny half of `containsUnconditionalAllowOrDeny` is not pinned in the spec** (mutation
    M18): an example union with an unconditional Deny member followed by `toyMember`, shown
    `Lawful` by `union_lawful`, with `decide` examples that its issued decision is the unconditional
    Deny (the builder stops after it). Also the same with an unconditional Allow first (`w/nv.lean`).
11. **`Decision.rank`** (mutation M34 swaps the ranks of Deny and NoOpinion, all green): an example
    authorizer whose `authorize` is NoOpinion while its folded-down decision is Deny, with a proof
    that it is not `Sound` for any `full` (it violates `authorizeNotMorePermissive`), and one whose
    `authorize` is Deny while the folded-down decision is NoOpinion, which satisfies that clause.
12. **The clamp in `served`** (mutation M82, drop `guard` from the conditional branch, green after
    two lines of repair): an example of an authorizer that is not `Sound` and evaluates a decision
    whose possible decisions exclude Allow to Allow, with `served = false` by `decide` (the clamp is
    what makes it false).
13. **Examples of map partial evaluation that shrinks** (finding m-1, m-6c): a map with a false and an
    unevaluatable Deny condition, partially evaluated to a map with only the unevaluatable one; and
    a three-effect map in which an Allow condition errors or is false and that decides (so that a
    change of the Allow branch of `ConditionsMap.evaluate` or of partial evaluation fails an
    example, mutations M05, M07, M35, M37, M50).

Record in your report which of the reviewer's remaining items you did not do: unconsumed parts of
`plainRefinements` (M54, M55), `Guarded.unconditionalFailsClosed` (G2), the conditional conjunct of
`FailClosedIsDeny` (M84), `unionDomain []` (M76), the sublist clauses of `ConditionsMap.Refines`
(M16). They are recorded as follow-ups by someone else.
