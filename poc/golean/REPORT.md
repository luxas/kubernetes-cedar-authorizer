# PoC: lowering the Kubernetes conditional-authorization Go code with golean

Branch `poc-golean` (worktree `/home/luxask/code/wt/kca-poc-golean`, from `0-skeleton`), never pushed.
Go source: `/home/luxask/code/kubernetes`, commit `2ee49d340c9` (an ancestor of `impl-conditional-authz-review`),
read through `git archive` only. golean: `oathtech/golean` @ `5f46f193b0f1c81562e170263c71cabf6db9cd44`.
Everything below was produced by `poc/golean/run.sh` (outputs in `poc/golean/results/`).
"**V**" marks a verified fact (I ran it, result file named); "**I**" marks inference.

## 1. Verdict

* golean does **not** translate Go into Lean definitions. It lowers a Go package to a typed JSON "wire", which a
  Lean decoder turns into an in-memory `GoCore` program that a Lean interpreter (`stepFn`) runs. (V; README,
  `CLAUDE.md`, `docs/cli.md`, and the artefacts below.) No `.lean` text is produced.
* Of the 6 requested K8s packages, **2 lowered and ran** (`authorizer`, `union`), and only with 3 small stubs for
  packages outside golean's reach. **4 did not lower** (`webhook`, `apis/authorization/v1/encoding.go`,
  `endpoints/filters`, `admission/.../conditionsenforcer`), each stopped by a hard wall in the dependency
  closure (protobuf `go:embed`, `encoding/json/jsontext`), not by the authorization logic itself. (V; `results/matrix.tsv`.)
* For the lowered code, differential runs against `go run` agree on **741/741** scenarios (authorizer) and **81/108**
  (union; the other 27 are refused, none disagree), and a deliberate mutation is caught (331 mismatches). (V.)
* A kernel-checked theorem about the lowered code exists (`native_decide`), but it says no more than the differential
  run, and an all-inputs proof is not reachable with what golean ships. (V for the theorem; I for the "not reachable" part.)
* Recommendation: **not worth continuing as a Go-to-Lean translation route; keep, at most, as a narrow differential
  tester.** Reasons in section 9.

## 2. What golean is and what it produces (V unless marked)

Pipeline: `tools/nativefrontend` (Go, `go/parser` + `go/types`) type-checks a package directory plus every
*case-local* import and emits `golean-native-v3` JSON. `GoLean/NativeToIR.lean` (`partial def decodeProgram`) decodes it
to `GoCore.Program`; `golean native-json-run` runs one named function with int/bool/pointer arguments and prints an
observation (`ok`/`panic`/`unsupported`/`fuel-out`...). The lowering "has no correctness theorem" (README, trust story);
it is validated against `go run` on golean's own corpus. Declarations the frontend cannot lower are *quarantined*
(stub, frontend still exits 0) and refuse only when called at run time.

Measured artefacts:

| input | wire size | funcs / methods / types | quarantined | frontend time |
|---|---|---|---|---|
| `smoke/` (36 wire declarations, my hand-written K8s-style package) | 544 KB | 31 / 5 / 5 | 1 (`goleanShimUnsupported`) | 0.14 s |
| real `authorizer` + 10 packages (stubs) | 8.0 MB | 439 / 634 / 133 | 168 (mostly `net/http`, `time`, `regexp` method stubs of std types) | ~1 s |
| real `union` + `authorizer` + 10 (stubs) | 8.7 MB | 471 / 641 / 138 | 170 | ~1 s |

The JSON is a typed AST with monomorphised generics (`sets.New[authorizer.Decision]`), compiler temporaries (`$c1148`)
and per-declaration `unsupported` stubs. It is not meant to be read. `Repr` is derived for GoCore, but there is no
`ToExpr` and no wire-to-`.lean` printer (I grepped `GoLean/GoCore/Syntax.lean`; V).

## 3. Reproduce

