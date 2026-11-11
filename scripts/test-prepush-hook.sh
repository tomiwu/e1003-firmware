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
cp "$ROOT/scripts/install-hooks.sh" "$tmp/clone/scripts/"
cp "$ROOT/scripts/start-loop.sh" "$tmp/clone/scripts/"
if [ -f "$ROOT/.githooks/pre-commit" ]; then
  cp "$ROOT/.githooks/pre-commit" "$tmp/clone/.githooks/pre-commit"
fi
if [ -f "$ROOT/.githooks/pre-push" ]; then
  cp "$ROOT/.githooks/pre-push" "$tmp/clone/.githooks/pre-push"
fi
if [ -f "$ROOT/scripts/pre-push-check.sh" ]; then
  cp "$ROOT/scripts/pre-push-check.sh" "$tmp/clone/scripts/pre-push-check.sh"
fi
chmod +x "$tmp/clone/scripts/install-hooks.sh" "$tmp/clone/scripts/start-loop.sh" 2>/dev/null || true
[ -f "$tmp/clone/.githooks/pre-push" ] && chmod +x "$tmp/clone/.githooks/pre-push"
[ -f "$tmp/clone/scripts/pre-push-check.sh" ] && chmod +x "$tmp/clone/scripts/pre-push-check.sh"
[ -f "$tmp/clone/.githooks/pre-commit" ] && chmod +x "$tmp/clone/.githooks/pre-commit"

cd "$tmp/clone"
git config user.email "$(printf '%s%s%s' 'hook-test' '@' 'users.noreply.github.com')"
git config user.name "Hook Test"
git add -A
git commit --quiet --no-verify -m "test overlay: pre-push hook files" || true

# Stub gate: records each call; FAIL_GATE=1 makes it red.
cat >"$tmp/stub-gate.sh" <<'STUB'
#!/usr/bin/env bash
set -euo pipefail
echo "stub-gate $*" >>"$GATE_LOG"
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
  echo "missing .githooks/pre-push or scripts/pre-push-check.sh (red until implemented)"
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

run_hook_stdin() {
  # Reads ref lines from stdin. Uses current FAIL_GATE / cache env.
  : >"$GATE_LOG"
  env PATH="$PATH" FAIL_GATE="${FAIL_GATE:-0}" GATE_LOG="$GATE_LOG" \
    E1003_PRE_PUSH_GATE="$E1003_PRE_PUSH_GATE" \
    E1003_PRE_PUSH_CACHE="$E1003_PRE_PUSH_CACHE" \
    .githooks/pre-push origin "$tmp/remote.git" >"$tmp/hook.out" 2>&1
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
: >"$GATE_LOG"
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
: >"$GATE_LOG"
FAIL_GATE=0
run_hook_stdin <<EOF
refs/heads/feature $new_sha refs/heads/feature $sha
EOF
rc=$?
[ "$rc" -eq 0 ] && grep -q 'stub-gate' "$GATE_LOG"
check "new SHA runs the gate (cache miss)" $?

# --- branch delete does not call the gate
: >"$GATE_LOG"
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
: >"$GATE_LOG"
set +e
git push origin HEAD:refs/heads/red-branch >"$tmp/push-red.out" 2>&1
red_rc=$?
set -e
[ "$red_rc" -ne 0 ] && grep -q 'stub-gate' "$GATE_LOG"
check "red git push is blocked" $?
cp "$tmp/push-red.out" "$tmp/proof-red.log"

# Green push is allowed.
FAIL_GATE=0
export FAIL_GATE
: >"$GATE_LOG"
set +e
git push origin HEAD:refs/heads/green-branch >"$tmp/push-green.out" 2>&1
green_rc=$?
set -e
[ "$green_rc" -eq 0 ] && grep -q 'stub-gate' "$GATE_LOG"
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
: >"$GATE_LOG"
set +e
git push --force origin HEAD:refs/heads/green-branch >"$tmp/push-force.out" 2>&1
force_rc=$?
set -e
[ "$force_rc" -eq 0 ] && grep -q 'stub-gate' "$GATE_LOG"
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
