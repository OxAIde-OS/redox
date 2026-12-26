#!/bin/sh
# Check that a boot log shows the expected image build ID (OxAIde-OS/redox#14). Board/test scripts call this right after boot.
#   scripts/check-build-id.sh LOG [EXPECTED_IMAGE_ID]
# EXPECTED_IMAGE_ID defaults to $EXPECT_BID, else to the contents of $IMAGE_ID_FILE (e.g. build/aarch64/<config>/image-id).
# Looks at the LAST "build: image ..." line of the log (the latest boot). Exit 0: line present, image id as expected, no
# MISMATCH and no unknown ("?") part. 1: no build line (old or non-instrumented image). 2: other image id. 3: MISMATCH/unknown part.
# The line is always printed (stdout) so it ends up in the test log.
LOG=${1:?usage: check-build-id.sh LOG [EXPECTED_IMAGE_ID]}
EXP=${2:-${EXPECT_BID:-}}
[ -z "$EXP" ] && [ -n "${IMAGE_ID_FILE:-}" ] && EXP=$(cat "$IMAGE_ID_FILE" 2>/dev/null)
LINE=$(grep -a 'build: image ' "$LOG" | tail -n 1 | sed 's/\x1b\[[0-9;?]*[a-zA-Z]//g; s/.*\(build: image\)/\1/')
if [ -z "$LINE" ]; then echo "BUILD-ID: no 'build: image' line in $LOG (stale or uninstrumented image?)"; exit 1; fi
echo "BUILD-ID: $LINE"
case "$LINE" in *MISMATCH*) echo "BUILD-ID: FAIL mismatch reported by init"; exit 3;; esac
case "$LINE" in *" ? "*) echo "BUILD-ID: FAIL a part reports no id"; exit 3;; esac
GOT=$(echo "$LINE" | sed 's/^build: image \([^ ]*\) .*/\1/')
if [ -n "$EXP" ] && [ "$GOT" != "$EXP" ]; then echo "BUILD-ID: FAIL image id $GOT, expected $EXP"; exit 2; fi
[ -z "$EXP" ] && echo "BUILD-ID: (no expected id given: only checked that the line is consistent)"
echo "BUILD-ID: ok"
