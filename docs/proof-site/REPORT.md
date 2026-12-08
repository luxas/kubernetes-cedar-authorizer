# Proof site: report

Branch `viz-proofs`, on top of `2-lean-interface`. Everything is under `docs/proof-site/` plus two lines in
`.gitignore`. No theorem file is edited by this branch.

Revision of 2026-12-08: the three `K8sAuthz` chapters and the hypotheses chapter were redone for the rewritten spec
(`lean/K8sAuthz/Spec`, `Proofs`, `Examples`; see `docs/reviews/lean-spec-update/`). Numbers below are from that build
unless a line says otherwise.

## What was built

A static site, `docs/proof-site/_out/index.html`, with three parts:

| Part | Path in `_out/` | Source |
|---|---|---|
| Verso Blueprint site: one chapter per layer, 324 nodes, interactive dependency graph, progress summary | `blueprint/index.html` (`blueprint/Dependency-Graph/`, `blueprint/Blueprint-Summary/`) | hand-written chapters in `ProofSite/Chapters/*.lean`, rendered by Verso Blueprint |
| Facts page: declaration counts per module, `sorry`, axioms per theorem, node coverage | `facts.html` | generated: `tools/Facts.lean` + `tools/site_extras.py` |
| Our own dependency graph coloured by status (SVG, DOT, text rendering) and the landing page | `graph.svg`, `graph.dot`, `graph.txt`, `index.html` | generated: `tools/site_extras.py` |

Chapters: Layer 1 decisions, conditions, evaluation and the authorizer contract (`Spec/Decision`, `ConditionsMap`,
`ConditionsAwareDecision`, `Evaluate`, `Authorizer`), Layer 2 union, enforcement, examples and counterexamples
(`Spec/Union`, `Spec/Enforcement`, `Examples/NonVacuity`, `Examples/Counterexamples`), Layer 3 bridge to the mirror (`Bridge`, `BridgePartialEvaluation`),
Layer 4 mirror (`lean/mirror`), Layer 5 Cedar (`CedarK8s` adapter and upstream `Cedar.Thm.*` theorems, PLAN C-1..C-9),
and a Hypotheses and known gaps chapter.

Each node has: the Lean declaration it names (resolved in the compiled environment), an informal sentence, a status tag
(`proved`, `bridged`, `definition`, `hypothesis`, `axiom`, `negative`, `not-mechanised`), and tags for the PLAN theorem id
(A-1..A-9) and KEP property (`P-n`). A statement of the spec is a `Prop` under `Spec/` with its proof under `Proofs/`;
its node is tagged `statement` and names both, `(lean := "K8sAuthz.UnionLawful, K8sAuthz.union_lawful")`, so the
statement's dependencies and the proof's are both drawn. Dependency edges are inferred by Verso Blueprint
(`autoDeps`) from the statement and proof terms: 1694 edges, none drawn by hand except the `{uses ...}` mentions in the
text. Hypotheses (A-5 `ConsistencyEstablished`, A-7 `StatusAgreement`, L6 `EvaluateConditionsSnapshotIndependent`,
`P_68_enforcer_runs`, ...) and gaps (Go partial evaluation GO-1, validation and limits, union domain as a conjunction,
mirror union/webhook/enforcer not equated to the spec, error text, Cedar C-1..C-9, trusted object-to-record conversion)
are separate, coloured nodes.

Node counts by status (from `facts.html`): proved 141, definition 106, negative 34, not-mechanised 17, hypothesis 11,
bridged 12, axiom 3.

## Tool choice

**Verso Blueprint worked with Lean v4.36.0; no fallback was needed.** It is not part of `leanprover/verso`; it is the
separate repo `leanprover/verso-blueprint`. It has no release tags, but a branch `v4.36.0` (commit `17844f7c`) pinned to
Verso `v4.36.0`, which matches this repo's toolchain. Time to a first rendered page: about 10 minutes, most of it Lake
building Verso and working around the host's old glibc (see "Environment workaround" below).

### Environment workaround (host-specific)

This devbox has glibc 2.26. The toolchain's bundled `clang` needs glibc >= 2.29 and fails with
`GLIBC_2.29 not found`, which breaks the C compilation of Verso's precompiled libraries. `build.sh` detects that and sets
`LEAN_CC=gcc LEAN_AR=ar LIBRARY_PATH=<dir of symlinks to the toolchain's static libc++/libc++abi/libgmp/libuv>`
(the shared libc++ also needs the newer glibc). On a host where `clang` runs, none of this applies.

## How to rebuild

```
docs/proof-site/build.sh          # needs network on first run; revisions pinned in lake-manifest.json
python3 -m http.server --bind 127.0.0.1 --directory docs/proof-site/_out 8000   # then open http://127.0.0.1:8000/
```

