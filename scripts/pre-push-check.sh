#!/usr/bin/env bash
# Pre-push checks (issue 184). Full local CI via ci-local-gate for each tip SHA.
# Reads standard git pre-push stdin: <local_ref> <local_sha> <remote_ref> <remote_sha>
# Branch deletes (local_sha all zeros) skip the gate. Green results are cached by SHA.
# The gate must check the tree of the pushed SHA. If the current worktree is clean and
# HEAD is that SHA, the gate runs in place. If not (for example the loop pushes an issue
# branch from the loop clone while main is checked out), the gate runs in a separate,
# reused worktree at the pushed SHA. Reuse keeps file times, so cargo builds stay warm.
# Override the gate with E1003_PRE_PUSH_GATE (tests). Cache dir: E1003_PRE_PUSH_CACHE.
# Gate worktree: E1003_PRE_PUSH_WORKTREE (default: <clone>-pre-push-wt next to the clone).
# Do not use git push --no-verify. Level 3 (merge gate) covers that case.
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
cd "$ROOT"

# Git delete marker: forty ASCII zeros (built at runtime; avoid a long-hex privacy hit).
ZERO="$(printf '%040d' 0)"
GATE_OVERRIDE="${E1003_PRE_PUSH_GATE:-}"
COMMON_DIR="$(cd "$(git rev-parse --git-common-dir)" && pwd)"
CACHE_DIR="${E1003_PRE_PUSH_CACHE:-$COMMON_DIR/e1003-pre-push-green}"
GATE_WT="${E1003_PRE_PUSH_WORKTREE:-$(dirname "$COMMON_DIR")-pre-push-wt}"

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

# Print the directory whose tree is the pushed SHA. Make the gate worktree if needed.
tree_for_sha() { # sha
  local sha="$1"
  if [ "$(git rev-parse HEAD)" = "$sha" ] && [ -z "$(git status --porcelain --untracked-files=no)" ]; then
    echo "$ROOT"
    return 0
  fi
  if [ -e "$GATE_WT/.git" ]; then
    git -C "$GATE_WT" checkout --quiet --force --detach "$sha" >&2 || return 1
  else
    git worktree prune >&2 || true
    git worktree add --quiet --force --detach "$GATE_WT" "$sha" >&2 || return 1
  fi
  # Remove untracked files from an earlier run. Keep ignored files (build caches, .embuild).
  git -C "$GATE_WT" clean -fdq >&2 || return 1
  # The firmware self-check build writes about 5 GB into fw/e1003-fw/target. Share the
  # main clone's dir (cargo locks it) so a second copy does not fill the disk.
  local main_fw_target
  main_fw_target="$(dirname "$COMMON_DIR")/fw/e1003-fw/target"
  if [ -d "$main_fw_target" ] && [ -d "$GATE_WT/fw/e1003-fw" ] && [ ! -e "$GATE_WT/fw/e1003-fw/target" ]; then
    ln -s "$main_fw_target" "$GATE_WT/fw/e1003-fw/target"
  fi
  echo "$GATE_WT"
}

run_gate_for_sha() {
  local sha="$1" start tree gate
  if cache_hit "$sha"; then
    echo "pre-push: SHA $sha already green (cache hit); skip ci-local-gate"
    return 0
  fi
  if ! tree=$(tree_for_sha "$sha"); then
    echo "pre-push: BLOCKED - cannot make a worktree at $sha ($GATE_WT)" >&2
    return 1
  fi
  gate="${GATE_OVERRIDE:-$tree/scripts/ci-local-gate.sh}"
  if [ ! -f "$gate" ] && [ ! -x "$gate" ]; then
    echo "pre-push: gate not found: $gate" >&2
    return 1
  fi
  echo "pre-push: running ci-local-gate for SHA $sha in $tree"
  start=$(date +%s)
  # Gate masks secrets the same way as ci-local.sh. Do not print secret values.
  # Keep the full gate output in a local log (mode 600). Callers often drop stdout,
  # so on a red result print the failed job rows and error lines to stderr.
  local log="$COMMON_DIR/e1003-pre-push-last.log"
  if ! (umask 077 && cd "$tree" && "$gate" all) >"$log" 2>&1; then
    cat "$log"
    grep -E '^\| [a-z-]+ \| FAIL \||^error' "$log" | sort -u | tail -n 20 >&2 || true
    echo "pre-push: full gate log: $log" >&2
    echo "pre-push: BLOCKED - ci-local-gate failed for $sha ($(elapsed_since "$start")s)" >&2
    echo "pre-push: fix the failures, or wait for the merge gate. Do not use --no-verify." >&2
    return 1
  fi
  cat "$log"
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

for sha in "${shas[@]}"; do
  run_gate_for_sha "$sha" || exit 1
done

echo "pre-push OK"
exit 0
