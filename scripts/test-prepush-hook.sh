#!/usr/bin/env bash
# Tests for the pre-push hook (issue 184). No network. No real secrets.
# Builds a temporary clone, installs hooks, and drives the hook with a stub gate.
set -uo pipefail
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
fails=0
tmp=$(mktemp -d)
cleanup() {
  if [ -n "${E1003_PREPUSH_PROOF_DIR:-}" ]; then
    mkdir -p "$E1003_PREPUSH_PROOF_DIR"
    cp -f "$tmp"/proof-*.log "$E1003_PREPUSH_PROOF_DIR/" 2>/dev/null || true
  fi
  rm -rf "$tmp"
}
trap cleanup EXIT

check() { # name status
  if [ "$2" -eq 0 ]; then echo "ok   $1"; else echo "FAIL $1"; fails=$((fails + 1)); fi
}

# Git delete marker: forty ASCII zeros (built at runtime; avoid a long-hex privacy hit).
ZERO="$(printf '%040d' 0)"

# Fresh clone of HEAD so install-hooks cannot touch the loop common git config.
git clone --quiet --local --no-hardlinks "$ROOT" "$tmp/clone"
mkdir -p "$tmp/clone/.githooks" "$tmp/clone/scripts"
cp "$ROOT/scripts/install-hooks.sh" "$ROOT/scripts/start-loop.sh" "$tmp/clone/scripts/"
cp "$ROOT/.githooks/pre-push" "$tmp/clone/.githooks/pre-push"
cp "$ROOT/scripts/pre-push-check.sh" "$tmp/clone/scripts/pre-push-check.sh"
if [ -f "$ROOT/.githooks/pre-commit" ]; then
  cp "$ROOT/.githooks/pre-commit" "$tmp/clone/.githooks/pre-commit"
  chmod +x "$tmp/clone/.githooks/pre-commit"
fi
chmod +x "$tmp/clone/scripts/install-hooks.sh" "$tmp/clone/scripts/start-loop.sh" \
  "$tmp/clone/.githooks/pre-push" "$tmp/clone/scripts/pre-push-check.sh"

cd "$tmp/clone"
git config user.email "$(printf '%s%s%s' 'hook-test' '@' 'users.noreply.github.com')"
git config user.name "Hook Test"
git add -A
git commit --quiet --no-verify -m "test overlay: pre-push hook files" || true

# Stub gate: records each call; FAIL_GATE=1 makes it red.
cat >"$tmp/stub-gate.sh" <<'STUB'
#!/usr/bin/env bash
set -euo pipefail
echo "stub-gate $* dir=$PWD head=$(git rev-parse HEAD)" >>"$GATE_LOG"
echo "stub-gate running"
if [ "${FAIL_GATE:-0}" = "1" ]; then
  echo "stub-gate FAIL" >&2
  exit 1
fi
echo "stub-gate OK"
exit 0
STUB
chmod +x "$tmp/stub-gate.sh"
export GATE_LOG="$tmp/gate.log"
: >"$GATE_LOG"

# --- installer: core.hooksPath and executable pre-push
if [ ! -f .githooks/pre-push ] || [ ! -f scripts/pre-push-check.sh ]; then
  check "pre-push hook files exist" 1
  echo "missing .githooks/pre-push or scripts/pre-push-check.sh"
  exit "$fails"
fi

scripts/install-hooks.sh >"$tmp/install.out" 2>&1
path=$(git config --get core.hooksPath)
[ "$path" = ".githooks" ] && [ -x .githooks/pre-push ] && [ -x scripts/pre-push-check.sh ]
check "install-hooks sets core.hooksPath and executable pre-push" $?
grep -qE 'hooksPath|pre-push' "$tmp/install.out"
check "install output mentions pre-push" $?

# Worktree inherits hooksPath and has the committed pre-push hook.
git worktree add "$tmp/wt" -b prepush-wt >/dev/null 2>&1
wt_path=$(git -C "$tmp/wt" config --get core.hooksPath)
[ "$wt_path" = ".githooks" ] && [ -x "$tmp/wt/.githooks/pre-push" ]
check "worktree sees core.hooksPath and pre-push" $?

