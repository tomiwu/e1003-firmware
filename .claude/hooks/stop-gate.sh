#!/usr/bin/env bash
# Claude Code Stop hook for the Sandcastle loop (tomiwu 2026-11-13).
# Exit 2 + stderr: Claude continues in the same session and fixes the problem (exit 1 ends the task).
# Active only when LOOP_STOP_GATE=1. One forced retry: when stop_hook_active is true, allow the stop
# (the host checks and the fixer phase catch what is left).
# Env from the loop: LOOP_PHASE (implementer, reviewer, fixer-N, xtensa-fixer-N), LOOP_BASE_SHA.
set -uo pipefail
[ "${LOOP_STOP_GATE:-0}" = "1" ] || exit 0
input=$(cat)
# No jq or python needed: the hook input is one JSON object.
if printf '%s' "$input" | grep -Eq '"stop_hook_active" *: *true'; then exit 0; fi
cd "${CLAUDE_PROJECT_DIR:-.}" || exit 0
phase="${LOOP_PHASE:-}"
base="${LOOP_BASE_SHA:-}"
block() { printf 'Stop gate (%s): %s\n' "$phase" "$1" >&2; exit 2; }

# Collect every problem, so that the one forced retry can fix all of them.
problems=""
add() { problems="${problems}- $1"$'\n'; }
dirty=$(git status --porcelain --untracked-files=normal -- . ':(exclude).sandcastle/context' 2>/dev/null)
[ -z "$dirty" ] || add "The work tree has changes that are not committed: $(printf '%s' "$dirty" | head -10 | tr '\n' ' '). Commit them (or remove them)."
if [ "$phase" = "implementer" ] && [ -n "$base" ]; then
  n=$(git rev-list --count "$base..HEAD" 2>/dev/null || echo 0)
  verified=$(git log --format=%B "$base..HEAD" 2>/dev/null | grep -c '^## Verification' || true)
  [ "$n" -gt 0 ] || [ -n "$dirty" ] || add "There is no commit for this issue. Finish the work and commit (message starts with RALPH: #<issue>)."
  [ "${verified:-0}" -gt 0 ] || add "The commit message needs a '## Verification' section: the command you ran and a fenced block with the pasted tail of its real output (before/after numbers for a performance issue)."
fi
[ -z "$problems" ] || block "fix these items, then stop:
$problems"

# Fast checks on the crates that this branch changed (the full gate runs on the host later).
range="${base:-HEAD~1}"
changed=$(git diff --name-only "$range" HEAD -- 'crates/*' 'xtask/*' 2>/dev/null | cut -d/ -f1-2 | sort -u)
[ -n "$changed" ] || exit 0
out=$(cargo fmt --all --check 2>&1) || block "cargo fmt --all --check fails. Run cargo fmt --all and commit.
$(printf '%s\n' "$out" | tail -n 40)"
pkgs=()
for dir in $changed; do
  [ -f "$dir/Cargo.toml" ] || continue
  name=$(sed -n 's/^name *= *"\(.*\)"/\1/p' "$dir/Cargo.toml" | head -1)
  [ -n "$name" ] && pkgs+=(-p "$name")
done
[ "${#pkgs[@]}" -gt 0 ] || exit 0
out=$(cargo clippy "${pkgs[@]}" --all-targets -- -D warnings 2>&1) || block "clippy fails on the changed crates. Fix it and commit.
$(printf '%s\n' "$out" | grep -E '^(error|warning)' -A6 | tail -n 60)"
out=$(cargo test "${pkgs[@]}" 2>&1) || block "tests fail on the changed crates. Fix the cause (do not weaken a test) and commit.
$(printf '%s\n' "$out" | tail -n 60)"
exit 0