```
WORK=/some/scratch/dir poc/golean/run.sh all        # phases: setup smoke k8s diff proof mut all
```

`run.sh` clones golean at the pinned commit, installs go1.26.5 into `$WORK/gotc`, clones the Go source at the
pin (`scripts/setup-deps --only go`), builds the frontend and `lake build golean`, exports K8s `staging/src/k8s.io` + `vendor`
from the pinned K8s commit with `git archive`, and runs every step below. Nothing outside `$WORK` and
`poc/golean/results/` is touched.

Measured wall times on this box (24 cores, AL2 glibc 2.26, other jobs running concurrently; V from `$WORK` logs):
git clone golean 6 s; go1.26.5 download+unpack ~3 s; `setup-deps` (full Go clone) 27 s; frontend build 6 s;
**`lake build golean` 14 min cold** (10.5 min in an earlier uncontended run); then the whole pipeline (`run.sh all`), with the build
cached, took 2 min 34 s in the final run (matrix, 3 differential variants, proof 12 s, mutation).
Getting-started (README: `array-len-cap`) reproduced: frontend 0.06 s, run 0.06 s, value 6 (`results/getting-started.txt`).

Environment quirk, not a golean defect (V): this host's glibc is too old for Lean's bundled `clang`, so `run.sh`
sets `LEAN_CC=gcc LEAN_AR=ar`; that makes the final link miss the toolchain's `lib` dir, so `run.sh` relinks once with
`gcc ... -L<toolchain>/lib`. On a normal host neither is needed.

The run order in the last session was: `setup smoke k8s` (after fixing a missing `mkdir`), then `proof`, `mut`,
then a final `all` on the cached build (results in `results/` are from that final run). The cold build was done by an
earlier revision of the same script whose `setup` is unchanged.

## 4. How the K8s code was fed to golean (the workaround, V)

golean's frontend resolves only *case-local, dotless* import paths, refuses platform/version build constraints and
`//go:` directives, and does not read `go.mod`/`vendor`. `stage.py` makes the real sources acceptable without
changing any logic:

1. copies the target package and the transitive closure of its non-stdlib imports (staging + `vendor/`) into a case dir;
2. rewrites **only import path strings** (`k8s.io/...` -> `k8s_io/...`, every `.` becomes `_`);
3. keeps exactly the files gc would compile for linux/amd64 go1.26 (`tools/matchfiles`, uses `go/build`), then deletes
   the now-vacuous `//go:build` / `// +build` lines and `//go:fix` hints that the frontend refuses by name.

Stubs (`stubs/`, listed by `stage.py` on every run). These are the only departures, all outside the authorization code:

| stubbed package | why | what the stub is | effect |
|---|---|---|---|
| `k8s.io/apimachinery/pkg/runtime` | real closure needs cbor, structured-merge-diff and `encoding/json/jsontext` (needs go1.27 / GOEXPERIMENT jsonv2; golean pins go1.26.5) | only `type Object interface{...}`, copied verbatim | none on authorization |
| `k8s.io/apimachinery/pkg/labels` | `regexp.MustCompile` package initialisers make golean refuse the whole export | `Requirement`/`Requirements` type declarations copied verbatim, no methods | none; authorizer only names the types |
| `k8s.io/apimachinery/pkg/util/validation` | same regexp problem | `IsDomainPrefixedKey`: rejects only the empty key; `IsDNS1123Subdomain`: always accepts | **semantic deviation**: ID/name validation is permissive. Identical on both sides of every differential run |
| `k8s.io/klog/v2` | present only for the `asis`/other-target tiers | no-op logger | none |

One optional source edit (`--fmt-w-to-v`, variants "wtov"/"B"): in `pkg/authorization/*` the verb `%w` in `fmt.Errorf`
is rewritten to `%v`, because golean's fmt model has no `%w`. It drops error wrapping only (4 call sites). Variant A
shows the result without it. `drivers/*.go` are my own int-in/int-out entry points (golean's CLI passes only
int/bool/pointer arguments); they are the only new code in those packages, and the same source is run by `go run`.