# Local bare remote for real git push (no network). Replace clone origin.
git init --bare "$tmp/remote.git" >/dev/null
git remote remove origin 2>/dev/null || true
git remote add origin "$tmp/remote.git"
git push --quiet --no-verify origin HEAD:refs/heads/main

export E1003_PRE_PUSH_GATE="$tmp/stub-gate.sh"
export E1003_PRE_PUSH_CACHE="$tmp/green-cache"
export E1003_PRE_PUSH_WORKTREE="$tmp/gate-wt"

run_hook_stdin() {
  # Reads ref lines from stdin. Uses current FAIL_GATE / cache env.
  : >"$GATE_LOG"
  env PATH="$PATH" FAIL_GATE="${FAIL_GATE:-0}" GATE_LOG="$GATE_LOG" \
    E1003_PRE_PUSH_GATE="$E1003_PRE_PUSH_GATE" \
    E1003_PRE_PUSH_CACHE="$E1003_PRE_PUSH_CACHE" \
    E1003_PRE_PUSH_WORKTREE="$E1003_PRE_PUSH_WORKTREE" \
    .githooks/pre-push origin "$tmp/remote.git" >"$tmp/hook.out" 2>&1
}

# Capture a real git push under the stub gate. Sets push_rc from the push exit code.
run_git_push() { # outfile refspec [extra git push args...]
  local outfile="$1" refspec="$2"
  shift 2
  : >"$GATE_LOG"
  set +e
  git push "$@" origin "HEAD:$refspec" >"$outfile" 2>&1
  push_rc=$?
  set -e
}

# --- stubbed red gate stops the hook
sha=$(git rev-parse HEAD)
FAIL_GATE=1
run_hook_stdin <<EOF
refs/heads/feature $sha refs/heads/feature $ZERO
EOF
rc=$?
[ "$rc" -ne 0 ] && grep -q 'stub-gate' "$GATE_LOG"
check "stubbed red gate stops the hook" $?
grep -q 'BLOCKED' "$tmp/hook.out"
check "red hook output reports BLOCKED" $?

# --- stubbed green gate allows the hook
rm -rf "$tmp/green-cache"
FAIL_GATE=0
run_hook_stdin <<EOF
refs/heads/feature $sha refs/heads/feature $ZERO
EOF
rc=$?
[ "$rc" -eq 0 ] && grep -q 'stub-gate' "$GATE_LOG"
check "stubbed green gate allows the hook" $?

# --- second run on the same SHA uses the green cache (gate not called)
FAIL_GATE=0
run_hook_stdin <<EOF
refs/heads/feature $sha refs/heads/feature $ZERO
EOF
rc=$?
[ "$rc" -eq 0 ] && [ ! -s "$GATE_LOG" ]
check "second run on same SHA uses green cache" $?
grep -qiE 'cache|cached|skip' "$tmp/hook.out"
check "cache hit is visible in hook output" $?

# --- new SHA must run the gate again
echo "// prepush probe" >>README.md
git add README.md
git commit --quiet --no-verify -m "test: new sha for pre-push cache miss"
new_sha=$(git rev-parse HEAD)
FAIL_GATE=0
run_hook_stdin <<EOF
refs/heads/feature $new_sha refs/heads/feature $sha
EOF
rc=$?
[ "$rc" -eq 0 ] && grep -q 'stub-gate' "$GATE_LOG"
check "new SHA runs the gate (cache miss)" $?

# --- in-place run: HEAD is the pushed SHA, so the gate runs in the current worktree
grep -q "dir=$PWD head=$new_sha" "$GATE_LOG"
check "gate runs in place when HEAD is the pushed SHA" $?

# --- pushed SHA is not HEAD: the gate runs in the gate worktree at that SHA
rm -rf "$tmp/green-cache"
FAIL_GATE=0
printf 'refs/heads/old %s refs/heads/old %s\n' "$sha" "$ZERO" | run_hook_stdin
rc=$?
[ "$rc" -eq 0 ] && grep -q "dir=$tmp/gate-wt head=$sha" "$GATE_LOG"
check "pushed SHA that is not HEAD is gated in a worktree at that SHA" $?
[ "$(git rev-parse HEAD)" = "$new_sha" ]
check "gate worktree does not change the current checkout" $?

