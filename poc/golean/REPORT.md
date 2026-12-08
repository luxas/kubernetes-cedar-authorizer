# PoC: lowering the Kubernetes conditional-authorization Go code with golean

Parts 1 and 2: branch `poc-golean`, stacked on `2-lean-interface` (PR #6). Part 3: branch `poc-golean-authorizer-eq`, stacked on
`poc-golean` (PR #7). Both were first written on top of `viz-proofs` and then rebased onto `2-lean-interface`, whose spec
`lean/K8sAuthz/Spec/` section 18 uses. After the rebase the phases that read files outside `poc/golean/` were run again
(`theorem`, `coreeq`, `coremut`: they use `lean/mirror`, which the rebase does not change, and the spec), with the same
results for the theorems that existed before. The other phases read nothing outside `poc/golean/` and were not re-run.
Everything is under `poc/golean/`; nothing else in the repository is touched.
Go source: a local clone of kubernetes (`K8S_REPO` in `run.sh`), commit `2ee49d340c9` (an ancestor of `impl-conditional-authz-review`),
read through `git archive` only. golean: `oathtech/golean` @ `5f46f193b0f1c81562e170263c71cabf6db9cd44`.
Isolation example studied: `luxas/go-to-rust` @ `d6e1ea2` (cloned over HTTPS as luxas-bot, read only).
Everything below was produced by `poc/golean/run.sh` (outputs in `poc/golean/results/`), except where a line says "probe".
"**V**" marks a verified fact (I ran it, result file named); "**I**" marks inference.

The report has two parts. **Part 1** (sections 2 to 6a) lowers the packages whole, with package-level stubs.
**Part 2** (sections 7 to 11) isolates the pure code first, rewrites iterators, and proves one function equal to the
Lean model. Sections 12 and 13 compare and recommend. **Part 3** (sections 14 to 19) extends the theorem to the
core types of the package, function by function, against the mirror and (section 18) against the spec
`K8sAuthz.Spec`. Section 20 lists what is unfinished.

## 1. Verdict

* golean does **not** translate Go into Lean definitions. It lowers a Go package to a typed JSON "wire", which a
  Lean decoder turns into a `GoCore` program that a Lean interpreter runs. No `.lean` text is produced. (V)
* **Isolation works and is deterministic.** `tools/isolate` keeps only the declarations reachable from the pure
  conditional-authorization code: 147 of the 3 079 declarations in the 42 packages that `authorizer` and `union`
  load, as upstream text, with 16 recorded edits. A second run writes identical bytes. (V, section 8)
* **Iterators lower after a small rewrite** (`iter.Seq` becomes a local type with the same definition; loops range
  over a drained slice). 99 upstream Kubernetes tests and subtests pass on the rewritten tree under real Go. (V, section 9)
* **The isolated `authorizer` and `union` lower with no declaration of their own quarantined**, and agree with `go run`
  on 2 498 of 2 498 and 108 of 108 scenarios, including the code that iterates. Part 1 reached 741 and 81 of 108. (V, section 10)
* **A theorem for all inputs exists and is checked by the Lean kernel.** For `ConditionsAwareDecisionFromParts`:
  for every decision, reason and error, the lowered Go code run by golean's interpreter returns the representation
  of what the hand-written Lean model returns. No `native_decide`; axioms are `propext`, `Classical.choice`,
  `Quot.sound`. Three mutations (Go code, model, representation) are each rejected by the kernel. (V, section 11)
* **29 of the package's 75 functions now have such a theorem** (Part 3): the constructors, predicates, accessors and
  splitters of `ConditionsAwareDecision`, `Decision.String`, the `ConditionEvaluationResult` family, and three
  `ConditionsMap` methods. Unconditional decisions are covered for every reason and error; `ConditionsMap` decisions
  for every map with at most 2 conditions per effect; union decisions not at all. 10 mutations of the Go code, the
  mirror, the spec and the representation are each rejected by exactly the predicted theorems. Two differences in text between
  the mirror and the Go code were found. (V, sections 14 to 17)
* **The same Go code is also proved against the spec `K8sAuthz.Spec` of `2-lean-interface`** (section 18): the
  unconditional constructor, `isUnconditional`, `possibleDecisions`, `containsUnconditionalAllowOrDeny`,
  `failureDecision`, `foldDown`, the two `ConditionsMap` functions, three predicates of `ConditionEvaluationResult`
  and `BooleanOrError.toConditionEvaluationResult`: 17 of the 29 Go functions. The spec has no reason and error text,
  so these theorems hold for every reason and error, compare only the decision the two splitters return, and the two
  text differences found against the mirror do not arise. The spec's union, evaluation and constructor-shape
  definitions have no theorem. (V)
* Of the four packages that did not lower in Part 1, isolation gets one more to a wire (`encoding.go`, lowered only,
  not run). `conditionsenforcer`, `filters` and `webhook` still stop, each at a named cause. (V, section 10.3)
* Recommendation: **continue, in a narrow shape.** Keep the hand-written mirror as what theorems are about, and use
  isolate plus golean to (a) test all of `authorizer` and `union` against Go and (b) prove the mirror's functions
  equal to the Go code where the method reaches. It reaches the value layer without bound and read-only functions over
  lists up to a bound. The functions with real logic (`ToDecision`, the map constructor, `Evaluate*`) need lemmas about
  strings first, and unbounded statements need a program logic that does not exist. (sections 13 and 19)

### Corrections to the first version of this report

The first version (commit `273cf8f`) said three things that Part 2 shows to be wrong or too strong:

1. "An all-inputs proof is not reachable with what golean ships" and "the kernel cannot unfold [the decoded
   program]". Wrong. Lean's own `deriving ToExpr` turns the decoded program into a closed term (85 lines,
   `lean/GoProgram.lean`), and the kernel evaluates golean's interpreter on it, also with free variables.
2. "Recommendation: not worth continuing as a translation route". Too strong, revised above.
3. "There is no automatic route" for the other four packages. Too strong for `encoding.go`, which now lowers.

# Part 1: lowering whole packages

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
and per-declaration `unsupported` stubs. It is not meant to be read. `Repr` is derived for GoCore; golean ships no
`ToExpr` instance and no wire-to-`.lean` printer (V). Part 2 adds a wire-to-term command (section 11).

## 3. Reproduce

```
WORK=/some/scratch/dir poc/golean/run.sh all
# phases: setup smoke k8s diff proof mut (Part 1), isolate isodiff theorem isoprobe (Part 2), coreeq coremut (Part 3), all
```

`run.sh` clones golean at the pinned commit, installs go1.26.5 into `$WORK/gotc`, clones the Go source at the
pin (`scripts/setup-deps --only go`), builds the frontend and `lake build golean`, exports K8s `staging/src/k8s.io` + `vendor`
from the pinned K8s commit with `git archive`, and runs every step below. Nothing outside `$WORK` and
`poc/golean/results/` is touched.

