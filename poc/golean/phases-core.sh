# poc/golean/phases-core.sh -- sourced by run.sh. Phases: coreeq, coremut.
#
# The core types of the authorizer package: isolate them (isolate/core.json), lower them, and
# check the theorems of lean/CoreEq.lean (unconditional decisions, evaluation results),
# lean/MapEq.lean and lean/MapCad*.lean (ConditionsMap, up to 2 conditions per effect), both
# against the mirror, and lean/SpecEq.lean and lean/SpecMapEq.lean (the same Go code against the
# spec lean/K8sAuthz/Spec) with the Lean kernel. Then the axiom audit and the sample run against real Go.
# Uses from run.sh and phases-isolate.sh: HERE WORK RES G ISO log timed fe oracle mkcase.

CORE_THEOREM_FILES="CoreEq MapEq MapCadEq MapCadAccEq MapCadFailClosedA MapCadFailClosedB MapCadFailClosedEq MapCadSplitEq SpecEq SpecMapEq"

# corepkg DIR WIRE: a lake package with golean, the mirror's authorizer model and lean/*.lean
corepkg() {
  local d=$1 f
  mkdir -p "$d/authorizer"
  for f in GoProgram Repr Heap SpecRepr $CORE_THEOREM_FILES CoreAxioms CoreDiff; do
    cp "$HERE/lean/$f.lean" "$d/"
  done
  cp "$HERE/../../lean/mirror/authorizer/"{interfaces,conditionsmap,conditions,conditionsunion,evaluate}.lean "$d/authorizer/"
  # the spec of branch 2-lean-interface, unchanged (it builds under golean's Lean version)
  mkdir -p "$d/K8sAuthz/Spec"
  cp "$HERE/../../lean/K8sAuthz/Spec/"*.lean "$d/K8sAuthz/Spec/"
  cp "$2" "$d/core-wire.json"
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
    echo 'name = "K8sSpec"'
    echo 'roots = ["K8sAuthz"]'
    echo 'globs = ["K8sAuthz.+"]'
    echo 'leanOptions = { autoImplicit = false }'
    echo '[[lean_lib]]'
    echo 'name = "Poc"'
    echo 'roots = ["GoProgram", "Repr", "Heap", "CoreEq", "MapEq", "MapCadEq", "MapCadAccEq", "MapCadFailClosedA", "MapCadFailClosedB", "MapCadFailClosedEq", "MapCadSplitEq", "SpecRepr", "SpecEq", "SpecMapEq"]'
  } > "$d/lakefile.toml"
  # the wire is read at elaboration time and lake does not track it: rebuild what depends on it
  find "$d/.lake/build" \( -name 'Repr.*' -o -name 'Heap.*' -o -name 'CoreEq.*' -o -name 'Map*.*' -o -name 'Spec*.*' \) -delete 2>/dev/null || true
}

corecase() {
  export GOROOT; GOROOT="$(go env GOROOT)"; export CGO_ENABLED=0
  "$WORK/isolate" -tree "$WORK/k8s" -config "$HERE/isolate/core.json" -out "$ISO/core"
  cp "$ISO/core/ISOLATION.txt" "$RES/isolation-core.txt"
  python3 "$HERE/verbatim.py" "$WORK/k8s" "$ISO/core" > "$RES/isolation-verbatim-core.txt"
  head -1 "$RES/isolation-verbatim-core.txt"
  mkcase core core "" "$HERE/drivers/core/core.go"
  fe "$WORK/case/core" "$WORK/case/core.json"
  echo "wire $(stat -c %s "$WORK/case/core.json") bytes; $(python3 "$HERE/wirestats.py" "$WORK/case/core.json" | head -1)" | tee "$RES/coreeq-wire.txt"
}