## 5. Feature-support matrix against the K8s code

### 5.1 Packages (V, `results/matrix.tsv`; "asis" = import rewrite + gc file selection only; "stub" = plus the stubs)

| target | closure (pkgs) | asis | stub | first diagnostic |
|---|---|---|---|---|
| `pkg/authorization/authorizer` (all 5 files; interfaces.go and conditionsmap.go cannot be lowered alone, `type-check: undefined: ConditionsAwareDecision`) | 41 / 11 | REFUSED | **WIRE (8.0 MB)** | asis: `encoding/json/jsontext` not available in go1.26.5 (via `sigs.k8s.io/structured-merge-diff`) |
| `pkg/authorization/union` | 42 / 12 | REFUSED | **WIRE (8.7 MB)** | same |
| `pkg/apis/authorization/v1` (encoding.go) | 66 / 59 | REFUSED | REFUSED | jsontext; with stubs: `klog.Logger` undefined (my klog stub is too small for this closure) and it imports generated protobuf `k8s.io/api/authorization/v1` |
| `plugin/pkg/authorizer/webhook` | 475 / 472 | REFUSED | REFUSED | `google.golang.org/protobuf/internal/editiondefaults`: `//go:embed editions_defaults.binpb` |
| `pkg/endpoints/filters` | 597 / 594 | REFUSED | REFUSED | same go:embed |
| `pkg/admission/plugin/authorizer/conditionsenforcer` | 768 / 765 | REFUSED | REFUSED | same go:embed |

Closure facts (V, count of staged packages importing): webhook/filters/enforcer pull 150-170 packages importing `reflect`,
~40-117 `net/http`, 12-15 `crypto/tls`, 34-39 `unsafe`, 40-50 `sync/atomic`, 11-12 `syscall`, 2 `os/exec`.

### 5.2 Language and library features (V: "ran" = executed by the Lean interpreter in a differential row)

| feature (where it is used in K8s) | result |
|---|---|
| named int enum with `iota`, `String()` switch (`Decision`) | **ran** |
| structs, value-receiver methods, struct copy, zero-value semantics (`ConditionsAwareDecision{}`) | **ran** |
| interfaces and dynamic dispatch (`Condition`, `Authorizer`; my fakes in union driver) | **ran** (54/54 `DriveAuthorize`) |
| slices, `append`, `slices.Clone`, `slices.ContainsFunc` + closure (source-through `slices`) | **ran** |
| maps (`union.New`), duplicate detection | **ran** |
| generics instantiated from source: `sets.Set[T]` (`New/Insert/Has/Len/UnsortedList/Clone/Delete`) | **ran** (monomorphised) |
| closures capturing locals (`makeFailClosedError`) | **ran** |
| `errors.New`, `fmt.Errorf`/`Sprintf` with `%s %d %q %v` | **ran** |
| `strings.Join`, `utilerrors.NewAggregate` (source-through) | **ran** |
| `nil` interface `context.Context` as a parameter | **ran** (driver passes `nil`) |
| `fmt.Errorf` with `%w` | **unsupported**: `verb %w is outside the modeled fmt subset (modeled: %d %x %s %v %+v %q %t %%)`. Hits `validateConditions`, `collectReasonsAndErrors`, `evaluate.go`. Variant A: 681/741 authorizer rows refused for this reason |
| `iter.Seq` / `iter.Seq2`, range-over-func (`ConditionsMap.{Deny,NoOpinion,Allow}Conditions`, `UnionedDecisions`, `PartiallyEvaluate*`, `collectReasonsAndErrors`, `unionAuthzHandler.EvaluateConditions`) | **unsupported**: `FR-23` / `FR-12`, per-declaration quarantine. 8 of 121 declarations of the authorizer package; 27 of 54 union `ConditionsAwareAuthorize` rows refused |
| `context.Background()` (any `context` function) | **unsupported**: `package "context" surface not modeled` |
| `errors.Is` | quarantined: `reflectlite.TypeOf` not modeled |
| `regexp` (package-level `MustCompile` in `validation`, `labels`, `content`) | **unsupported**, and kills the whole package export (`init-callee-unmodeled`, FR-22) |
| `reflect`, `encoding/json` (`field.ErrorMatcher`, `Error.ErrorBody`) | unsupported (out-of-language frontier) |
| `sort.StringSlice`, `net.IP`, `net/netip`, `sync/atomic.Bool`, `time.Time` methods, `net/http.Request` methods | declaration-only stubs; calls refuse |
| `//go:embed`, platform/version `//go:build`, `//go:fix`, dotted import paths | refused by name; the first two are worked around by `stage.py`, `go:embed` (protobuf) is not |
| goroutines, channels, `select`, `sync`, `defer`/`recover` | **not exercised** by the two lowered packages; unknown for webhook/filters/enforcer, which never lowered |