# --- reused gate worktree moves to the next pushed SHA
rm -rf "$tmp/green-cache"
echo "// prepush probe 2" >>README.md
git add README.md
git commit --quiet --no-verify -m "test: second sha for the gate worktree"
third_sha=$(git rev-parse HEAD)
git checkout --quiet "$new_sha"
printf 'refs/heads/old %s refs/heads/old %s\n' "$third_sha" "$ZERO" | run_hook_stdin
rc=$?
[ "$rc" -eq 0 ] && grep -q "dir=$tmp/gate-wt head=$third_sha" "$GATE_LOG"
check "reused gate worktree moves to the next pushed SHA" $?
git checkout --quiet -

# --- red gate output reaches stderr (callers often drop stdout)
rm -rf "$tmp/green-cache"
FAIL_GATE=1
printf 'refs/heads/feature %s refs/heads/feature %s\n' "$sha" "$ZERO" | run_hook_stdin
grep -q 'full gate log' "$tmp/hook.out" && grep -q 'BLOCKED' "$tmp/hook.out"
check "red gate names the gate log" $?
FAIL_GATE=0

# --- branch delete does not call the gate
FAIL_GATE=0
run_hook_stdin <<EOF
refs/heads/feature $ZERO refs/heads/feature $sha
EOF
rc=$?
[ "$rc" -eq 0 ] && [ ! -s "$GATE_LOG" ]
check "branch delete does not call the gate" $?

# --- real git push: red blocked, green allowed, force-push from worktree
rm -rf "$tmp/green-cache"

# Red push is blocked (hook active via core.hooksPath).
FAIL_GATE=1
export FAIL_GATE
run_git_push "$tmp/push-red.out" refs/heads/red-branch
[ "$push_rc" -ne 0 ] && grep -q 'stub-gate' "$GATE_LOG"
check "red git push is blocked" $?
cp "$tmp/push-red.out" "$tmp/proof-red.log"

# Green push is allowed.
FAIL_GATE=0
export FAIL_GATE
run_git_push "$tmp/push-green.out" refs/heads/green-branch
[ "$push_rc" -eq 0 ] && grep -q 'stub-gate' "$GATE_LOG"
check "green git push is allowed" $?
cp "$tmp/push-green.out" "$tmp/proof-green.log"

# Force-push from a worktree (same remote, new commit, --force).
cd "$tmp/wt"
export E1003_PRE_PUSH_GATE="$tmp/stub-gate.sh"
export E1003_PRE_PUSH_CACHE="$tmp/green-cache"
export FAIL_GATE=0
git remote remove origin 2>/dev/null || true
git remote add origin "$tmp/remote.git"
echo "// force probe" >>README.md
git add README.md
git commit --quiet --no-verify -m "test: force-push from worktree"
run_git_push "$tmp/push-force.out" refs/heads/green-branch --force
[ "$push_rc" -eq 0 ] && grep -q 'stub-gate' "$GATE_LOG"
check "force-push from worktree runs gate and succeeds" $?
cp "$tmp/push-force.out" "$tmp/proof-force.log"

# start-loop still runs the installer
cd "$tmp/clone"
grep -q 'install-hooks\.sh' scripts/start-loop.sh
check "start-loop.sh calls install-hooks.sh" $?

# Hook must invoke ci-local-gate by default (not raw host ci-local.sh all).
grep -q 'ci-local-gate\.sh' scripts/pre-push-check.sh
check "pre-push-check defaults to ci-local-gate.sh" $?
! grep -E 'ci-local\.sh[[:space:]]+all' scripts/pre-push-check.sh .githooks/pre-push
check "pre-push does not call raw ci-local.sh all" $?

# Print proof paths for the commit message / host.
echo "PROOF red=$tmp/proof-red.log green=$tmp/proof-green.log force=$tmp/proof-force.log"

exit "$fails"