coreeq() {
  log "coreeq: isolate and lower the core types (isolate/core.json)"
  corecase
  local d="$WORK/corepkg"
  corepkg "$d" "$WORK/case/core.json"
  log "coreeq: kernel-check lean/CoreEq.lean, lean/Map*.lean (mirror), lean/Spec*.lean (spec)"
  ( cd "$d" && timed python3 "$HERE/peak.py" lake build Poc ) > "$WORK/coreeq-build.log" 2>&1 || { grep -v '^✔' "$WORK/coreeq-build.log" | tail -30 | cut -c1-600; exit 1; }
  grep -v '^✔' "$WORK/coreeq-build.log" | tail -4 | cut -c1-300
  grep -E '^(✔|ℹ) .*Built (CoreEq|MapEq|MapCad|SpecEq|SpecMapEq)' "$WORK/coreeq-build.log" | sed 's/^[^B]*Built //' | tr '\n' ' ' > "$RES/coreeq-kernel-time.txt"
  grep 'peak_rss' "$WORK/coreeq-build.log" >> "$RES/coreeq-kernel-time.txt"
  cat "$RES/coreeq-kernel-time.txt"
  log "coreeq: axiom audit of every theorem in Poc.Core"
  ( cd "$d" && lake env lean CoreAxioms.lean ) > "$RES/coreeq-axioms.txt" 2>&1 || { tail -5 "$RES/coreeq-axioms.txt"; exit 1; }
  tail -1 "$RES/coreeq-axioms.txt"

  log "coreeq: three-way run on samples (real Go / golean interpreter / Lean mirror)"
  oracle "$WORK/case/core" "$HERE/drivers/core/main.go.txt" "$RES/coreeq-go.txt"
  ( cd "$d" && lake env lean CoreDiff.lean ) > "$WORK/coreeq-lean.txt" 2>&1
  grep '^I ' "$WORK/coreeq-lean.txt" | cut -c3- > "$RES/coreeq-golean.txt"
  grep '^M ' "$WORK/coreeq-lean.txt" | cut -c3- > "$RES/coreeq-model.txt"
  {
    echo "real Go lines: $(wc -l < "$RES/coreeq-go.txt")"
    if diff "$RES/coreeq-go.txt" "$RES/coreeq-golean.txt" > /dev/null; then
      echo "golean interpreter == real Go: $(wc -l < "$RES/coreeq-golean.txt") lines identical"
    else
      echo "golean interpreter != real Go"
    fi
    if diff <(grep -v '^3|7|' "$RES/coreeq-go.txt") "$RES/coreeq-model.txt" > /dev/null; then
      echo "Lean mirror == real Go: $(wc -l < "$RES/coreeq-model.txt") lines identical (every line except FromParts(7), which the mirror has no value for)"
    else
      echo "Lean mirror != real Go"
    fi
  } | tee "$RES/coreeq-3way.txt"
  if grep -q '!=' "$RES/coreeq-3way.txt"; then exit 1; fi
}

# coremut: each mutation must make the kernel reject exactly the theorems named for it.
# Mutations of the Go code are lowered again; the others edit a copy of the Lean files.
# The mutations run COREMUT_JOBS (default 1) at a time: in one full check the largest Lean process
# reaches about 28 GB and several run side by side. Each is a full kernel check of every
# theorem file.
# A theorem derived from a rejected lemma of the same file has no error of its own (Lean goes on
# with the failed lemma as if it held), so it is not in the list: spec-map names the two agreement
# lemmas, not the two function theorems of SpecMapEq.lean that use them.