Whole-closure picture from golean's own `scripts/lower-diagnose` on the staged authorizer closure (V,
`results/lower-diagnose-authorizer-stub.txt`): 489 declarations in 11 packages, 473 (96.7%) lower; 0 export kills; the
16 refused have these causes (declaration counts per cause, overlapping): imported generic `iter.Seq`/`Seq2` 8,
methods of unmodeled std types (`sort.StringSlice`, `regexp`) 4, `reflect` 3, unmodeled std packages (`encoding/json`, `regexp`) 2. The authorizer package itself: 121 declarations, 113 lower, 8 refused (all iterators).

## 6. Differential runs (V; `results/diff-*-summary.txt`)

Each scenario is an `int`. The same staged source is run by `go run` (go1.26.5, GOPATH mode) and, after lowering, by
`golean native-json-run` (one process per scenario, 0.3 s each); the integer results are compared.

| run | what is exercised | rows | match | refused (`unsupported`) | mismatch |
|---|---|---|---|---|---|
| smoke `Drive` | enum/struct/switch/loop/error | 27 | 27 | 0 | 0 |
| authorizer, variant A (stubs only) | `ConditionsAwareDecisionConditionsMap`, `ConditionsMap.{PossibleDecisions,FailureDecision}`, `ConditionsAwareDecisionUnion.{Add,PossibleDecisions,FailureDecision,ContainsUnconditionalAllowOrDeny}` | 741 | 60 | 681 (all `%w`) | 0 |
| authorizer, variant B (`%w`->`%v`) | same | 741 = `DriveMap` 54 + `DriveUnion` 686 + `SumMap` 1 | **741** | 0 | 0 |
| union, variant B | `union.New`, `unionAuthzHandler.Authorize` (54 chains incl. duplicate names), `ConditionsAwareAuthorize` (54) | 108 | 81 | 27 (`collectReasonsAndErrors` iterator) | 0 |
| mutation: `len(allowConditions) > 0` -> `> 1`, lowered copy only, oracle of the unmutated source | non-vacuity | 741 | 410 | 0 | **331** |

Scenario coverage: `DriveMap` enumerates 0-2 deny/no-opinion/allow conditions plus a duplicate-ID flag; `DriveUnion`
enumerates all 7^3 leaf combinations (Allow, Deny, NoOpinion, four ConditionsMap shapes) with and without a duplicate
authorizer name. Compared quantities are the decision kind, `FailureDecision`, the bitmask of `PossibleDecisions`, and
reason length. **Not covered (I)**: `ToDecision` on unconditional outcomes (calls the quarantined `collectReasonsAndErrors`),
`Evaluate*`/`PartiallyEvaluate*` (iterators), reason/error *text*, and everything in webhook/filters/enforcer/encoding.
A `SumUnion` that folds all 686 scenarios into one golean run did not finish in 900 s although 686 separate runs take
about 3.5 min run one after another (I: cost growing with run length, for example heap growth; not investigated), so it is excluded from the check.
golean also reports `consulted 6 choice site(s); the observation is one member of a set` (map iteration order is modelled as
a choice). The compared outputs are order-independent masks, so the runs are insensitive to it. (V for the message, I for the reading.)

