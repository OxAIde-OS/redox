#!/bin/bash
# Attach the host gdb to QEMU's gdb stub (tools/arm/qemu-virt.sh -g or -G) with
# the aarch64 kernel's symbols loaded.
#
#   tools/arm/gdb-kernel.sh [extra gdb args]     e.g. -ex 'b kstart' -ex c
set -euo pipefail
ROOT=$(cd "$(dirname "$0")/../.." && pwd)
K=""
for f in "$ROOT"/recipes/core/kernel/target/aarch64-unknown-redox/build/kernel.sym \
         "$ROOT"/recipes/core/kernel/target/aarch64-unknown-redox/build/kernel; do
	[ -f "$f" ] && { K=$f; break; }; done
[ -n "$K" ] || { echo "no aarch64 kernel build found under recipes/core/kernel/target"; exit 1; }
exec gdb -q "$K" -ex "set architecture aarch64" -ex "target remote localhost:1234" "$@"
