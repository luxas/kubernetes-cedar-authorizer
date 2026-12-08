# poc/golean/phases-isolate.sh -- sourced by run.sh. Phases: isolate, isodiff, theorem.
#
# Isolation (tools/isolate), modelled on github.com/luxas/go-to-rust: keep only the declarations
# reachable from the pure conditional-authorization code, verbatim, as a GOPATH tree; then lower
# that tree with golean, compare with real Go, and prove one function equal to the Lean model.
# Uses from run.sh: HERE WORK RES G log timed fe oracle.

ISO="$WORK/iso"

isolate() {
  log "isolate: build tools/isolate and cut the pure code out of the K8s tree (3 configs)"
  ( cd "$HERE/tools/isolate" && GO111MODULE=off go vet . && GO111MODULE=off go build -o "$WORK/isolate" . )
  export GOROOT; GOROOT="$(go env GOROOT)"; export CGO_ENABLED=0
  local c
  for c in test golean fromparts; do
    "$WORK/isolate" -tree "$WORK/k8s" -config "$HERE/isolate/$c.json" -out "$ISO/$c"
    cp "$ISO/$c/ISOLATION.txt" "$RES/isolation-$c.txt"
    [ -z "$(gofmt -l "$ISO/$c/src")" ] || { echo "not gofmt-clean: $c"; exit 1; }
    ( cd "$ISO/$c/src" && GOPATH="$ISO/$c" GO111MODULE=off GOFLAGS= go vet ./... )
    # independent of the tool: which lines of the output are not upstream lines?
    python3 "$HERE/verbatim.py" "$WORK/k8s" "$ISO/$c" > "$RES/isolation-verbatim-$c.txt"
    head -1 "$RES/isolation-verbatim-$c.txt"
  done
  # determinism: a second run writes identical bytes
  "$WORK/isolate" -tree "$WORK/k8s" -config "$HERE/isolate/golean.json" -out "$WORK/iso-again" >/dev/null
  diff -r "$ISO/golean" "$WORK/iso-again" && echo "second isolate run: identical output"
  log "isolate: upstream Kubernetes unit tests on the isolated, iterator-rewritten tree (real Go)"
  ( cd "$ISO/test/src" && GOPATH="$ISO/test" GO111MODULE=off GOFLAGS= go test -count=1 -v k8s_io/apiserver/pkg/authorization/authorizer ) > "$RES/isolated-go-test.txt" 2>&1 \
    || { tail -20 "$RES/isolated-go-test.txt"; exit 1; }
  echo "go test: $(grep -c '^=== RUN' "$RES/isolated-go-test.txt") tests and subtests run, $(grep -c -- '--- FAIL' "$RES/isolated-go-test.txt" || true) failed; $(tail -1 "$RES/isolated-go-test.txt")" | tee "$RES/isolated-go-test-summary.txt"
}

