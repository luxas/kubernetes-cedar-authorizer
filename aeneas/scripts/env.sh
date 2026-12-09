# Source me: environment for building the Aeneas proof project on this host (glibc 2.26).
# LEAN_CC=gcc: Lean's bundled clang needs glibc >= 2.29. CI=1: Aeneas does not precompile AeneasMeta.
# The sysroot (scripts/make-sysroot.sh) gives `bv_decide` a working cadical.
toolchain="$HOME/.elan/toolchains/leanprover--lean4---v4.36.0"
export PATH="/local/home/luxask/code/aeneas-tools/lean-sysroot/bin:$PATH"
export LEAN_CC=gcc CI=1
export LIBRARY_PATH="$toolchain/lib:$toolchain/lib/glibc"