Measured wall times on this box (24 cores, AL2 glibc 2.26, other jobs running concurrently; V from `$WORK` logs):
git clone golean 6 s; go1.26.5 download+unpack ~3 s; `setup-deps` (full Go clone) 27 s; frontend build 6 s;
**`lake build golean` 14 min cold** (10.5 min in an earlier uncontended run); then the whole pipeline (`run.sh all`, both parts), with the build
cached, took 5 min 59 s in the final run. Part 2 alone: `isolate` 11 s, `isodiff` 1 min 40 s, `theorem` about 1 min 25 s with a fresh kernel check (22 s) and the three mutation builds, `isoprobe` about 35 s.
Part 3: `coreeq` about 7 min (365 s of it the kernel check, largest process 27.9 GB), `coremut` about 53 min (10 full
kernel checks, one at a time because of memory). Part 3 was run on its own, after the `all` run above.
Getting-started (README: `array-len-cap`) reproduced: frontend 0.06 s, run 0.06 s, value 6 (`results/getting-started.txt`).

Environment quirk, not a golean defect (V): this host's glibc is too old for Lean's bundled `clang`, so `run.sh`
sets `LEAN_CC=gcc LEAN_AR=ar`; that makes the final link miss the toolchain's `lib` dir, so `run.sh` relinks once with
`gcc ... -L<toolchain>/lib`. On a normal host neither is needed.

The files in `results/` are from the final `run.sh all` on the cached build, followed by one more `theorem` run (forced
kernel check) and one more `isoprobe` run (compile check changed from `go vet` to `go build`). The cold build was done
by an earlier revision of the same script whose `setup` is unchanged.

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
| `iter.Seq` / `iter.Seq2`, range-over-func; rewritten in Part 2, section 9 (`ConditionsMap.{Deny,NoOpinion,Allow}Conditions`, `UnionedDecisions`, `PartiallyEvaluate*`, `collectReasonsAndErrors`, `unionAuthzHandler.EvaluateConditions`) | **unsupported**: `FR-23` / `FR-12`, per-declaration quarantine. 8 of 121 declarations of the authorizer package; 27 of 54 union `ConditionsAwareAuthorize` rows refused |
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
reason length. **Not covered in Part 1 (I)**: `ToDecision` on unconditional outcomes (calls the quarantined `collectReasonsAndErrors`),
`Evaluate*`/`PartiallyEvaluate*` (iterators), reason/error *text*, and everything in webhook/filters/enforcer/encoding.
Part 2 (section 10.2) covers the first two.
A `SumUnion` that folds all 686 scenarios into one golean run did not finish in 900 s although 686 separate runs take
about 3.5 min run one after another (I: cost growing with run length, for example heap growth; not investigated), so it is excluded from the check.
golean also reports `consulted 6 choice site(s); the observation is one member of a set` (map iteration order is modelled as
a choice). The compared outputs are order-independent masks, so the runs are insensitive to it. (V for the message, I for the reading.)

## 6a. Part 1's proof attempt (superseded by section 11)

What Part 1 did (V, `proof/PocProof.lean.in`, output `results/proof-output.txt`): embed the 8 MB wire as a string literal, decode it
with `GoLean.StrictJson.parseBytes` + `NativeToIR.decodeProgram`, and state

```lean
theorem lowered_DriveMap_5 : runInt "DriveMap" 5 = some 261 := by native_decide
-- depends on axioms: propext, Classical.choice, Quot.sound, lowered_DriveMap_5._native.native_decide.ax_1_1
```

(`DriveMap 5` = 2 deny + 1 no-opinion + 0 allow conditions: kind ConditionsMap 4*64 + FailureDecision Deny 0 + mask {Deny,NoOpinion}=5 -> 261.)
This is a kernel-checked statement *modulo trusting the compiler* (`Lean.ofReduceBool`), about the lowered K8s code, but it is
exactly one test case already covered by the differential run.

Part 1 concluded from this that the kernel cannot work with the decoded program. That was wrong: see section 11.

# Part 2: isolate the pure code, rewrite iterators, prove one function

## 7. The isolation example (`luxas/go-to-rust`) and what the tool takes from it

What that repository does, read at `d6e1ea2` (V):

* `pkg/` is a standalone module that imports only the standard library.
* `authorizer/{conditions,conditionsmap,conditionsunion,evaluate}.go` and `union/union.go` differ from upstream only in
  import paths (and in one method name, because the copy was cut from an earlier revision). `rule.go` is identical.
* `authorizer/interfaces.go` is trimmed by hand: the imports of `net/http`, `fields`, `labels`, `runtime`, `schema` and
  `user` are gone; `user.Info` is replaced by a local `UserInfo` interface, `schema.GroupVersionKind/Resource` by local
  structs, `runtime.Object` by `any`; the selector methods and `RequestAttributesGetter` are deleted.
* The dependencies are copied and cut down by hand: `pkg/sets` (215 lines against 1 695 upstream), `pkg/errors`,
  `pkg/validation`, `pkg/validation/field`, `pkg/content`.
* Iterators stay `iter.Seq`; its own report says go2rust materializes them.

So the idea is: the pure logic lives next to code that cannot be translated (HTTP, selectors, codecs), and the pure
part is separable at the level of declarations. `tools/isolate` does that separation mechanically instead of by hand.

## 8. `tools/isolate`: deterministic isolation (V unless marked)

```
isolate -tree <export of the pinned kubernetes tree> -config isolate/<name>.json -out <dir>
```

A Go program (standard library only, 1 123 lines). It type-checks the root packages and everything they import with
`go/types`, then:

1. **Roots.** The config names root files or root declarations. For `golean.json` these are the four pure files of
   `authorizer` and `union.go`.
2. **Reachability.** A declaration is kept if kept code mentions it. A method is also kept when its type is kept and
   the type implements an interface that kept code mentions, that a used standard-library function takes, or that
   `fmt` and `errors` look for by reflection. A const group is kept whole. `func init` is never kept and is reported.
3. **Output.** Each kept declaration is written as its upstream text with its doc comment. Import blocks are
   regenerated, and a non-standard import path gets every `.` replaced by `_` (golean accepts only dot-free local
   paths). The result is a GOPATH tree that `go vet` accepts.
4. **Edits**, each listed in `ISOLATION.txt` with file and line: iterator rewrite (section 9), `fmt.Errorf` verb `%w`
   to `%v`, function-body stubs, and exact text replacements inside one function.

Results (`results/isolation-*.txt`):

| config | roots | packages loaded | packages written | declarations kept | edits |
|---|---|---|---|---|---|
| `golean.json` | 4 pure files of `authorizer`, `union.go` | 42 | 12 | 147 of 3 079 | 16 |
| `fromparts.json` | `ConditionsAwareDecisionFromParts` and 7 methods that read its result | 41 | 6 | 50 of 3 068 | 0 |
| `test.json` | as `golean.json` plus 3 upstream test files | 216 | 19 | 450 of 27 105 | 16, all iterator rewrites |

