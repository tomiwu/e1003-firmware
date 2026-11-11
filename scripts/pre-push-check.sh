#!/usr/bin/env bash
# Pre-push checks (issue 184). Full local CI via ci-local-gate for each tip SHA.
# Reads standard git pre-push stdin: <local_ref> <local_sha> <remote_ref> <remote_sha>
# Branch deletes (local_sha all zeros) skip the gate. Green results are cached by SHA.
# The gate runs against the current worktree; the tip SHA keys the green cache only.
# Override the gate with E1003_PRE_PUSH_GATE (tests). Cache dir: E1003_PRE_PUSH_CACHE.
# Do not use git push --no-verify. Level 3 (merge gate) covers that case.
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
cd "$ROOT"

# Git delete marker: forty ASCII zeros (built at runtime; avoid a long-hex privacy hit).
ZERO="$(printf '%040d' 0)"
GATE="${E1003_PRE_PUSH_GATE:-$ROOT/scripts/ci-local-gate.sh}"
CACHE_DIR="${E1003_PRE_PUSH_CACHE:-$(git rev-parse --git-common-dir)/e1003-pre-push-green}"

is_zero_oid() {
  [ "$1" = "$ZERO" ]
}

cache_hit() {
  [ -f "$CACHE_DIR/$1" ]
}

mark_green() {
  mkdir -p "$CACHE_DIR"
  # Record only the SHA marker. No secrets.
  printf 'green\n' >"$CACHE_DIR/$1"
}

elapsed_since() {
  echo "$(($(date +%s) - $1))"
}

run_gate_for_sha() {
  local sha="$1" start
  if cache_hit "$sha"; then
    echo "pre-push: SHA $sha already green (cache hit); skip ci-local-gate"
    return 0
  fi
  echo "pre-push: running ci-local-gate for SHA $sha"
  start=$(date +%s)
  # Gate masks secrets the same way as ci-local.sh. Do not print secret values.
  if ! "$GATE" all; then
    echo "pre-push: BLOCKED - ci-local-gate failed for $sha ($(elapsed_since "$start")s)" >&2
    echo "pre-push: fix the failures, or wait for the merge gate. Do not use --no-verify." >&2
    return 1
  fi
  mark_green "$sha"
  echo "pre-push: green for $sha ($(elapsed_since "$start")s); cached"
  return 0
}

# Collect unique tip SHAs from stdin (ignore deletes).
shas=()
declare -A seen=()
while read -r _local_ref local_sha remote_ref _remote_sha; do
  [ -n "${local_sha:-}" ] || continue
  if is_zero_oid "$local_sha"; then
    echo "pre-push: skip ci-local-gate for delete of ${remote_ref:-ref}"
    continue
  fi
  if [[ -n ${seen[$local_sha]+x} ]]; then
    continue
  fi
  seen[$local_sha]=1
  shas+=("$local_sha")
done

if ((${#shas[@]} == 0)); then
  echo "pre-push OK (no tip SHAs to check)"
  exit 0
fi

if [ ! -f "$GATE" ] && [ ! -x "$GATE" ]; then
  echo "pre-push: gate not found: $GATE" >&2
  exit 1
fi

for sha in "${shas[@]}"; do
  run_gate_for_sha "$sha" || exit 1
done

echo "pre-push OK"
exit 0
