# Repository rules

## Naming rule

ALWAYS use the exact name from the KEP and the Kubernetes Go code (`kubernetes` review branch
`impl-conditional-authz-review`, `review/kep.md` and the Go packages it names, for example
`ConditionsAwareDecision`, `ConditionsMap`, `PossibleDecisions`, `FailureDecision`,
`ContainsUnconditionalAllowOrDeny`, `AuthorizationConditionsReview`, `SubjectAccessReview`).
Never abbreviate or invent initialisms (no `Dec`, `DS`, `CAD`, `FD`, `PD`, `WF`, `ACR`, `SAR` ...).
New concepts that have no KEP or Go name get full English names. Where the KEP and the Go code
spell a name differently, use the Go spelling.

This applies to every declaration, field, module, file, and doc identifier we write. Theorem
labels and plan IDs (`A-1`..`A-9`, `S1`..`S4`, `L1`..`L4`, `G1`, `G2`, `D-n`, `R-n`, `T-n`, `P-n`)
are references and stay. Exceptions: `lean/mirror` (verbatim copy of upstream), Cedar's own
upstream identifiers (`Cedar.TPE`, `TpeResponse`, `PartialRecord`, ...), verbatim quotes of upstream
text, and the frozen records under `docs/reviews/` and `docs/legacy/`.

`scripts/check-names.sh` (run by `scripts/check.sh`) fails on a denylist of the abbreviations
that were removed. When you rename something, add the old abbreviation to its `DENY` table.
