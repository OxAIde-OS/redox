#!/bin/sh
# Record a hot-swapped file in /etc/build-info.local (OxAIde-OS/redox#14): `path sha256 source`, one line per file.
# init counts the lines and prints "+N local overrides" in the boot summary.
#   scripts/build-info-local-add.sh INSTALLED_PATH SOURCE_DESCRIPTION [ROOT]
# ROOT is the root of the target filesystem (default /: run it on the board, or on the host against a mounted root).
# The sha is of the file as installed under ROOT; INSTALLED_PATH is the path inside the target.
P=${1:?usage: build-info-local-add.sh INSTALLED_PATH SOURCE [ROOT]}
SRC=${2:?source description}
ROOT=${3:-/}
F=${ROOT%/}$P
SHA=$(sha256sum "$F" | cut -d ' ' -f 1) || exit 1
mkdir -p "${ROOT%/}/etc"
echo "$P $SHA $SRC" >> "${ROOT%/}/etc/build-info.local"