What isolation removes, in `golean.json`: `runtime` keeps 1 of 375 declarations (the `Object` interface), `labels` 5 of
104, `fields` 2 of 63, `sets` 15 of 118. In `interfaces.go`, `AttributesRecord`, `AuthorizerFunc`,
`RequestAttributesGetter` and with them `net/http` are gone. Compared with go-to-rust, the real `user.Info`,
`schema.GroupVersionKind` and `runtime.Object` are kept in place of hand-written replacements, and the three package
stubs of Part 1 (`runtime`, `labels`, `klog`) are no longer needed.

The edits in `golean.json`, all of them (16):

| edit | where | why |
|---|---|---|
| iterator type, 5 sites | 4 producers and 1 parameter | section 9 |
| iterator loop, 4 sites | `collectReasonsAndErrors`, `conditionsToAppliedErroredUnevaluated`, `PartiallyEvaluateConditionsAwareDecision`, `unionAuthzHandler.EvaluateConditions` | section 9 |
| `%w` to `%v`, 4 sites | `validateConditions` (2), `collectReasonsAndErrors`, `conditionsToAppliedErroredUnevaluated` | golean's `fmt` has no `%w`; error wrapping is lost |
| stub, 2 functions | `validation.IsDomainPrefixedKey`, `validation.IsDNS1123Subdomain` | upstream uses `regexp`, which golean does not model. **Semantic deviation**: the stubs accept every non-empty key and every name |
| replace, 1 site | `conditionsToAppliedErroredUnevaluated`, default branch | golean's `fmt` refuses `%v` of a struct with an `error` field; the argument becomes the integer tag. The branch is unreachable through the constructors (I) |

Checks on the tool's output (V):

* **Deterministic**: a second run of `golean.json` gives a byte-identical tree (`diff -r`, in `run.sh isolate`).
* **Only deletes, apart from the edits**: `verbatim.py` compares every output file with its upstream file line by
  line, independently of the tool. `fromparts`: 835 lines, all upstream lines in upstream order, 0 other lines.
  `golean`: 2 542 upstream lines, 19 other lines, which are the edits above. `test`: 8 651 and 23, all iterator
  rewrites. (`results/isolation-verbatim-*.txt`. A stub body counts as deletions plus one comment line there; the
  manifest names the stubs.)
* gofmt changes no file; `go vet` passes on all three trees under go1.26.5.
* `test.json` runs **without** stubs and without the `%w` edit, so the upstream tests exercise the real validators.

Limits of the tool (section 10.3): it does not carry assembly files, so a function implemented in assembly is left
without a body (V); `func init` is dropped (V); the soundness of the method rule is argued, not proved (I).

## 9. Iterators

golean refuses an instantiation of the imported generic types `iter.Seq` and `iter.Seq2` (FR-23) and has no
range-over-func (FR-12). The rewrite keeps as much as possible of the iterator shape:

```go
// pociter/pociter.go, written by the tool
type Seq[V any] func(yield func(V) bool)          // same definition as iter.Seq
type Seq2[K, V any] func(yield func(K, V) bool)   // same definition as iter.Seq2
func Collect[V any](seq func(yield func(V) bool)) []V
func Collect2[K, V any](seq func(yield func(K, V) bool)) []Pair[K, V]
```

* **Producers keep their body.** Only the result type changes, `iter.Seq[Condition]` to `pociter.Seq[Condition]`.
  The `func(yield ...)` literal with its `if !yield(x) { return }` is upstream text.
* **Consumers range over a drained slice.**

  ```go
  // upstream                                          // isolated
  for name, sub := range d.UnionedDecisions() {        for _, pociterKV := range pociter.Collect2(d.UnionedDecisions()) {
                                                           name, sub := pociterKV.K, pociterKV.V
  ```

  The loop body is untouched, so `break`, `continue` and `return` keep their meaning. The rewrite is driven by the
  type of the ranged expression, so it applies to every range-over-func loop, also in test files.

Equivalence: the two forms differ only in that the sequence is produced completely before the first loop body runs.
They agree when the producer has no side effects and terminates. The four producers here walk a stored slice (V, by
reading them); the general claim is not proved (I).

Evidence that it works equivalently (V):

* `go test` of three upstream test files (1 336 lines: `conditionsunion_test.go`, `evaluate_internal_test.go`,
  `evaluate_test.go`) on the isolated, rewritten tree: 4 test functions, **99 tests and subtests run, 0 failed**
  (`results/isolated-go-test.txt`). The tests' own 7 iterator loops are rewritten by the same rule. The helpers they need
  from `conditions_test.go` are pulled in by reachability; that file's own tests are not run (they need CEL and
  admission packages).
* golean lowers all of it and agrees with real Go, section 10.

## 10. Results on the isolated tree

### 10.1 Lowering (V, `results/isodiff-*-wire.txt`, `results/wirestats-iso-*.txt`)

| case | wire | declarations of the K8s package quarantined | Part 1 for comparison |
|---|---|---|---|
| `authorizer` (isolated) | 3.05 MB | **0** | 8.0 MB, 9 quarantined without the `%w` edit (7 iterator, 2 `%w`) |
| `union` (isolated) | 3.71 MB | **0** | 8.7 MB, 1 quarantined |
| `FromParts` slice | 0.96 MB, 183 functions, no package-level variable | 0 | n/a |

The quarantined declarations that remain in the wires (72 and 73) are method stubs of standard-library types such as
`time.Time`, which golean emits for every method of a type it does not model; none is in the K8s packages.

### 10.2 Differential runs against `go run` (V, `results/isodiff-*-summary.txt`)

Same method as Part 1 (section 6): the same isolated source under go1.26.5 and under the golean interpreter.

| run | what is exercised | rows | match | refused | mismatch |
|---|---|---|---|---|---|
| `authorizer`: `DriveMap`, `DriveUnion` | as in Part 1 | 740 | 740 | 0 | 0 |
| `authorizer`: `DriveEval` | `ConditionsMap.Evaluate` over 27 map shapes and 27 evaluation outcomes; iterates the three condition lists | 729 | 729 | 0 | 0 |
| `authorizer`: `DrivePartial` | `ConditionsAwareDecisionUnion.ToDecision` then `PartiallyEvaluateConditionsAwareDecision` over 343 unions and 3 modes; iterates `UnionedDecisions` | 1 029 | 1 029 | 0 | 0 |
| `union`: `DriveAuthorize`, `DriveCAD` | as in Part 1 | 108 | **108** (Part 1: 81) | 0 | 0 |
| mutation: `Collect` and `Collect2` drop the last element, lowered copy only | non-vacuity of the iterator rows | 1 758 | 744 | 0 | **1 014** |

Two notes. `DriveEval` returns "not a ConditionsMap" for 81 of its 729 rows (shapes that fold to NoOpinion), so 648
rows evaluate. The 27 `union` rows that Part 1 could not run now run because `collectReasonsAndErrors` is no longer
quarantined; they do not themselves iterate (the same mutation on the `union` case changes nothing, which is how I
found out), so the iterator evidence is the `DriveEval` and `DrivePartial` rows.