`build.sh` runs: `lake build K8sMirror K8sAuthz CedarK8s Cedar.Thm.TPE ProofSite`, `lake exe vbp build`, the facts
extractor (`lake env lean --run tools/Facts.lean <modules>`), and `tools/site_extras.py`. The site is a separate Lake
package (`require`s `../../lean` by path), so it cannot break `lake build` in `lean/`. `docs/proof-site/tools/check_serve.py .`
serves `_out/` in-process on 127.0.0.1 and fetches the main pages; nothing is deployed or exposed.

Verified:

* This revision: `build.sh` in the worktree (warm `.lake`), 81 s, rc 0,
  `nodes=324 edges=1694 theorems=561 sorry=0 unresolved=0`. Clean clone (`git clone -b viz-proofs`, no `.lake`
  anywhere) at an earlier state of the same commit: 348 s cold, rc 0, `nodes=318 edges=1614 theorems=556 sorry=0 unresolved=0`.
  The six commits below the tip keep the chapters of the old spec, so the site builds only at the tip.
* First version of the site (before the spec rewrite): clean clone of the branch (`git clone -b viz-proofs`, no `.lake`
  anywhere), `build.sh`: **318 s** wall clock cold (24 cores; includes building Cedar, Verso and the proofs), rc 0,
  `nodes=263 edges=505 theorems=523 sorry=0 unresolved=0`.
* The HTTP check returned 200 for `index.html` (1.9 KB), `facts.html` (47 KB), `graph.svg`, `graph.txt`,
  `blueprint/index.html` (158 KB), `blueprint/Dependency-Graph/`, `blueprint/Blueprint-Summary/`.
  Not checked: rendering in a real browser (none on this host), so the interactive graph JS is untested. `graph.svg`
  is dense (324 nodes, 1694 edges); it was not looked at as an image in this revision.
* **Rename check.** In the node `union_lawful` the proof name was changed to `K8sAuthz.union_lawful_renamed`, then in
  the node `union_sound` the statement name to `K8sAuthz.UnionSoundGone` (both reverted; run before the last
  regeneration of the chapters, so the line number has moved). `build.sh` failed each time:
  `error: ProofSite/Chapters/UnionEnforcement.lean:100:11: Label union_lawful: external Lean name 'K8sAuthz.union_lawful_renamed' could not be resolved in current namespace/open declarations`
  and the same for `'K8sAuthz.UnionSoundGone'`. So both names of a statement node are checked.
  This depends on `weak.verso.blueprint.externalCode.strictResolve true` in `lakefile.lean`; without it Verso only warns.
  A dangling `{uses "label"}` is also a build error ("Unknown Blueprint label").

## Environment and versions

Lean 4.36.0 (`611c117`), Lake 5.0.0, VersoBlueprint branch `v4.36.0` (`17844f7c`), verso `v4.36.0` (`6674cf83`),
subverso `verso-v4.36.0`, Cedar `7d6298b0` (cedar-spec pin), batteries `v4.36.0`, graphviz 2.30.1, Python 3.12.
`_out/versions.txt` records the same per build.

## Hand-written versus generated

| Hand-written | Generated |
|---|---|
| `ProofSite/Chapters/*.lean`: node labels, informal sentences, status/PLAN/KEP tags, groups | Dependency edges (Verso `autoDeps`) |
| `ProofSite/Blueprint.lean` (intro and legend) | Statement display, signatures, source links (Verso, from the compiled env) |
| `lakefile.lean`, `build.sh`, `tools/*` | `facts.json`, `facts.html` (counts, sorry, axioms), `graph.*`, `index.html`, `versions.txt` |

Mirror node sentences (`Chapters/Mirror.lean`) were drafted from the first sentences of the mirror theorems' own docstrings,
then committed as ordinary hand-editable text. The three `K8sAuthz` chapters (`Interface`, `UnionEnforcement`, `Bridge`)
were drafted the same way by `tools/draft_spec_chapters.py`: one node per public declaration under `Spec/`, the
examples and the headline bridge theorems, the sentence taken from the declaration's docstring, tags from a table in
that script. The script is not part of the build; running it again overwrites the three files. Tags `P-n` on spec nodes come from `docs/properties.md` where that file
names the theorem; on helper lemmas I left the KEP tag off rather than guess. Statuses are tags, not computed: a node tagged
`proved` is checked to have no `sorry` only through `facts.html` (the page flags any `sorryAx`).

## How to add a node