# onemut KIND WHERE WANT: writes one line to $WORK/coremut-KIND.result
onemut() {
  local kind=$1 where=$2 want=$3 got mdir="$WORK/coremut/$1" f files=""
  for f in $CORE_THEOREM_FILES; do files="$files $HERE/lean/$f.lean"; done
  mkdir -p "$mdir"
  case $where in
    *.go)
      mkcase "core-mut-$kind" core "" "$HERE/drivers/core/core.go"
      python3 "$HERE/mutate.py" "$kind" "$WORK/case/core-mut-$kind/k8s_io/apiserver/pkg/authorization/authorizer/$where"
      fe "$WORK/case/core-mut-$kind" "$WORK/case/core-mut-$kind.json"
      corepkg "$mdir" "$WORK/case/core-mut-$kind.json" ;;
    *)
      corepkg "$mdir" "$WORK/case/core.json"
      python3 "$HERE/mutate.py" "$kind" "$mdir/$where" ;;
  esac
  if ( cd "$mdir" && lake build Poc ) > "$WORK/coremut-$kind.log" 2>&1; then
    echo "mutation $kind: every theorem still accepted  <-- VACUOUS" > "$WORK/coremut-$kind.result"; return
  fi
  got=$(python3 "$HERE/failing.py" "$WORK/coremut-$kind.log" $files)
  if [ "$got" = "$want" ]; then
    echo "mutation $kind: rejected exactly: $got" > "$WORK/coremut-$kind.result"
  else
    echo "mutation $kind: rejected [$got], expected [$want]  <-- UNEXPECTED" > "$WORK/coremut-$kind.result"
  fi
}

coremut() {
  log "coremut: non-vacuity of the core theorems (10 mutations, each a full kernel check)"
  local M="$RES/coreeq-mutations.txt" kind where want kinds="" running=0 jobs="${COREMUT_JOBS:-1}"
  while IFS='|' read -r kind where want; do
    kinds="$kinds $kind"
    rm -f "$WORK/coremut-$kind.result"
    ( onemut "$kind" "$where" "$want" ) > "$WORK/coremut-$kind.out" 2>&1 &
    running=$((running + 1))
    # a full check peaks at several GB per theorem file: run COREMUT_JOBS at a time
    if [ "$running" -ge "$jobs" ]; then wait; running=0; fi
  done <<LIST
core-parts|conditions.go|unconditionalPartsOrError_eq unconditionalPartsOrFailClosed_eq
core-possible|conditions.go|possibleDecisions_eq specPossibleDecisions_eq
core-reason|conditions.go|reason_eq unconditionalPartsOrError_eq unconditionalPartsOrFailClosed_eq
map-possible|conditionsmap.go|SpecMapEq:not-built mapCadPossibleDecisions_eq mapPossibleDecisions_eq
map-length|conditionsmap.go|SpecMapEq:not-built mapLength_eq
model-uncond|authorizer/conditions.lean|isUnconditional_eq
spec-map|K8sAuthz/Spec/ConditionsMap.lean|specMapDec_possibleDecisions_agree specMap_possibleDecisions_agree
spec-uncond|K8sAuthz/Spec/ConditionsAwareDecision.lean|specContainsUnconditionalAllowOrDeny_eq
repr-set|Repr.lean|SpecMapEq:not-built mapCadPossibleDecisions_eq mapPossibleDecisions_eq possibleDecisions_eq specPossibleDecisions_eq
repr-tag|Heap.lean|MapCadFailClosedEq:not-built SpecMapEq:not-built failClosed_000 failClosed_001 failClosed_010 failClosed_011 failClosed_100 failClosed_101 failClosed_110 failClosed_111 failClosed_text_go mapCadFailureDecision_eq mapCadPossibleDecisions_eq mapContainsUnconditionalAllowOrDeny_eq mapIsAllow_eq mapIsConditionsMap_eq mapIsUnconditional_eq mapUnconditionalPartsOrError_eq
LIST
  wait
  : > "$M"
  for kind in $kinds; do
    if [ -f "$WORK/coremut-$kind.result" ]; then cat "$WORK/coremut-$kind.result" >> "$M"
    else echo "mutation $kind: no result (see $WORK/coremut-$kind.out)  <-- UNEXPECTED" >> "$M"; fi
  done
  cat "$M"
  if grep -q -- '<--' "$M"; then exit 1; fi
}