### 10.3 The four packages that did not lower in Part 1 (V, `results/isoprobe.tsv`)

One root file each, same tool. "Lowered" here means a wire was written; **none of these was run**.

| target (root file) | isolate | `go build` | golean frontend | cause |
|---|---|---|---|---|
| `apis/authorization/v1` (`encoding.go`) | 120 of 6 319 declarations, 10 packages | ok | **wire, 3.4 MB; 9 of 9 declarations of the package lowered** | with the two validation stubs. Without them: `regexp.MustCompile` initializer |
| `conditionsenforcer` (`conditionsenforcer.go`) | 506 of 81 152, 35 packages | ok | refused | `klog`'s package-level `os.Getpid()`; golean does not model `os` and refuses the whole export |
| `endpoints/filters` (`authorization.go`) | 3 938 of 68 255, 90 packages | **fails** | refused | tool limit: `xxhash` is implemented in assembly and the tool does not carry `.s` files (`missing function body`) |
| `webhook` (`webhook.go`) | fails | - | - | reachable code needs `encoding/json/v2`, which go1.26.5 does not have |

## 11. The theorem: lowered Go equals the Lean model, for all inputs

Subject: `ConditionsAwareDecisionFromParts` (conditions.go:102-118), the function a conditions-unaware authorizer
uses to wrap its `(Decision, reason, error)` answer.

### 11.1 The three pieces (V)

1. **The Go code as a Lean term.** `isolate/fromparts.json` cuts out the function and what it needs (50
   declarations, upstream text, 0 edits). golean's frontend lowers that to a wire. `go_program prog "wire.json"`
   (`lean/GoProgram.lean`) runs golean's decoder at elaboration time and adds `prog : GoCore.Program` as a closed
   term, using Lean's `deriving ToExpr` for the roughly 35 types a program is made of. golean ships no such generator.
2. **The Lean model.** `authorizer.ConditionsAwareDecisionFromParts` from `lean/mirror/authorizer/conditions.lean`,
   copied unchanged into the proof package together with the two files it imports.
3. **The representation** (`lean/FromParts.lean`, about 40 lines, hand-written): `encDecision` (Deny 0, Allow 1,
   NoOpinion 2), `encString` (UTF-8 bytes), `encErr` (`nil`, or the Go error `StrErr(message)`), and `encCAD` (the Go
   struct with its tag 0, 11 or 12, zero `conditionsMap` and `union` fields, reason and error). A reader has to agree
   with these four definitions; everything else is checked.

### 11.2 The statement and its proof (V, `results/theorem.txt`)

```lean
theorem go_eq_lean (d : authorizer.Decision) (reason : String) (err : Option authorizer.Err) :
    goResult (goFromParts (encDecision d) (encString reason) (encErr err))
      = encCAD (authorizer.ConditionsAwareDecisionFromParts d reason err) := by
  cases d <;> cases err <;> kernel_rfl

'Poc.FromParts.go_eq_lean' depends on axioms: [propext, Classical.choice, Quot.sound]
```

`goFromParts` is `Machine.runProgramPoolOutM 100000 prog "<the K8s function>" #[decision, reason, err]`, golean's
own driver on the closed program. The proof splits on the three decisions and on error present or absent, and each
of the six goals is closed by `kernel_rfl`: the Lean **kernel** evaluates the interpreter (142 steps in the Allow case) with
the reason and the error message left as variables, and finds both sides identical. Building the file, term
generation included, takes 21 s.

Why this works, as far as I can tell (I): golean's interpreter is total, and its source has comments about keeping definitions
kernel-reducible and `rfl`/`decide` checks of its own, and this function only moves the reason and the error
around without inspecting them.

Two more facts in the same file: `strErr_is_StrErr` (the type index used by `encErr` is `fromparts.StrErr`, a string
type; no axioms) and `go_unknown_decision_is_deny` (for the integer 7, which the model has no value for, the Go
`default` branch yields a Deny, for every reason; 969 steps).

### 11.3 Checks around the theorem (V)

* **Non-vacuity** (`results/theorem-mutations.txt`): each of three mutations makes the kernel reject `go_eq_lean`
  with `(kernel) application type mismatch`: the Go code (the Allow case returns NoOpinion, then re-lowered), the
  model (Allow maps to `.noOpinion`), the representation (Allow tag 12).
* **Real Go on samples** (`results/fromparts-3way.txt`): a driver calls the function and reads the result through
  its exported methods, on 6 decisions x 3 reasons (one non-ASCII) x 3 errors. Real Go and the golean interpreter
  print 54 identical lines, including the `default` branch's aggregated error text. The Lean model prints the same
  27 lines for the three decisions it has.

### 11.4 What the theorem does and does not say

* It is about the GoCore program the frontend produced. The lowering Go to wire has no correctness theorem; the
  sample run against real Go is the only link to real Go, and it is a test.
* "Every error" means `nil` or `StrErr(m)` for every message `m`. Other dynamic error types are not covered.
* It fixes the step budget at 100 000 and says the run ends normally within it.
* The conditional variants of the model type are not represented, because this function never returns them.
* One function. I did not try a function whose input is a slice or a tree (section 13).

Probe, not in `run.sh` (V): on the whole un-isolated `authorizer` program of Part 1 (1 088 functions, 19
package-level variables to initialize) the same closed instance needs 14 497 steps and the kernel takes 5 min; term
generation takes 54 s. Isolation is what makes the kernel check cheap.

## 12. Comparison with the hand-written `lean/mirror` (V counts, I judgement)

Same functions: `authorizer/{interfaces,conditionsmap,conditions,conditionsunion,evaluate}` (Go 1 440 lines).