## 7. What a proof about the lowered code looks like, and what is missing

What I could do (V, `proof/PocProof.lean.in`, output `results/proof-output.txt`): embed the 8 MB wire as a string literal, decode it
with `GoLean.StrictJson.parseBytes` + `NativeToIR.decodeProgram`, and state

```lean
theorem lowered_DriveMap_5 : runInt "DriveMap" 5 = some 261 := by native_decide
-- depends on axioms: propext, Classical.choice, Quot.sound, lowered_DriveMap_5._native.native_decide.ax_1_1
```

(`DriveMap 5` = 2 deny + 1 no-opinion + 0 allow conditions: kind ConditionsMap 4*64 + FailureDecision Deny 0 + mask {Deny,NoOpinion}=5 -> 261.)
This is a kernel-checked statement *modulo trusting the compiler* (`Lean.ofReduceBool`), about the lowered K8s code, but it is
exactly one test case already covered by the differential run.

What a real proof needs and what is missing (V where read from source, I otherwise):

1. A closed `ProgramCtx`/`Program` term. `decodeProgram` is `partial` and there is no `ToExpr Program`/wire-to-Lean generator,
   so `Prefix`/`Finish` (`GoLean/GoCore/ExecutionStatement.lean`) and the 317 `stepFn_eqns` equations cannot be applied to
   the decoded program; the kernel cannot unfold it. Building such a generator is new work in golean.
2. Granularity: the interpreter steps at memory-operation level. `DriveMap 5` needs between 10 000 and 20 000 steps (fuel
   10 000 gives `fuel-out`, 20 000 gives `ok`; the smoke `Drive 5` between 300 and 1 000). A direct `Prefix` derivation per input
   is out of the question, so a universal statement ("for all condition lists, `PossibleDecisions` never empty") needs a program
   logic or weakest-precondition layer, and golean states it ships none ("No higher-level reasoning is shipped";
   `golean-logic` is a separate repo not on this box).
3. Trusted lowering without a correctness theorem, so any theorem is about "the GoCore the frontend emitted", not about Go.
4. Nondeterminism of map iteration and the choice tape would have to be handled in every statement.
5. The quarantined parts (iterator functions, `%w` paths) would be outside any theorem unless golean grows those features.

## 8. Comparison with the hand-written `lean/mirror` (V counts, I judgement)

Same functions: `authorizer/{interfaces,conditionsmap,conditions,conditionsunion,evaluate}` (Go 1 440 lines).

| | golean lowering | hand-written `lean/` mirror (at `2ee49d340c9`) |
|---|---|---|
| artefact | 8.0 MB JSON wire, in-memory `GoCore`; root package alone 285 KB JSON for ~130 declarations | 722 lines of Lean for those 5 files, plus 2 653 lines of property files for the authorizer package (whole mirror: 23 modules, 347 theorems, 0 `sorry`, 2 axioms in `cel/`, per its `STATUS.md`) |
| readable / reviewable | no (typed AST, temporaries, monomorphised names) | yes, one Lean definition per Go function with `file:line` docstrings |
| automatic | yes: re-run on a new Go commit (when it lowers) | no, manual, equivalence to Go by review only |
| what it models | the Go program, including nil, interfaces, maps, real `sets.Set`, `fmt` text, `slices` | an abstraction: `DecisionSet`, `Except Err`, error texts reduced to tags, iterators as lists, DNS-1123/IsDomainPrefixedKey as pure predicates |
| coverage of the 5 files | 8 of 121 decls quarantined; running it needed the `%w` edit (4 sites) and the validation stub | complete, plus union, webhook, encoding, enforcer, CEL, feature gate |
| provability | only by evaluation (`native_decide`), or by interpreter-level reasoning that has no logic on top | direct all-input proofs (e.g. `P_25`, `WF_ToDecision`, `pmap_cases`), and negative theorems |
| check against real Go | built in (differential: 741/741, 81/108) | none that I checked (I did not look for a test link between `lean/` and Go) |
| trust base | frontend lowering + interpreter, validated by golean's corpus, no theorem | the translator's reading of the Go |
| cost to get to this table | 14-min build, ~1 day of PoC plumbing, stubs for 3 packages | already exists |