# mkcase NAME VARIANT ROOTPKGDIR DRIVERFILE...: a golean case directory. The isolated tree is
# copied in; the files of ROOTPKGDIR (relative to the tree, may be "") and the driver files
# form the root package.
mkcase() {
  local n=$1 variant=$2 root=$3; shift 3
  local c="$WORK/case/$n"
  mkdir -p "$c"; find "$c" -mindepth 1 -delete
  cp -r "$ISO/$variant/src/"* "$c/"
  [ -z "$root" ] || cp "$ISO/$variant/src/$root/"*.go "$c/"
  [ $# -eq 0 ] || cp "$@" "$c/"
}

isodiff() {
  log "isodiff: lowered ISOLATED code (golean interpreter) vs go run; includes the iterator paths"
  local pk
  for pk in authorizer union; do
    mkcase "iso-$pk" golean "k8s_io/apiserver/pkg/authorization/$pk" "$HERE/drivers/iso/${pk}_drive.go"
    oracle "$WORK/case/iso-$pk" "$HERE/drivers/iso/${pk}_main.go.txt" "$RES/isodiff-$pk-go.txt"
    fe "$WORK/case/iso-$pk" "$WORK/case/iso-$pk.json"
    python3 "$HERE/wirestats.py" "$WORK/case/iso-$pk.json" > "$RES/wirestats-iso-$pk.txt"
    echo "wire $(stat -c %s "$WORK/case/iso-$pk.json") bytes; $(head -1 "$RES/wirestats-iso-$pk.txt"); root-package declarations quarantined: $(sed -n '/^root package/,$p' "$RES/wirestats-iso-$pk.txt" | grep -c '^  STUB' || true)" | tee "$RES/isodiff-$pk-wire.txt"
    python3 "$HERE/diffrun.py" "$G/.lake/build/bin/golean" "$WORK/case/iso-$pk.json" "$RES/isodiff-$pk-go.txt" | tee "$RES/isodiff-$pk-summary.txt"
  done
  log "isodiff: non-vacuity, pociter.Collect/Collect2 drop the last element in the lowered copy only"
  mkcase iso-authorizer-mut golean "k8s_io/apiserver/pkg/authorization/authorizer" "$HERE/drivers/iso/authorizer_drive.go"
  python3 "$HERE/mutate.py" iter "$WORK/case/iso-authorizer-mut/pociter/pociter.go"
  fe "$WORK/case/iso-authorizer-mut" "$WORK/case/iso-authorizer-mut.json"
  grep -E '^(DriveEval|DrivePartial) ' "$RES/isodiff-authorizer-go.txt" > "$WORK/isodiff-iter-rows.txt"
  python3 "$HERE/diffrun.py" "$G/.lake/build/bin/golean" "$WORK/case/iso-authorizer-mut.json" "$WORK/isodiff-iter-rows.txt" | tee "$RES/isodiff-mutation-summary.txt"
  grep -q "MISMATCH" "$RES/isodiff-mutation-summary.txt"
}

# isoprobe: the four packages that did not lower as whole packages (results/matrix.tsv). For each:
# isolate the one file that holds the authorization logic, compile it, and hand it to the frontend.
# Records how far each gets; nothing is run in the interpreter here.
isoprobe() {
  log "isoprobe: isolation of the four packages that did not lower as whole packages"
  export GOROOT; GOROOT="$(go env GOROOT)"; export CGO_ENABLED=0
  local M="$RES/isoprobe.tsv" n pkgdir msg vet wire rootok rootstub
  printf 'target\tisolate\tgo_build\tfrontend\twire_bytes\troot_decls_lowered\troot_decls_quarantined\tfirst_diagnostic\n' > "$M"
  while read -r n pkgdir; do
    msg=$("$WORK/isolate" -tree "$WORK/k8s" -config "$HERE/isolate/probe-$n.json" -out "$ISO/probe-$n" 2>&1 | tr '\t\n' '  ' | cut -c1-330) || true
    if [ ! -f "$ISO/probe-$n/ISOLATION.txt" ]; then
      printf '%s\tFAILED\t-\t-\t-\t-\t-\t%s\n' "$n" "$msg" >> "$M"; continue
    fi
    cp "$ISO/probe-$n/ISOLATION.txt" "$RES/isolation-probe-$n.txt"
    vet=ok; ( cd "$ISO/probe-$n/src" && GOPATH="$ISO/probe-$n" GO111MODULE=off GOFLAGS= go build ./... ) > "$WORK/probe-$n-vet.log" 2>&1 || vet=FAILED
    mkcase "probe-$n" "probe-$n" "$pkgdir"
    rm -f "$WORK/case/probe-$n.json"
    wire=$(fe "$WORK/case/probe-$n" "$WORK/case/probe-$n.json" 2>&1 | head -1 | tr '\t\n' '  ' | cut -c1-330) || true
    if [ -s "$WORK/case/probe-$n.json" ]; then
      python3 "$HERE/wirestats.py" "$WORK/case/probe-$n.json" > "$RES/wirestats-probe-$n.txt"
      rootok=$(sed -n '/^root package/,$p' "$RES/wirestats-probe-$n.txt" | grep -c '^  ok' || true)
      rootstub=$(sed -n '/^root package/,$p' "$RES/wirestats-probe-$n.txt" | grep -c '^  STUB' || true)
      printf '%s\t%s\t%s\tWIRE WRITTEN\t%s\t%s\t%s\t-\n' "$n" "$(echo "$msg" | sed 's/ ->.*//;s/^isolate: //')" "$vet" "$(stat -c %s "$WORK/case/probe-$n.json")" "$rootok" "$rootstub" >> "$M"
    else
      printf '%s\t%s\t%s\tREFUSED\t-\t-\t-\t%s\n' "$n" "$(echo "$msg" | sed 's/ ->.*//;s/^isolate: //')" "$vet" "$wire" >> "$M"
    fi
  done <<LIST
encoding k8s_io/apiserver/pkg/apis/authorization/v1
conditionsenforcer k8s_io/apiserver/pkg/admission/plugin/authorizer/conditionsenforcer
filters k8s_io/apiserver/pkg/endpoints/filters
webhook k8s_io/apiserver/plugin/pkg/authorizer/webhook
LIST
  column -t -s$'\t' "$M" | cut -c1-250
}

# proofpkg DIR WIRE: a lake package with golean, the mirror's authorizer model and lean/*.lean
proofpkg() {
  local d=$1
  mkdir -p "$d/authorizer"
  cp "$HERE"/lean/*.lean "$d/"
  cp "$HERE/../../lean/mirror/authorizer/"{interfaces,conditionsmap,conditions}.lean "$d/authorizer/"
  cp "$2" "$d/fromparts-wire.json"
  cp "$G/lean-toolchain" "$d/"
  {
    echo 'name = "pocproof"'
    echo '[[require]]'
    echo 'name = "GoLean"'
    echo "path = \"$G\""
    echo '[[lean_lib]]'
    echo 'name = "K8sMirror"'
    echo 'roots = ["authorizer"]'
    echo 'globs = ["authorizer.+"]'
    echo 'leanOptions = { autoImplicit = false }'
    echo '[[lean_lib]]'
    echo 'name = "Poc"'
    echo 'roots = ["GoProgram", "FromParts"]'
  } > "$d/lakefile.toml"
}

theorem() {
  log "theorem: ConditionsAwareDecisionFromParts, lowered Go = Lean model (kernel-checked)"
  mkcase fromparts fromparts "" "$HERE/drivers/fromparts/fromparts.go"
  fe "$WORK/case/fromparts" "$WORK/case/fromparts.json"
  echo "wire $(stat -c %s "$WORK/case/fromparts.json") bytes; $(python3 "$HERE/wirestats.py" "$WORK/case/fromparts.json" | head -1)" | tee "$RES/theorem-wire.txt"
  local d="$WORK/proofpkg"
  proofpkg "$d" "$WORK/case/fromparts.json"
  # force the kernel check to run again even when nothing changed since the last run
  find "$d/.lake/build" -name 'FromParts.*' -delete 2>/dev/null || true
  ( cd "$d" && timed lake build Poc ) > "$WORK/theorem-build.log" 2>&1 || { tail -20 "$WORK/theorem-build.log"; exit 1; }
  grep -v '^✔' "$WORK/theorem-build.log" | tail -4
  {
    echo 'import FromParts'
    echo '#check @Poc.FromParts.go_eq_lean'
    echo '#print axioms Poc.FromParts.go_eq_lean'
    echo '#print axioms Poc.FromParts.strErr_is_StrErr'
    echo '#print axioms Poc.FromParts.go_unknown_decision_is_deny'
  } > "$d/Axioms.lean"
  ( cd "$d" && lake env lean Axioms.lean ) 2>&1 | tee "$RES/theorem.txt"
  grep -q "'Poc.FromParts.go_eq_lean' depends on axioms: \[propext, Classical.choice, Quot.sound\]" "$RES/theorem.txt"

  log "theorem: three-way run on samples (real Go / golean interpreter / Lean model)"
  oracle "$WORK/case/fromparts" "$HERE/drivers/fromparts/main.go.txt" "$RES/fromparts-go.txt"
  ( cd "$d" && lake env lean FromPartsDiff.lean ) > "$WORK/fromparts-lean.txt" 2>&1
  grep '^I ' "$WORK/fromparts-lean.txt" | cut -c3- > "$RES/fromparts-golean.txt"
  grep '^M ' "$WORK/fromparts-lean.txt" | cut -c3- > "$RES/fromparts-model.txt"
  {
    echo "real Go lines: $(wc -l < "$RES/fromparts-go.txt")"
    if diff "$RES/fromparts-go.txt" "$RES/fromparts-golean.txt" > /dev/null; then
      echo "golean interpreter == real Go: $(wc -l < "$RES/fromparts-golean.txt") lines identical"
    else
      echo "golean interpreter != real Go"
    fi
    if diff <(grep '^[012]|' "$RES/fromparts-go.txt") "$RES/fromparts-model.txt" > /dev/null; then
      echo "Lean model == real Go: $(wc -l < "$RES/fromparts-model.txt") lines identical (decisions 0, 1, 2; the model has no other decision)"
    else
      echo "Lean model != real Go"
    fi
  } | tee "$RES/fromparts-3way.txt"
  if grep -q '!=' "$RES/fromparts-3way.txt"; then exit 1; fi

  log "theorem: non-vacuity, each mutation must make the kernel reject go_eq_lean"
  local m mdir
  : > "$RES/theorem-mutations.txt"
  for m in encoding model go; do
    mdir="$WORK/proofmut/$m"
    mkdir -p "$mdir"
    proofpkg "$mdir" "$WORK/case/fromparts.json"
    case $m in
      encoding)
        grep -q '| .allow r e => some (goCAD 11 r e)' "$mdir/FromParts.lean"
        sed -i 's/| .allow r e => some (goCAD 11 r e)/| .allow r e => some (goCAD 12 r e)/' "$mdir/FromParts.lean" ;;
      model)
        grep -q '  | .Allow => .allow reason err' "$mdir/authorizer/conditions.lean"
        sed -i 's/  | .Allow => .allow reason err/  | .Allow => .noOpinion reason err/' "$mdir/authorizer/conditions.lean" ;;
      go)
        mkcase fromparts-mut fromparts "" "$HERE/drivers/fromparts/fromparts.go"
        python3 "$HERE/mutate.py" fromparts "$WORK/case/fromparts-mut/k8s_io/apiserver/pkg/authorization/authorizer/conditions.go"
        fe "$WORK/case/fromparts-mut" "$mdir/fromparts-wire.json" ;;
    esac
    if ( cd "$mdir" && lake build Poc ) > "$WORK/proofmut-$m.log" 2>&1; then
      echo "mutation $m: theorem still accepted  <-- VACUOUS" | tee -a "$RES/theorem-mutations.txt"
      exit 1
    else
      echo "mutation $m: rejected: $(grep -m1 'error: FromParts.lean' "$WORK/proofmut-$m.log" | cut -c1-120)" | tee -a "$RES/theorem-mutations.txt"
    fi
  done
}
