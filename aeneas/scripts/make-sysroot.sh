#!/usr/bin/env bash
# Host workaround (glibc 2.26): a private Lean v4.36.0 sysroot whose `cadical` (used by `bv_decide`
# in Aeneas's library) runs under linuxbrew's glibc 2.39. The real binaries are copied (Lean finds
# `cadical` next to its own executable); lib/, include/, share/ are symlinks to the elan toolchain.
# The elan toolchain itself is not changed. Not needed on a host with glibc >= 2.29.
set -euo pipefail
toolchain="$HOME/.elan/toolchains/leanprover--lean4---v4.36.0"
sysroot="${1:-/local/home/luxask/code/aeneas-tools/lean-sysroot}"
glibc=/home/linuxbrew/.linuxbrew/opt/glibc@2.39/lib
mkdir -p "$sysroot/bin"
for d in lib include share src; do ln -sfn "$toolchain/$d" "$sysroot/$d"; done
for b in lean lake leanc leanmake leantar llvm-ar ld.lld clang; do cp -f "$toolchain/bin/$b" "$sysroot/bin/$b"; done
cp -f "$toolchain/bin/cadical" "$sysroot/bin/cadical.real"
cat > "$sysroot/bin/cadical" <<EOF
#!/bin/sh
exec $glibc/ld-linux-x86-64.so.2 --library-path $glibc:$toolchain/lib "$sysroot/bin/cadical.real" "\$@"
EOF
chmod +x "$sysroot/bin/cadical"
"$sysroot/bin/cadical" --version
