# Blind review of the Lean spec implementation: common part of every brief

You are an independent reviewer. You have not seen the author's reasoning. Do not trust claims in
doc comments, commit messages or documents: check them against the code.

## Read only

Do not modify, commit or push anything in any repository or worktree. Experiments go in scratch
copies under `$KIROCREW_SCRATCH`. The Kubernetes checkout is read-only.

Do NOT read these, they contain earlier reviews and the author's answers:
`docs/reviews/lean-spec-update/reviews/`, `docs/reviews/lean-spec-update/WORK_LOG.md`,
`docs/reviews/lean-spec-update/mutations/README.md` and `results.log`, and anything under
`/local/home/luxask/code/wt/kca-review/` other than the files named in your brief.

## What is under review

Repository `luxas/kubernetes-cedar-authorizer`, worktree
`/local/home/luxask/code/wt/kca-2-union-proofs` (branch `2-lean-union-proofs`, currently identical
to `2-lean-interface` at `e4778d8`). The work is the commit range `f3e11b1..e4778d8`
(`git log --oneline f3e11b1..e4778d8`). The last commit, `e4778d8`, has had no review at all.

- `lean/K8sAuthz/Spec/`: data types, reference functions and every statement (a `Prop`).
- `lean/K8sAuthz/Proofs/`: proofs; `Proofs/Audit.lean` ties each statement to its proof.
- `lean/K8sAuthz/Examples/`: instances and counterexamples.
- `lean/K8sAuthz/Bridge.lean`, `BridgePartialEvaluation.lean`: relation to `lean/mirror`, a
  hand-written Lean model of the Go code (verbatim vendored, not under review itself).
- `scripts/check.sh`, `lean/scripts/Axioms.lean`: the checks.
- `docs/properties.md`, `PLAN.md` section 3.1, `docs/interface.md`.

The owner's decisions are in `/local/home/luxask/code/wt/kca-review/REVIEW_FEEDBACK.md` (entries
F-1 to F-16, the user's words are quoted). The plan that was to be implemented is
`/local/home/luxask/code/wt/kca-review/UPDATE_PLAN.md`.

## Environment

- `export PATH="$HOME/.elan/bin:$PATH"`; Lean v4.36.0 (`lean/lean-toolchain`).
- The worktree is built. `cd lean && lake build K8sAuthz` takes about a minute when warm.
- A scratch copy of only `lean/K8sAuthz/{Spec,Proofs,Examples}` builds without the mirror with
  the `lakefile.toml` and `lean-toolchain` from `docs/reviews/lean-spec-update/mutations/`
  (library `K8sAuthz`, `globs = ["K8sAuthz.+"]`). For the bridge copy the whole `lean/` directory
  including `.lake` (325 MB).
- `scripts/check.sh` (about 75 s, needs cargo) writes `docs/status.md`; run it only on a copy.
- Go source: `/local/home/luxask/code/kubernetes`, branch `impl-conditional-authz-review`
  (checked out), packages under `staging/src/k8s.io/apiserver/pkg/authorization/` (`authorizer`,
  `union`), the enforcer under `staging/src/k8s.io/apiserver/pkg/admission/plugin/authorizer/`,
  the filter under `staging/src/k8s.io/apiserver/pkg/endpoints/filters/`. KEP text: `review/kep.md`
  in that checkout.
- Never wait on a process with `pgrep -f`; run builds in the foreground.
- The MCP server `chorus` may fail to start; it is not needed.

## Report format

Findings ranked BLOCKER, MAJOR, MINOR. Each finding: file and line, what is wrong, a concrete
witness (an input, a compiled scratch file, or a command with its output), and a one-line fix
suggestion. Say "by reading" when you did not compile or run the witness. Then a section "what
was checked and what was not". After the findings are written, read
`docs/reviews/lean-spec-update/FOLLOWUPS.md` and mark each finding "recorded as <id>" or "not
recorded". Keep the report under 300 lines. Reply with the report path and the count per rank.
