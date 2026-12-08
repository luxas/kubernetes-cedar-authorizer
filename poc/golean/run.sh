#!/usr/bin/env bash
# poc/golean/run.sh -- reproduce the whole PoC from a clean state.
#
#   WORK=/some/dir poc/golean/run.sh [phase...]      (phases: setup smoke k8s diff all; default all)
#
# Needs: git, python3 >= 3.11, curl, gcc, elan (lean v4.35.0 is installed by elan on first use), network.
# Everything is written under $WORK (default: poc/golean/.work, git-ignored) and poc/golean/results/.
# Nothing outside $WORK is touched; no system config is changed.
set -euo pipefail

HERE="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd -P)"
WORK="${WORK:-$HERE/.work}"; mkdir -p "$WORK"; WORK="$(cd "$WORK" && pwd -P)"
RES="$HERE/results"; mkdir -p "$RES"
GOLEAN_REV="${GOLEAN_REV:-5f46f193b0f1c81562e170263c71cabf6db9cd44}"
GOLEAN_URL="${GOLEAN_URL:-https://github.com/oathtech/golean}"
GO_VER=1.26.5
K8S_REPO="${K8S_REPO:-/home/luxask/code/kubernetes}"
K8S_REV="${K8S_REV:-2ee49d340c9}"
export PATH="$WORK/gotc/go/bin:$HOME/.elan/bin:$PATH"
export GOPATH="$WORK/gopath" GOCACHE="$WORK/gocache" GOTOOLCHAIN=local MATCHFILES="$WORK/matchfiles"
# This box's glibc (2.26) cannot run Lean's bundled clang; use the system gcc for the C step.
if ! "$HOME/.elan/toolchains/leanprover--lean4---v4.35.0/bin/clang" --version >/dev/null 2>&1; then
  export LEAN_CC=gcc LEAN_AR=ar
fi
G="$WORK/golean"
log() { printf '\n[%s] %s\n' "$(date +%H:%M:%S)" "$*"; }
timed() { local t0=$SECONDS; "$@"; echo "  (wall $((SECONDS - t0))s)"; }

# fe DIR OUT : the pinned native frontend under golean's pinned Go environment
fe() { ( cd "$G"; . scripts/go-env-pins.sh; env $GO_ENV_PINS GO111MODULE=off .tmp/nativefrontend --dir "$1" --out "${2:-/dev/null}" ); }
# gl ARGS... : the golean interpreter
gl() { ( cd "$G"; .lake/build/bin/golean "$@" ); }

setup() {
  log "versions"; { echo "date: $(date -u +%FT%TZ)"; echo "golean: $GOLEAN_REV"; echo "k8s: $K8S_REV"; } > "$RES/versions.txt"
  if [ ! -d "$G/.git" ]; then log "clone golean"; timed git clone -q "$GOLEAN_URL" "$G"; fi
  git -C "$G" checkout -q "$GOLEAN_REV"
  if ! go version 2>/dev/null | grep -q "go$GO_VER "; then
    log "download go$GO_VER into $WORK/gotc"; mkdir -p "$WORK/gotc"
    curl -sSfL -o "$WORK/gotc/go.tgz" "https://go.dev/dl/go$GO_VER.linux-amd64.tar.gz"
    tar -C "$WORK/gotc" -xzf "$WORK/gotc/go.tgz"
  fi
  { go version; lean --version; gcc --version | head -1; python3 --version; } >> "$RES/versions.txt" 2>&1
  [ -d "$G/deps/go/src" ] || { log "setup-deps (go source at the pin, full clone)"; ( cd "$G" && timed scripts/setup-deps --only go ); }
  [ -x "$G/.tmp/nativefrontend" ] || { log "build nativefrontend"; ( cd "$G" && timed env GO111MODULE=off go build -o .tmp/nativefrontend ./tools/nativefrontend ); }
  [ -x "$G/.lake/build/bin/golean" ] || { log "lake build golean"; ( cd "$G" && timed lake build golean ) > "$WORK/lakebuild.log" 2>&1 || { tail -20 "$WORK/lakebuild.log"; exit 1; }; tail -3 "$WORK/lakebuild.log"; }
  [ -x "$MATCHFILES" ] || ( cd "$HERE/tools/matchfiles" && GO111MODULE=off go build -o "$MATCHFILES" . )
  if [ ! -d "$WORK/k8s/vendor" ]; then
    log "export K8s sources at $K8S_REV (read-only git archive)"; mkdir -p "$WORK/k8s"
    git -C "$K8S_REPO" archive "$K8S_REV" staging/src/k8s.io vendor | tar -x -C "$WORK/k8s"
  fi
}

# oracle STAGED MAIN OUT : go run (go1.26.5, GOPATH mode) of a staged package plus a main
oracle() {
  local gp; gp="$(mktemp -d "$WORK/gp.XXXX")"
  mkdir -p "$gp/src/authz" "$gp/src/harness"; cp "$1"/*.go "$gp/src/authz/"
  for d in "$1"/*/; do ln -s "${d%/}" "$gp/src/$(basename "$d")"; done
  cp "$2" "$gp/src/harness/main.go"
  ( cd "$gp/src/harness" && GOPATH="$gp" GO111MODULE=off GOFLAGS= go run . ) > "$3"
  rm -rf "$gp"
}

