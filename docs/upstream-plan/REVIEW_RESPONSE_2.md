# Response to PLAN_REVIEW_2.md (plan rev 4)

2026-12-15. Written for rev 3, then updated for rev 4 after the owner answered the open decisions. The answers override rev 3 and the conductor's earlier ruling where they differ.

Status words:
- **Accepted:** the plan changed as proposed.
- **Owner:** settled by an owner answer.
- **Open:** listed in plan section 8.
- **Partly:** a different solution, with the reason given.

Re-checked by me in scratch (scratch deleted afterwards):
- Finding 2: the 32-case cross-tab.
- Finding 13: the cvc5-off-`PATH` run and the swap mutant.
- Finding 14: `test_symcc` on the Cedar pin.
- Finding 7: the Cedar PR #2581 state, and `7-reads` built and tested on `ea938ca`.
- Finding 6: rustc 1.89 on `0543dde` and on `7-reads`@`ea938ca`.
- Finding 8: kind release dates.
- Finding 14: cvc5 1.4.1 assets.

1. **[blocker] PR 3 too big: Owner + Accepted.**
   - The server stays exactly as it is through PR 4. That covers axum, `axum_server` on `0.0.0.0:$PORT`, the TLS env, `/healthz` and `/readyz`, OpenTelemetry, `CEDAR_SCHEMA_FILE`, `CEDAR_POLICY_FILE`, the binary and the image.
   - PR 3c changes only the `/authorize` handler body and adds `/conditionsreview` and the opt-in counters.
   - Any rewrite and any env, binary or contract change is PR 5.
   - PR 3 is three PRs, each green, by `wc -l` sums of the files each one brings in:
     - 3a, generic core: ≈ 1,960 non-data lines.
     - 3b, Kubernetes builder and façade switch: ≈ 1,200.
     - 3c, handlers, wire, harness, flow: ≈ 2,000.
   - The old core stays compiled and tested through 3c, then PR 4 deletes it with the CEL code (≈ 6,500 lines). So no PR 3 part deletes much.
   - One question is open, Q1: the new builder needs a resource → entity-type mapping without a contract change. My recommendation is entity-type annotations in the schema.
2. **[blocker] 32-case table: Accepted.**
   - Parsed counts: allow 12, conditional 2, no_opinion 18.
   - The table becomes HTTP-level JSON in PR 1, so it spans the rewrite.
   - On 3c:
     - 6 live, non-vacuous cases (create, impersonate).
     - 12 ignored with a reason: 7 resource reads, 2 non-resource, 1 `*`, 2 constrained-impersonate.
     - 14 vacuous NoOpinion passes, counted separately: 10 resource reads, 2 non-resource, 1 `*`, 1 constrained-impersonate.
   - PR 6 makes 7 cases live and 10 non-vacuous. Five cases on non-resource, `*` and constrained-impersonate stay ignored or vacuous: a support loss, `FOLLOWUPS.md` 10.
   - The inputs and expected answers are unchanged. The fixture is translated to the new schema shape in 3c (data). The 4 conditional-detail checks move from `conditionsChain` to `conditionalDecision`, because the wire changes.
   - The runner fails if a case whose `holds_from` PR has been reached is still ignored.
3. **[major] Pending tests vs façade: Owner (narrow façade) + Accepted.**
   - The façade is exactly what the 18 tests need: `KubernetesAuthorizer::new(schema_text, policies, resource_types, condition_limit) -> Result`, plus `authorize`, `conditions_aware_authorize` and `evaluate_conditions`, over the final pure types.
   - The tests are rewritten once in PR 2: the struct-literal `CedarConfiguration` becomes `new(…)`, and `KubernetesEntityBuilder::new(…).is_err()` becomes `new(…).is_err()`.
   - Two `to_concrete().is_none()` asserts that the façade does not expose move to a 3b module test.
   - PR 2 implements the façade over the old code (≈ 180 lines). The tests are `#[ignore]` with a reason there, because they use the new schema shape. In 3b the façade is re-implemented on the new core (≈ 40 lines) and the only edit to the tests is deleting `#[ignore]`.
   - Low-hanging tests that hold unchanged through PR 3:
     - 4 HTTP contract tests.
     - The 15 in-file tests of the pure types, which land in PR 2.
     - `symcc_smoke`.
     - The 8 schema tests and the 8 old in-file tests (the old core stays until PR 4).
4. **[major] PR 2 image; Dockerfile owned by five PRs: Accepted.**
   - One owner per flow file (plan section 5). The Dockerfile is edited only by PR 0 (owner), PR 2 (paths) and PR 5 (hardening). cvc5 stays in the image throughout.
   - PR 2 checks `docker build .` and the PR 1 e2e.
   - Layout: the old code goes to `crates/legacy` (the façade in `kca-core` calls it), `main.rs` to `crates/webhook`.
   - `schema_gen` moves to `crates/schema/src/bin/` and stays.
5. **[major] Launch contract: Owner.**
   - Unchanged through PR 4. In PR 5 the binary and image keep their names, and `PORT` and `CEDAR_POLICY_FILE` stay as aliases (Q4 accepted).
   - The `local-docker` and probe issues move to PR 5 together with the loopback and mTLS work.
