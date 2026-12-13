#!/usr/bin/env bash
# (only recipes whose source is one of our git.example.invalid forks are checked)
# Refuse to build composite artifacts (initfs, images) while any recipe source is on a non-integration branch,
# unless the build is tagged with the issues those branches belong to.  Usage:
#   tools/sp3/build-guard.sh            -> lists off-branch recipes, exit 1 if any (use before an unrelated build)
#   ISSUES=35 tools/sp3/build-guard.sh  -> OK only if every off-branch recipe is named i<N>-* with N in $ISSUES
# On success prints the stamp (e.g. "i35") to use in the artifact name / /etc/sp3-build-issues.
cd "$(dirname "$0")/../.." || exit 2
bad=0; seen=""
for r in recipes/*/*/recipe.toml recipes/*/*/*/recipe.toml; do
    b=$(sed -n 's/^branch *= *"\(.*\)".*/\1/p' "$r" | head -1)
    # only our own forks that follow the branch model (issue branches i<N>-<slug>) are relevant
    grep -q 'git.example.invalid' "$r" || continue
    n=$(echo "$b" | sed -n 's/^i\([0-9]\+\)-.*/\1/p')
    [ -n "$n" ] || continue
    case ",${ISSUES:-}," in *",$n,"*) [ -n "$n" ] && { seen="$seen $n"; echo "ok: $r -> $b"; continue; } ;; esac
    echo "OFF-BRANCH: $r -> $b (issue ${n:-?} not in ISSUES='${ISSUES:-}')"; bad=1
done
# the actual source checkout must also match what the recipe names
for r in recipes/*/*/recipe.toml recipes/*/*/*/recipe.toml; do
    grep -q 'git.example.invalid' "$r" || continue
    d=$(dirname "$r")/source; [ -d "$d/.git" ] || continue
    want=$(sed -n 's/^branch *= *"\(.*\)".*/\1/p' "$r" | head -1); [ -n "$want" ] || continue
    have=$(git -C "$d" branch --show-current)
    [ "$have" = "$want" ] || { echo "warning: source mismatch: $d is on '$have', recipe says '$want' (cookbook resets it on build)"; }
done
[ $bad = 0 ] || exit 1
echo "stamp: $(echo $seen | tr ' ' '\n' | sort -un | sed 's/^/i/' | paste -sd- -)"