smoke() {
  log "smoke: hand-written K8s-style package"
  local out="$WORK/smoke.json" t0=$SECONDS
  fe "$HERE/smoke" "$out"; echo "frontend wall $((SECONDS - t0))s, wire $(stat -c %s "$out") bytes"
  python3 "$HERE/wirestats.py" "$out" | head -1
  # same function under go run (GOPATH mode, go1.26.5), then compare through the golean interpreter
  ( cd "$HERE/smoke" && GO111MODULE=off go run smoke.go ) > "$RES/smoke-go.txt"
  python3 "$HERE/diffrun.py" "$G/.lake/build/bin/golean" "$out" "$RES/smoke-go.txt" | tee "$RES/smoke-summary.txt"
}

# stage NAME PKG [extra stage.py args] ; sets $WORK/st/NAME
stage() { local n=$1 p=$2; shift 2; mkdir -p "$WORK/st"; python3 "$HERE/stage.py" "$WORK/k8s" "$p" "$WORK/st/$n" "$@" | tail -1 | cut -c1-400; }

k8s() {
  log "K8s packages: stage + frontend, one at a time"
  local S="$HERE/stubs" M="$RES/matrix.tsv"
  printf 'target\ttier\tstaged_pkgs\tresult\tfirst_diagnostic\twire_bytes\tfrontend_s\n' > "$M"
  row() { # name pkg tier stubargs...
    local n=$1 p=$2 tier=$3; shift 3
    local o="$WORK/st/$n.json" t0=$SECONDS msg rc=0 np
    rm -f "$o"
    stage "$n.$tier" "$p" "$@" > "$WORK/st/$n.$tier.stage.txt"
    np=$(sed -n 's/^staged \([0-9]*\) packages.*/\1/p' "$WORK/st/$n.$tier.stage.txt")
    msg=$(fe "$WORK/st/$n.$tier" "$o" 2>&1 | head -1 | tr '\t\n' '  ' | cut -c1-420) || rc=$?
    if [ -s "$o" ]; then printf '%s\t%s\t%s\tWIRE WRITTEN\t-\t%s\t%s\n' "$n" "$tier" "$np" "$(stat -c %s "$o")" "$((SECONDS - t0))" >> "$M"
    else printf '%s\t%s\t%s\tREFUSED\t%s\t-\t%s\n' "$n" "$tier" "$np" "$msg" "$((SECONDS - t0))" >> "$M"; fi
  }
  local A=k8s.io/apiserver/pkg/authorization/authorizer
  # tier "asis": only import-path rewriting + gc file selection; tier "stub": + the 3 stubs in stubs/
  row authorizer       $A asis
  row authorizer       $A stub --stub "$S"
  row authorizer_iface $A stub --stub "$S" --only interfaces.go
  row union            k8s.io/apiserver/pkg/authorization/union stub --stub "$S"
  row webhook          k8s.io/apiserver/plugin/pkg/authorizer/webhook stub --stub "$S"
  row encoding         k8s.io/apiserver/pkg/apis/authorization/v1 stub --stub "$S"
  row filters          k8s.io/apiserver/pkg/endpoints/filters stub --stub "$S"
  row conditionsenforcer k8s.io/apiserver/pkg/admission/plugin/authorizer/conditionsenforcer stub --stub "$S"
  column -t -s$'\t' "$M" | cut -c1-260
  # per-declaration picture of every wire that was written
  for n in authorizer union; do
    [ -s "$WORK/st/$n.json" ] && python3 "$HERE/wirestats.py" "$WORK/st/$n.json" > "$RES/wirestats-$n.txt" && head -1 "$RES/wirestats-$n.txt"
  done
  # the static, whole-picture diagnostic of the authorizer closure WITHOUT stubs (type-checks the real closure)
  ( cd "$G" && timeout 600 scripts/lower-diagnose "$WORK/st/authorizer.stub" ) > "$RES/lower-diagnose-authorizer-stub.txt" 2>&1 || true
}

diffcheck() {
  log "differential: lowered authorizer (golean interpreter) vs go run (go1.26.5), same staged source"
  local st="$WORK/st/authorizer.diff"
  stage authorizer.diff k8s.io/apiserver/pkg/authorization/authorizer --stub "$HERE/stubs" >/dev/null
  cp "$HERE/drivers/authorizer_drive.go" "$st/"
  oracle "$st" "$HERE/drivers/authorizer_main.go.txt" "$RES/diff-go.txt"
  fe "$st" "$WORK/auth-driver.json"
  python3 "$HERE/wirestats.py" "$WORK/auth-driver.json" > "$RES/wirestats-authorizer-driver.txt"
  python3 "$HERE/diffrun.py" "$G/.lake/build/bin/golean" "$WORK/auth-driver.json" "$RES/diff-go.txt" | tee "$RES/diff-summary.txt"
}

main() {
  local phases=("$@"); [ ${#phases[@]} -eq 0 ] && phases=(all)
  for p in "${phases[@]}"; do
    case $p in
      setup) setup;; smoke) setup; smoke;; k8s) setup; k8s;; diff) setup; diffcheck;;
      all) setup; smoke; k8s; diffcheck;;
      *) echo "unknown phase $p" >&2; exit 2;;
    esac
  done
}
main "$@"