So the two are complementary rather than competing: golean could serve as an independent executable check of the Go
behaviour that the mirror abstracts (cross-checking scenarios), but it cannot replace the mirror as the thing theorems
are stated over.

## 9. Effort estimate and recommendation (I, except where marked)

To get `authorizer` and `union` through with **no stubs and no source edit**, the blockers are all on golean's side:
`%w` and `errors.Unwrap/Is` (fmt desugar + `reflectlite`), range-over-func with `iter.Seq/Seq2` (ledger FR-12/FR-23),
`regexp` source-through admission (its package-level initialisers kill exports of `validation`/`labels`/`content`), `context`
functions, and a Go toolchain/`encoding/json` story for `apimachinery/pkg/util/json` (needs go1.27/jsonv2 at this K8s commit,
golean pins go1.26.5). Rough: 3-6 person-weeks of work *inside golean* (`lower-diagnose` cites a ledger row for each: FR-12, FR-14, FR-22, FR-23; I did not read the ledger's own plans), not of ours.

For `webhook`, `encoding`, `filters`, `conditionsenforcer`, the closure is 66-768 packages with `reflect` in 150+ of them,
`net/http`, `crypto/tls`, `unsafe`, protobuf with `go:embed`. There is no automatic route; one would have to hand-write
replacements of `k8s.io/api`, `client-go`, `component-base` and `net/http` surfaces, which is exactly the hand translation this PoC
was meant to avoid. Months, and the result would be mostly stubs.

Recommendation: **do not continue as a translation route; use at most as a differential tester for `authorizer` + `union`.**

* The output is not Lean definitions; theorems need a closed term, a wire-to-Lean generator and a program logic, none of which exists. (V)
* The hand-written mirror already provides readable definitions and all-input proofs; golean adds no capability there. (I)
* Differential value is real but small: it found no divergence between Go and the lowered code in any compared row, and it needs ~14 min of Lean build, stubs, and a
  fragile feature surface (`%w`, iterators). The same scenarios can be checked against the mirror directly with `go test` + `lean --run`,
  with no golean. (I)
* If the team wants translation validation (mirror equals Go), the alternative with better odds is differential testing of the
  mirror against Go, or a tool that emits Lean from Go ASTs for this small fragment; golean's approach would only pay off if the logic
  repo (`golean-logic`) were adopted.

## 10. Unfinished, not checked, risks

* `webhook`, `encoding`, `filters`, `conditionsenforcer`: never lowered, never run. Only the first diagnostic per target is recorded;
  I did not stub them further (it would be hand-writing K8s surface).
* `ToDecision` unconditional paths, `Reason`/`Error` text, `evaluate.go` (`EvaluateConditions`, `PartiallyEvaluate*`) are not
  differentially tested (quarantined by golean).
* `validation.IsDomainPrefixedKey`/`IsDNS1123Subdomain` are permissive stubs, so name/ID validation outcomes are *not* the real K8s ones.
* golean's own gate (`scripts/ci`, corpus differential, `lake check`) was not run; I trust its README for the pin and the corpus.
* Only one mutation checked (PossibleDecisions); not a full mutation sweep. Differential scenarios are my own enumeration, not fuzzed.
* The cold `lake build` was done once with `LEAN_CC=gcc` (host-specific); the `native_decide` theorem was checked only on the `DriveMap 5` and smoke `Drive 5` cases.
* `run.sh` clones from GitHub and go.dev, and needs the local K8s repo (`K8S_REPO`, default `/home/luxask/code/kubernetes`).