1. Add to a chapter file:
   `:::theorem "my_label" (lean := "K8sAuthz.my_thm") (parent := "group_union") (tags := "proved, A-1, P-44")` followed by one
   informal sentence and `:::`. For a statement of the spec name both, statement first:
   `(lean := "K8sAuthz.MyStatement, K8sAuthz.my_statement")`. Use `:::definition` for definitions, omit `(lean := ...)`
   for a `not-mechanised` node. An underscore outside backticks starts emphasis, so put names in backticks.
2. If the declaration lives in a module the chapter does not import, add an `import` line to that chapter.
3. Optionally mention `{uses "other_label"}[]` in the text for an extra edge; dependencies on other nodes are otherwise
   inferred, but only on nodes that are declared earlier in the same chapter or in a chapter this one imports
   (`UnionEnforcement`, `Bridge` and `Hypotheses` import the earlier `K8sAuthz` chapters for that reason).
4. `./build.sh`. A misspelt Lean name or label fails the build.

## Coverage (from `facts.html`; theorems = user-written, i.e. with a declaration range)

| Layer | Theorems in Lean | With a node | `sorry` |
|---|---|---|---|
| `K8sAuthz` (spec, proofs, examples, bridge) | 187 | 78 | 0 |
| `CedarK8s` | 0 (2 defs, adapter only) | 2 defs | 0 |
| `lean/mirror` | 374 | 104 | 0 |
| Cedar upstream (not counted above) | 5 referenced | 5 | 0 |

Every statement under `Spec/` (37, each with its proof), every theorem under `Examples/` and the headline bridge theorems
have a node; so do all theorems named in `docs/properties.md`.
Uncovered: helper lemmas and the projections of `Sound`, `Lawful`, `Guarded` (109 in K8sAuthz, listed on `facts.html`) and about 270 mirror theorems (the full per-module table
is on `facts.html`). Mirror coverage is about 28 %: only the theorems named after a KEP property that carries an A-/S-/L-/G-
claim, the end-to-end safety theorems, the negative ones and the encoding round trips are nodes.

Count differences, all explained by the extractor:

* K8sAuthz 187 here versus 171 in `docs/status.md`: `status.md` greps `^theorem`; Lean also treats the 16 projections of
  the `Prop` structures `Sound` (8), `Lawful` (5) and `Guarded` (3) as theorems. Checked by listing them from `facts.json`.
* Mirror 374 here versus 347 in `lean/mirror/STATUS.md`: not reconciled. Likely other declaration forms the grep misses
  (for example `theorem` inside `mutual` blocks or after attributes on a separate line). Not investigated.
* 0 `sorry`: no declaration in the extracted modules depends on `sorryAx`. This agrees with `scripts/check.sh`.
* Axioms per theorem are on `facts.html`; every theorem row (the two axiom rows list themselves) uses only propext, Classical.choice, Quot.sound (not diffed line by line against `docs/status.md`). The mirror's two own axioms
  (`cel.oAuthor`, `cel.P_76_O3_builtin_agrees_with_author`) are nodes tagged `axiom`; no extracted theorem depends on them.

## Limitations

* Status tags are authored, not derived. A wrong tag (for example `proved` on a theorem that is really a hypothesis)
  would not fail the build; only a missing name or a `sorry` is detected.
* `negative` for mirror nodes is decided by a name/docstring heuristic in the one-off generator; a few borderline cases
  (for example `P_42_New_accepts_non_DNS1123`, `P_20_chain_earlier_allow_wins`) are tagged negative because the docstring
  says the naive property does not hold. Worth a human skim.
* Verso's own proof-status colouring (green/blue) describes Lean completeness, not our `hypothesis`/`negative` notions;
  those only appear as tags and in `graph.svg`.
* `not-mechanised` nodes show up as "ready/incomplete" in Verso's progress summary, which is accurate but reads like a TODO list.
* The chapter slugs in the blueprint URLs are long because they derive from the chapter titles.
* The Mirror and Cedar chapters import no other chapter, so no dependency between them and the `K8sAuthz` chapters is
  inferred; only the `{uses ...}` mentions in their text give such edges.
* The edge direction in `graph.svg` is dependency to dependent (an arrow from `authorizer` to `guard` means `guard` uses
  `Authorizer`); dashed edges are proof-only dependencies.
* The Verso interactive graph needs a browser with JavaScript; only the static HTML was fetched, not rendered.

## Skipped

* Mirror theorems beyond the 104 headline nodes; helper lemmas of `Proofs/` and of the bridge (listed, not drawn).
* PDF output (needs `lualatex`), source-document PDFs, bibliography page, grouping by author/owner metadata.
* Reconciling 374 versus 347 mirror theorems; viewing the site in a real browser; any deployment.
* A CI hook. `build.sh` is not wired into `scripts/check.sh`.
* Per-theorem line links back to the repository (Verso's automatic GitHub source links need a GitHub `origin` and a pushed commit).
