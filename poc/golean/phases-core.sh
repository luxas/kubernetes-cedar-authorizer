# poc/golean/phases-core.sh -- sourced by run.sh. Phase: coreeq.
#
# The core types of the authorizer package: isolate them (isolate/core.json), lower them, and
# check the theorems of lean/CoreEq.lean with the Lean kernel.
# Uses from run.sh and phases-isolate.sh: HERE WORK RES G ISO log timed fe oracle mkcase.

# corepkg DIR WIRE: a lake package with golean, the mirror's authorizer model and lean/*.lean
corepkg() {
  local d=$1
  mkdir -p "$d/authorizer"
  cp "$HERE"/lean/GoProgram.lean "$HERE"/lean/Repr.lean "$d/"
  local f
  for f in CoreEq CoreDiff; do
    if [ -f "$HERE/lean/$f.lean" ]; then cp "$HERE/lean/$f.lean" "$d/"; fi
  done
  cp "$HERE/../../lean/mirror/authorizer/"{interfaces,conditionsmap,conditions,conditionsunion,evaluate}.lean "$d/authorizer/"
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
    echo 'name = "Poc"'
    if [ -f "$HERE/lean/CoreEq.lean" ]; then echo 'roots = ["GoProgram", "Repr", "CoreEq"]'; else echo 'roots = ["GoProgram", "Repr"]'; fi
  } > "$d/lakefile.toml"
  # the wire is read at elaboration time and lake does not track it: rebuild what depends on it
  find "$d/.lake/build" \( -name 'Repr.*' -o -name 'CoreEq.*' \) -delete 2>/dev/null || true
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
  log "coreeq: kernel-check lean/Repr.lean and lean/CoreEq.lean"
  ( cd "$d" && timed lake build Poc ) > "$WORK/coreeq-build.log" 2>&1 || { grep -v '^✔' "$WORK/coreeq-build.log" | tail -30 | cut -c1-600; exit 1; }
  grep -v '^✔' "$WORK/coreeq-build.log" | tail -4 | cut -c1-300
}