| | isolate + golean | hand-written `lean/` mirror |
|---|---|---|
| artefact | 3.05 MB JSON wire; as a Lean term via `go_program`, never printed | 722 lines of Lean for those 5 files, plus 2 653 lines of property files (whole mirror: 347 theorems, 0 `sorry`, 2 axioms in `cel/`, per its `STATUS.md`) |
| readable | no | yes, one definition per Go function |
| automatic | yes, from a K8s commit and a config | no |
| what it models | the Go program: nil, interfaces, maps, real `sets.Set`, `fmt` text | an abstraction: `DecisionSet`, `Option Err`, iterators as lists, validators as predicates |
| coverage of the 5 files | all declarations lower; 4 `%w` sites, 1 `%v` and 2 validators edited | complete, and also union, webhook, encoding, enforcer, CEL |
| theorems | by kernel evaluation: all inputs when the code does not branch on them (shown for one function); otherwise per input | all-input proofs by induction, and negative theorems |
| check against real Go | differential, 2 498 + 108 rows; upstream tests on the isolated tree | none inside `lean/` that I found |
| trust base | frontend lowering and interpreter (golean's corpus), plus the representation functions | the author's reading of the Go |

The two fit together: the mirror is where properties are stated and proved; golean can tie the mirror's definitions
to the Go code, function by function, where the function is simple enough, and test the rest.

## 13. Effort estimate and recommendation (I, except where marked)

What Part 2 changed: the library wall of Part 1 was mostly an artefact of lowering whole packages. After isolation
the blockers for `authorizer` and `union` are five local facts about golean (`%w`, `%v` of a struct with an error,
`regexp`, imported `iter`, range-over-func), three of which the tool rewrites without changing behaviour that the tests
or the differential can see. And a kernel-checked equality with the mirror costs about 120 lines and 21 s for a leaf
function.

What I have not shown, and expect to be the hard part:

* **Inputs with structure.** A slice or a union tree lives in golean's heap. Part 3 builds that heap in Lean and
  gets "for all maps up to 2 conditions per effect" by case split. "For all lists" needs induction over interpreter
  runs, and golean ships no program logic. `Evaluate` and the union fold are of this kind, and they are where the
  mirror's interesting theorems are.
* **Inputs the code inspects.** `len(reason) != 0` or a validator on a symbolic string stops kernel evaluation;
  that needs case splits or lemmas per function.
* **Map iteration order** is a choice in golean and would enter every statement that iterates a map.
* **The representation functions** grow with the types and are trusted.

Recommendation: **continue in this shape, with a small next step before committing more.**

1. Use `run.sh isolate isodiff` as a regression check of the Go code against golean. It is automatic, takes about
   two minutes after the one-time 14 min build, and now covers the evaluation paths.
2. Prove `go = mirror` for the leaf layer. **Done in Part 3** (section 14), including the evaluation results.
3. Spike on a function over a slice. **Done in Part 3**: a heap built in Lean works, and
   `ConditionsMap.PossibleDecisions` and eleven more methods are proved for every map with at most 2 conditions per
   effect. Unbounded lengths do not work by kernel evaluation.
4. Next, in this order (section 19): union decisions as inputs and the cached readers; the iterators; then decide
   whether to invest in string lemmas for `Add`, `ToDecision` and the map constructor. Stop before a program logic
   unless golean's logic project becomes available.

Not recommended: replacing the mirror by the lowered program, or waiting for golean to model `regexp`, `net/http` and
`reflect` for the other packages. Those estimates from the first version stand (weeks inside golean for `%w`,
`regexp` and iterators; no automatic route for `webhook`, `filters` and `conditionsenforcer`).

# Part 3: the core types of the package, function by function

Branch `poc-golean-authorizer-eq`, stacked on `poc-golean`. Plan: `PLAN-authorizer-eq.md` (written
first, then reviewed by a fresh agent; its section "Blind review" lists what changed).
Reproduce with `run.sh coreeq coremut`.

## 14. What is proved (V, `results/coreeq-*.txt`)

Every theorem has the same shape as `go_eq_lean` of section 11: the lowered Kubernetes function,
run by golean's interpreter, returns the representation of what the mirror's function returns.
All are checked by the Lean kernel by evaluation; none uses `native_decide`.
The axiom audit lists 94 theorems in the namespace (the function theorems below and in section 18, the per-shape, type-index and agreement lemmas, the driver lemmas, and 2 equation lemmas Lean generated); none depends on an axiom other than `propext`, `Classical.choice`, `Quot.sound`.

| Go function | inputs covered | file |
|---|---|---|
| `ConditionsAwareDecisionDeny`, `…Allow`, `…NoOpinion`, `…FromParts` | every reason, every error, the three decisions | `CoreEq.lean` |
| `IsAllow`, `IsNoOpinion`, `IsDeny`, `IsConditionsMap`, `IsUnion`, `IsUnconditional`, `Reason`, `Error`, `ConditionsMap`, `ContainsUnconditionalAllowOrDeny`, `PossibleDecisions`, `FailureDecision` of `ConditionsAwareDecision` | (a) every unconditional decision: three variants, every reason, every error. (b) every `ConditionsMap` decision with at most 2 conditions per effect, every content of those conditions | (a) `CoreEq.lean`, (b) `MapCad*.lean` |
| `UnconditionalPartsOrError`, `UnconditionalPartsOrFailClosed` | (a) as above, all three results. (b) `…OrError`: bound 2; the decision, the reason and that the error is not nil. `…OrFailClosed`: bound 1; the decision and that the error is nil. The texts differ from the mirror, section 17 | (a) `CoreEq.lean`, (b) `MapCadSplitEq.lean`, `MapCadFailClosed*.lean` |
| `Decision.String` | the three decisions | `CoreEq.lean` |
| `ConditionEvaluationResultBoolean`, `ConditionsEvaluationResultUnevaluatable`, `ConditionEvaluationResultError` | both booleans; every error including nil | `CoreEq.lean` |
| `IsTrue`, `IsFalse`, `IsError`, `IsUnevaluatable` of `ConditionEvaluationResult` | the four variants, every error message | `CoreEq.lean` |
| `ConditionsMap.Length`, `.PossibleDecisions`, `.FailureDecision` | every map with at most 2 conditions per effect, every content | `MapEq.lean` |

That is 29 of the package's 75 functions, and 29 of the roughly 46 the mirror models. Section 18 states 17 of the 29
against the spec `K8sAuthz.Spec` as well.

What "covered" does not include, for every row: union decisions as inputs; errors other than
`nil` and `StrErr(m)`; integers other than 0, 1, 2 as `Decision`; strings that are not valid
UTF-8. For the map rows also: more than 2 conditions per effect; conditions that are not a
`GenericCondition` value without `EvaluateFunc`; slices that are empty but not nil, start inside an
array or share one. And the map rows of `ConditionsAwareDecision` are about the struct the
constructor is written to produce (tag 13, empty reason, nil error); that the constructor does
produce it is assumed, not proved.

## 15. How

* **Program.** `isolate/core.json` names the functions above as roots. The slice is
  83 of 3 068 declarations, 1 143 upstream lines, no edits, and has no package-level variable. That matters: the kernel has to run
  package initialization in every evaluation, and on the whole isolated package (6 variables,
  755 init steps) one theorem did not finish in 250 s.
* **Representation** (`lean/Repr.lean`, `lean/Heap.lean`; hand-written and trusted): Go values for
  `Decision`, strings, `Option Err`, unconditional decisions, evaluation results; a read-back of a
  Go `sets.Set[Decision]` and of an error message from the final heap; the heap layout of a list
  of conditions and of a `ConditionsMap`.
* **Drivers.** Results that live in the heap need the final heap, which golean's driver drops:
  `callStore` keeps it, and `callStore_values` proves it returns golean's values. Inputs that live
  in the heap need cells before the call; golean's seeded entry cannot hold strings or interface
  values, so `setupHeap` is golean's `runProgramSetupM` with one added line that allocates the
  cells with golean's allocator and requires golean's heap well-formedness. `setupHeap_nil` and
  `callHeap_nil` prove that without cells it is golean's driver.
* **Bound.** An unknown slice length stops kernel evaluation, so a map theorem is proved by
  splitting into the 27 combinations of 0, 1 or 2 conditions per effect and evaluating each with
  the conditions as variables. These Go bodies only call `len`, so within the bound nothing else
  is restricted.
* **Cost.** One `lake build` of all theorem files took 365 s of wall time on 24 cores; per file: CoreEq (262s), MapCadAccEq (355s), MapCadEq (83s), MapCadFailClosedA (222s), MapCadFailClosedB (295s), MapCadFailClosedEq (23s), MapCadSplitEq (280s), MapEq (216s), SpecEq (180s), SpecMapEq (1.1s). The largest single Lean process reached 27.9 GB. One function is responsible for most of the cost: a kernel evaluation of `UnconditionalPartsOrFailClosed` on a map decision, which formats a reason with `fmt.Sprintf`, took 84 s and 11.7 GB on its own (measured for one shape), so it is proved one shape per theorem and with bound 1. With all 27 shapes in one theorem the Lean process was killed (exit code 137). The predicates on a map decision take 67 s for 162 evaluations.

## 16. Checks (V)

* **Axioms** (`results/coreeq-axioms.txt`): 94 theorems, 0 with an axiom outside `propext`, `Classical.choice`, `Quot.sound`. So no `sorry` and no `native_decide`.
* **Mutations** (`results/coreeq-mutations.txt`): 10 mutations, each followed by a full kernel
  check of every theorem file. Each is rejected by exactly the theorems predicted for it, and no other
  theorem shows an error. Two things a row does not show: a file that imports a rejected file is not
  built, and a theorem derived from a rejected lemma of the same file shows no error of its own, because
  Lean goes on with the failed lemma as if it held (the build still fails). One prediction was wrong on
  the first run for that reason and was corrected: for the spec mutation of
  `ConditionsMap.possibleDecisions` I had also listed the two function theorems of `SpecMapEq.lean` that
  are derived from the two rejected agreement lemmas.

| mutation | rejected (exactly these) |
|---|---|
| Go: both splitters drop the error of an Allow decision | `unconditionalPartsOrError_eq`, `unconditionalPartsOrFailClosed_eq` |
| Go: `PossibleDecisions` of an Allow decision also has NoOpinion | `possibleDecisions_eq`, `specPossibleDecisions_eq` |
| Go: `Reason()` returns the empty string | `reason_eq`, `unconditionalPartsOrError_eq`, `unconditionalPartsOrFailClosed_eq` |
| Go: `ConditionsMap.PossibleDecisions` needs two allow conditions for Allow | `SpecMapEq.lean` not built (a file it imports failed), `mapCadPossibleDecisions_eq`, `mapPossibleDecisions_eq` |
| Go: `ConditionsMap.Length` forgets the allow conditions | `SpecMapEq.lean` not built (a file it imports failed), `mapLength_eq` |
| mirror: `IsUnconditional` forgets NoOpinion | `isUnconditional_eq` |
| spec: `ConditionsMap.possibleDecisions` never has NoOpinion | `specMapDec_possibleDecisions_agree`, `specMap_possibleDecisions_agree` |
| spec: `containsUnconditionalAllowOrDeny` treats Deny as NoOpinion | `specContainsUnconditionalAllowOrDeny_eq` |
| representation: `readSet` reads the key 1 (Allow) as Deny | `SpecMapEq.lean` not built (a file it imports failed), `mapCadPossibleDecisions_eq`, `mapPossibleDecisions_eq`, `possibleDecisions_eq`, `specPossibleDecisions_eq` |
| representation: a map decision gets the tag of an Allow decision | 18 entries: the 8 per-shape fail-closed theorems, `failClosed_text_go`, `mapCadFailureDecision_eq`, `mapCadPossibleDecisions_eq`, `mapContainsUnconditionalAllowOrDeny_eq`, `mapIsAllow_eq`, `mapIsConditionsMap_eq`, `mapIsUnconditional_eq`, `mapUnconditionalPartsOrError_eq`; `MapCadFailClosedEq.lean` not built (a file it imports failed), `SpecMapEq.lean` not built (a file it imports failed) |

* **Real Go on samples** (`results/coreeq-3way.txt`): the driver `Observe` builds a decision with
  each constructor and reads it through all fourteen methods, on 3 reasons x 3 errors; `ObserveEval`
  does the same for evaluation results. Real Go prints 69 lines, the golean interpreter prints the same 69, and the
  mirror prints the same 60 (every line except `FromParts(7)`, for which it has no value).
  The map theorems have no such run of their own: the driver cannot build a `ConditionsMap` without
  the constructor. For maps the link to real Go is the differential of section 10.2 (`DriveMap`,
  `DriveEval`), which uses the constructor on a different slice with stubbed validators.
* **Blind review** by a fresh agent, read-only, of the representation functions, the drivers and
  every theorem statement against the Go source and golean's source. Result: no case where a
  wrong Go result would compare equal to the right mirror value; struct fields, order, zero
  values and tags match the Go declarations; `setupHeap` matches `runProgramSetupM` line by line
  apart from the added line; no vacuous statement. Its should-fix items were all documentation
  (the limits listed under the table in section 14) and are applied. It did not review proofs,
  and did not check golean's integer-kind normalization or map tombstones.

## 17. Findings about the mirror (V)

Two places where the mirror and the Go code differ, both on conditional decisions and both in
text only. Found by the plan review. The first row is confirmed by kernel evaluation; the second is read off the two
sources:

| function | Go (conditions.go) | mirror (conditions.lean) |
|---|---|---|
| `UnconditionalPartsOrFailClosed`, reason | `failed closed from conditional decision (with possible outcomes [Deny NoOpinion]) to Deny during unconditional authorization` (theorem `failClosed_text_go`, one deny condition) | `failed closed from conditional decision to Deny during unconditional authorization` (theorem `failClosed_text_mirror`) |
| `UnconditionalPartsOrError`, error text | `tried to return an unexpected conditional decision during unconditional authorization` | `conditional decision cannot be split into unconditional parts` |

The decision and the nil-ness of the error agree and are proved. The mirror was not changed.

Two more observations, not divergences: Go's `Reason()` and `ConditionsMap()` return the field
whatever the variant, while the mirror returns `""` and the empty map for the other variants. They
agree on every value a constructor builds (proved for the unconditional constructors).

## 18. The same Go code against the spec `K8sAuthz.Spec` (V, `results/coreeq-*.txt`)

Sections 14 to 17 compare the Go code with the mirror (`lean/mirror`). Branch `2-lean-interface` has a
second Lean definition of the same types, the spec in `lean/K8sAuthz/Spec/`, which is what the proofs in
`lean/K8sAuthz/Proofs/` are about. `lean/SpecEq.lean` and `lean/SpecMapEq.lean` state 17 of the 29 Go
functions of section 14 against that spec: the Lean side of each theorem is a definition of `K8sAuthz.Spec`.
The eight spec files are copied unchanged into the proof package and build there under golean's Lean 4.35.0
(the repository pins 4.36.0). `lean/K8sAuthz/Proofs/` is not copied; no theorem here uses it.

| Go function | spec definition | inputs covered | theorem |
|---|---|---|---|
| `ConditionsAwareDecisionDeny`, `…Allow`, `…NoOpinion`, `…FromParts` | the constructor `.unconditional` | every reason, every error, the three decisions | `specDeny_eq`, `specAllow_eq`, `specNoOpinion_eq`, `specFromParts_eq` |
| `IsUnconditional` | `isUnconditional` | (a) every unconditional decision, every reason and error. (b) every map decision, bound 2 | (a) `specIsUnconditional_eq`, (b) `specMapCadIsUnconditional_eq` |
| `PossibleDecisions` | `possibleDecisions` | (a), (b) | `specPossibleDecisions_eq`, `specMapCadPossibleDecisions_eq` |
| `ContainsUnconditionalAllowOrDeny` | `containsUnconditionalAllowOrDeny` | (a), (b) | `specContainsUnconditionalAllowOrDeny_eq`, `specMapCadContainsUnconditionalAllowOrDeny_eq` |
| `FailureDecision` | `failureDecision` | (a), (b) | `specFailureDecision_eq`, `specMapCadFailureDecision_eq` |
| `UnconditionalPartsOrError`, first result | `foldDown` | (a), (b) | `specFoldDown_orError_eq`, `specMapCadFoldDown_orError_eq` |
| `UnconditionalPartsOrFailClosed`, first result | `foldDown` | (a); map decisions with bound 1 | `specFoldDown_failClosed_eq`, `specMapCadFoldDown_failClosed_eq` |
| `ConditionsMap.PossibleDecisions`, `.FailureDecision` | `ConditionsMap.possibleDecisions`, `.failureDecision` | every map, bound 2, every content and every `ConditionsData` type | `specMapPossibleDecisions_eq`, `specMapFailureDecision_eq` |
| `IsTrue`, `IsError`, `IsUnevaluatable` of `ConditionEvaluationResult` | `isTrue`, `isError`, `isUnevaluatable` | the four results, every error message | `specIsTrue_eq`, `specIsError_eq`, `specIsUnevaluatable_eq` |
| `ConditionEvaluationResultBoolean`, `ConditionEvaluationResultError` | `BooleanOrError.toConditionEvaluationResult` | both booleans; every error including nil | `specEvalBoolean_eq`, `specEvalError_eq` |

How they are proved:

* **Representation** (`lean/SpecRepr.lean`, hand-written and trusted, like `Repr.lean`). The spec has no
  reason and no error text. So a spec decision `.unconditional d` is represented by every Go struct with the
  tag of `d`, and the theorems quantify over the reason and the error. A spec `ConditionsMap` is laid out in
  the heap through the mirror's record of the same four strings per condition. The spec's `Condition.evaluate`
  (a function a condition may carry) is not represented: the Go struct gets no `EvaluateFunc`. None of the Go
  methods in the table calls it.
* **Unconditional decisions and evaluation results** (`SpecEq.lean`, 15 theorems): by kernel evaluation of
  the lowered Go code, as in section 14.
* **Maps** (`SpecMapEq.lean`, 8 function theorems): no new evaluation of the Go code. Each follows from the
  theorem about the same Go function against the mirror and a lemma that the mirror's function and the spec's
  function agree on the map (8 lemmas, `…_agree` and `small_specMap`). Those lemmas hold for every map, with no
  bound; the bound comes from the Go side only. The first version evaluated the Go code again on spec maps and
  also passed, but took 746 s and about 20 GB for that file (probe); the derived file checks in about 1 s.

What these theorems do not say, beyond the limits of section 14:

* **Nothing about unions.** Every theorem of `SpecEq.lean` about a decision `x` has the hypothesis that `x`
  has a Go representation, which holds for `.unconditional d` only. For `.conditionsMap` and `.union` it is
  false, so the theorem says nothing there. `SpecMapEq.lean` adds the map case. The union case of the spec's
  `possibleDecisions`, `containsUnconditionalAllowOrDeny`, `failureDecision` and `foldDown` has no theorem.
* **`foldDown` is compared with the first result only**, the decision. The reason and the error that the two Go
  splitters also return have no counterpart in the spec. On an unconditional decision `foldDown` is the
  decision itself, so `specFoldDown_failClosed_eq` and `specFoldDown_orError_eq` say "the decision comes back
  unchanged"; the fail-closed branch is exercised by the two map theorems only.
* **The four constructor theorems use no spec function**, only the spec's constructor and the tag in
  `SpecRepr.lean`.
* **`specEvalError_eq` compares the tag only**: the result is an error result. The spec has no error text.
* The two text differences of section 17 do not arise here, because the spec has no text. That is a property of
  the spec, not agreement about the text.

Spec definitions with no theorem against Go:

| spec file | no theorem for | why |
|---|---|---|
| `Decision.lean` | `Decision.rank`, `firstNonNoOpinion`, the `DecisionSet` operations, `BooleanOrError.isTrue`, `.isError` | no Go function of the slice corresponds; `DecisionSet` is Go's `sets.Set`, used only through the read-back |
| `ConditionsMap.lean` | `wellFormed`, `all`, `evaluate`, `evaluateErrorCount`, `Refines`, `Condition.selfEvaluate` | the constructor and evaluation: families 3 and 5 of section 19 |
| `ConditionsAwareDecision.lean` | `ofConditionsMap`, `wellFormed`, `good`, `namesAreValid`, `addUntilUnconditionalAllowOrDeny`, `buildUnion`; the union case of every function | the constructor and unions: families 1 and 3 of section 19 |
| `Evaluate.lean` | everything (`partiallyEvaluate` and the others) | family 5. The spec also differs from Go on purpose in the Allow effect of partial evaluation (finding GO-1 of that branch), so an equality theorem would be false there |
| `Authorizer.lean`, `Union.lean`, `Enforcement.lean`, `Hypotheses.lean` | everything | not about the `authorizer` value types |

In the other direction, 12 Go functions have a theorem against the mirror and none against the spec. For 11 the
spec has no function: `IsAllow`, `IsDeny`, `IsNoOpinion`, `IsConditionsMap`, `IsUnion`, `Reason`, `Error`,
`ConditionsMap`, `Decision.String`, `IsFalse` and `ConditionsMap.Length`. For
`ConditionsEvaluationResultUnevaluatable` the spec has the constructor `.unevaluatable`; I did not state that one.

Checks (the same run as section 16):

* **Axioms.** All spec theorems are in the audit of section 16 and use no axiom outside the three.
* **Mutations.** Two of the 10 mutations change the spec text: `ConditionsMap.possibleDecisions` never has
  NoOpinion (rejected at the two agreement lemmas about `possibleDecisions` of a map; the two function theorems
  derived from them show no error of their own, as section 16 explains), and `containsUnconditionalAllowOrDeny`
  treats Deny as NoOpinion (rejected by `specContainsUnconditionalAllowOrDeny_eq` only). The Go and
  representation mutations of section 16 also reject the spec theorems about the mutated function, or leave
  `SpecMapEq.lean` unbuilt because a mirror theorem it uses failed; the table there lists them.
* **Blind review** by a fresh agent, read-only, of `SpecRepr.lean` and every statement of `SpecEq.lean` and
  `SpecMapEq.lean` against the Go source and the spec. Result: no wrong encoding (the integers of `Decision`,
  the tags of the decision and of the evaluation result, the field order of `DecisionSet`, which differs
  between mirror and spec, and of the map), no hypothesis that cannot be met, no statement that would hold for
  a wrong Go function or a wrong spec. Its findings were the four limits listed above and two header comments
  that did not state them; both are fixed. It read the files and did not run Lean, and did not review proofs.

## 19. Coverage of the whole package and what blocks the rest

| file | functions | with a theorem | the rest |
|---|---|---|---|
| `conditions.go` | 20 | 18 (on unconditional and bounded map decisions) | `UnionedDecisions` (returns an iterator), `String` (not in the mirror) |
| `conditionsmap.go` | 13 | 3 (bounded) | the constructor and `validateConditions`; 3 iterators; 5 `GenericCondition` methods (the mirror folds them into `Condition`) |
| `conditionsunion.go` | 7 | 0 | builder `Add`, `ToDecision`, `collectReasonsAndErrors`, three cached readers |
| `evaluate.go` | 12 | 7 | `Evaluate`, `PartiallyEvaluate*` and helpers; `ConditionEvaluationResult.Error` (not in the mirror) |
| `interfaces.go` | 17 | 1 (`Decision.String`) | `AuthorizerFunc`, `AttributesRecord`: not in the mirror |
| `rule.go` | 6 | 0 | not in the mirror |

What blocks each remaining family, in order of difficulty (I unless marked):

1. **Union decisions as inputs, and the three cached readers of the union builder.** Same
   technique: a heap layout for the `inner` slice (nested decisions) and for the cached set (a map
   cell, which `seedHeap` does not allocate yet). The methods read only cached fields. Bounded.
   Days.
2. **The iterators** (`DenyConditions` and the others, `UnionedDecisions`). They return a function
   value. A theorem needs a way to state "the sequence it yields"; `pociter.Collect` gives one
   after the iterator rewrite of section 9. Bounded. Days.
3. **Functions that compare or measure unknown strings**: `Add` (empty and duplicate names),
   `validateConditions` (duplicate IDs, lengths), `collectReasonsAndErrors` (`len(reason)`).
   Kernel evaluation stops at a comparison of two unknown strings (V, probe 6 of the plan). This
   needs lemmas about golean's string operations and a proof by rewriting, which is the kind of
   reasoning golean's equation library is for. First real proof engineering. Weeks.
4. **The validators** (`IsDomainPrefixedKey`, `IsDNS1123Subdomain`): regular expressions, which
   golean does not model and the mirror keeps abstract. Out of reach on both sides.
5. **`Evaluate` and `PartiallyEvaluate*`**: a callback argument (a Go function value standing for
   the mirror's oracle), loops over the conditions, recursion over the union tree, and formatted
   reasons. Needs 1 to 3 plus a representation of oracles. Weeks, bounded.
6. **Unbounded lists and trees.** Every map and union statement above is "up to k". Removing the
   bound needs induction over interpreter runs, that is a program logic over golean's semantics
   (golean ships none; its sister project `golean-logic` is not on this box). Months, and the
   interesting safety theorems of the mirror are about exactly these functions.

So "more or less everything" splits as follows. The value layer (constructors, predicates,
accessors, evaluation results) is done for unconditional decisions and bounded maps. The
remaining read-only methods are reachable with the same technique. The functions with real logic
(`ToDecision`, the map constructor, `Evaluate*`) need string lemmas first and stay bounded
without a program logic.

## 20. Unfinished, not checked, risks

* Part 3 covers 29 functions with the limits listed under the table of section 14. Union decisions are not
  represented, so no method is proved on them. For `ConditionsMap` decisions the struct the constructor builds is
  assumed, not proved, and `UnconditionalPartsOrFailClosed` has bound 1.
* The mutation check of Part 3 uses 10 mutations, not one per theorem: 45 of the 91 theorems in the theorem files are rejected by at least one mutation (directly, or because the file was not built), 46 by none (for example `strErr_is_StrErr`, `errorString_is_errorString`, `deny_eq`, `allow_eq`).
* Against the spec (section 18), 17 Go functions have a theorem: unconditional decisions and bounded maps only, the
  first result of the two splitters only, no union, no constructor of a map decision, no evaluation. The map theorems
  rest on the mirror theorems plus agreement lemmas between mirror and spec; the direct evaluation on spec maps passed
  once as a probe and is not in `run.sh`.
* The spec files were built under golean's Lean 4.35.0, not the 4.36.0 the repository pins. The text is the same; I
  did not check that the two versions elaborate it to the same definitions.
* The two text differences between the mirror and Go (section 17) are reported, not fixed.
* The blind reviews read statements and representation, not proofs, and one reviewer each.
* A kernel check of text-producing code is expensive (84 s and 11.7 GB for one evaluation of one `fmt.Sprintf`
  branch). I expect cost to limit `String()`, `ToDecision` and `Evaluate*` before expressiveness does.
* `encoding.go` was lowered only. `conditionsenforcer`, `filters` and `webhook` were not lowered; I did not stub
  `klog` or `xxhash`.
* The validators are permissive stubs in every golean run, so ID and name validation is not the real K8s behaviour
  there. The upstream tests on the isolated tree do use the real validators.
* `%w` is replaced by `%v` in the lowered code, so `errors.Is` and `errors.Unwrap` through those errors behave
  differently from upstream. The differential cannot see this because both sides run the edited source.
* Equivalence of the iterator rewrite rests on the 99 upstream tests, the differential rows and my reading of four
  producers. It is not proved, and it is wrong for a producer with side effects.
* The isolate tool's method rule is conservative by argument only. A method reached only through reflection outside
  `fmt` and `errors` would be dropped silently; `go vet` and the tests would not necessarily notice.
* The upstream tests ran in GOPATH mode under go1.26.5, on 3 of the 4 test files of `authorizer`; `union`'s tests
  were not run.
* Part 1's open items still hold: reason and error text is compared by length only in the differential drivers;
  golean's own gate was not run; one single-run sweep did not finish in 900 s.
* The cold `lake build` of golean was done once (`LEAN_CC=gcc`, host-specific). The final `run.sh all` ran on that
  cached build and took 5 min 59 s; the `theorem` phase was then re-run with a forced kernel check (22 s).
* `run.sh` needs GitHub, go.dev and the local K8s repository (`K8S_REPO`).