6. **[major] Rust floor: Owner.**
   - 1.89 from PR 0 (`rust-version`, CI matrix `[stable, 1.89]`, Dockerfile builder).
   - Measured: `0543dde` passes 17/17 on rustc 1.89.0, and `7-reads` on `ea938ca` builds with 1.89.0.
   - No later bump.
7. **[major] Cedar pin: Owner + Open (Q2).**
   - The pin is `ea938ca` (PR #2581 head, branch `stack/tpe-api-json-cli`).
   - Measured on `7-reads` with all Cedar entries on `ea938ca`: builds; `cargo test --workspace --no-fail-fast`: 181 passed, 1 failed, 1 ignored.
   - API change PR 3 must absorb, from `0810fcdf` (closed vs open `PartialRecord`): the principal's `extra` record in the partial input is now open, so `extra has "k"` is unknown. That breaks `username_uid_and_extra_are_principal_attributes_in_both_phases`.
   - Fix: write `absent` markers (the `40db247b` JSON format) for missing declared keys, in the partial input only. My naive try in the shared principal builder fixed that test but broke 3 concrete-path tests. It lands in 3b.
   - No other API change surfaced. The other `ea938ca` commits (Option dropped around attrs/tags/context, the public partial API) needed no source change in the `7-reads` crates.
   - Pin risk is stated in 6.4. Keeping the commit reachable (a push to your fork) is Q2.
8. **[major] PR 1 e2e: Owner + Accepted.**
   - CEL-only at first (owner: fine), with the reason given.
   - Cases grouped by policy set, with one restart per set (owner: fine for now; FOLLOWUPS 5).
   - Flake check: 5 runs. Read timeouts at 3 s go to FOLLOWUPS 3.
   - kind: v0.29.0, then v0.31.0 (release dates; inference).
   - The node image is rebuilt on every run (owner, Q2); caching is FOLLOWUPS 7.
   - The path filter covers every PR of the stack.
   - CEL removal: the `main.rs` CEL branch goes in 3c, where a set `AUTHORIZATION_RESPONSE_TYPE` only gives a warning (Q3 open: warn or refuse). The translation code (`cel.rs`, the `kube_invariants` CEL parts) is deleted in PR 4 with the old core. Tests that go: the 3 `cel` response-type cases of the HTTP table, in 3c. `cel.rs` has no live tests (its test module is commented out, `cel.rs:304`).
9. **[major] PR 5 mTLS flow: Accepted.** Listed in 5.2–5.4 and 6.8: `make certs` makes a CA and client certificate, the kubeconfig client certificate, the static pod CA env, `tcpSocket` probes, the harness, the README.
10. **[major] Unowned files: Accepted.** Plan section 4 places every file of `0543dde`, of `7-reads` outside the excluded trees, and every new file.
11. **[major] Scrub gate: Accepted.**
    - Regex in 7.2. Exclusions: `Cargo.lock` and `openapi-core-v1.json`.
    - The vector files are renamed to `reference_*`.
    - `GO-1` becomes the Kubernetes issue link.
    - A per-target `--list` count replaces the "running 0 tests" rule.
12. **[minor] `make demo` reads: Accepted.** In 3c to PR 5, command 5 prints `SKIPPED: reads return in PR 6`; PR 6 restores it.
13. **[minor] PR 0 checks: Accepted, re-checked.**
    - With cvc5 off `PATH`: exactly 2 tests fail (`symcc.rs:604`, `authorizer.rs:1128`).
    - The swap mutant passes and still returns `Some`.
    - PR 0 adds:
      - A `require_cvc5()` helper with a clear message.
      - Semantic assertions: the counterexample is evaluated with `cedar_policy::Authorizer`, and must Allow under the first set and Deny under the second.
      - A positive control: the third permit implies its own set.
      - The swapped direction.
    - I did not run `Authorizer` on the counterexample.
14. **[minor] cvc5 pin and a live cvc5 test: Accepted + Open (Q6).**
    - Recommended pin: 1.4.1 from PR 0 (both assets exist).
    - `symcc_smoke` needs cvc5 and is live in PR 0 to PR 5. The symcc tests take over in PR 6. On PR 0 to PR 2, `test_is_authorized` and the HTTP read cases also need cvc5.
    - I built the `test_symcc` body against `99a88d5`. On `ea938ca` the `kca-symcc` tests pass, but I did not rebuild that exact body there.
15. **[minor] Open decisions: Accepted.** Section 8 now holds only the open ones:
    - Q1: resource mapping without a contract change.
    - Q2: keeping the pin reachable.
    - Q3: CEL env on 3c–4.
    - Q4: `kca-symcc` before PR 6.
    - Q5: `legacy.json`.
    - Q6: cvc5 version.

    The other decisions the reviewer listed are settled by the owner: server and contract, names, landing 3c–5 (hold for a joint upstream merge), the guide, the floor, `schema_gen`, and hand-maintained data.
16. **[nit] Accepted.**
    - The `kind.yaml:1` comment is fixed.
    - Greenness: `cargo test` must pass per commit, the e2e per PR tip.
    - The PR 2 edit list is redone on `0543dde` as its first step.
    - Sections are numbered 1–9, with the decisions in section 8.

Not checked: `make kind`; Actions; the PR 2 move on `0543dde`; whether two Cedar sources can coexist in one lock; schema annotations at `ea938ca` (Q1); a full fix of the closed-record change; real diff sizes.
