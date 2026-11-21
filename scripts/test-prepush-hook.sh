#!/usr/bin/env bash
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

ZERO="$(printf '%040d' 0)"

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

git worktree add "$tmp/wt" -b prepush-wt >/dev/null 2>&1
wt_path=$(git -C "$tmp/wt" config --get core.hooksPath)
[ "$wt_path" = ".githooks" ] && [ -x "$tmp/wt/.githooks/pre-push" ]
check "worktree sees core.hooksPath and pre-push" $?

git init --bare "$tmp/remote.git" >/dev/null
git remote remove origin 2>/dev/null || true
git remote add origin "$tmp/remote.git"
git push --quiet --no-verify origin HEAD:refs/heads/main

export E1003_PRE_PUSH_GATE="$tmp/stub-gate.sh"
export E1003_PRE_PUSH_CACHE="$tmp/green-cache"
export E1003_PRE_PUSH_WORKTREE="$tmp/gate-wt"

run_hook_stdin() {
  : >"$GATE_LOG"
  env PATH="$PATH" FAIL_GATE="${FAIL_GATE:-0}" GATE_LOG="$GATE_LOG" \
    E1003_PRE_PUSH_GATE="$E1003_PRE_PUSH_GATE" \
    E1003_PRE_PUSH_CACHE="$E1003_PRE_PUSH_CACHE" \
    E1003_PRE_PUSH_WORKTREE="$E1003_PRE_PUSH_WORKTREE" \
    .githooks/pre-push origin "$tmp/remote.git" >"$tmp/hook.out" 2>&1
}

run_git_push() { # outfile refspec [extra git push args...]
  local outfile="$1" refspec="$2"
  shift 2
  : >"$GATE_LOG"
  set +e
  git push "$@" origin "HEAD:$refspec" >"$outfile" 2>&1
  push_rc=$?
  set -e
}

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

rm -rf "$tmp/green-cache"
FAIL_GATE=0
run_hook_stdin <<EOF
refs/heads/feature $sha refs/heads/feature $ZERO
EOF
rc=$?
[ "$rc" -eq 0 ] && grep -q 'stub-gate' "$GATE_LOG"
check "stubbed green gate allows the hook" $?

FAIL_GATE=0
run_hook_stdin <<EOF
refs/heads/feature $sha refs/heads/feature $ZERO
EOF
rc=$?
[ "$rc" -eq 0 ] && [ ! -s "$GATE_LOG" ]
check "second run on same SHA uses green cache" $?
grep -qiE 'cache|cached|skip' "$tmp/hook.out"
check "cache hit is visible in hook output" $?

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

grep -q "dir=$PWD head=$new_sha" "$GATE_LOG"
check "gate runs in place when HEAD is the pushed SHA" $?

rm -rf "$tmp/green-cache"
FAIL_GATE=0
printf 'refs/heads/old %s refs/heads/old %s\n' "$sha" "$ZERO" | run_hook_stdin
rc=$?
[ "$rc" -eq 0 ] && grep -q "dir=$tmp/gate-wt head=$sha" "$GATE_LOG"
check "pushed SHA that is not HEAD is gated in a worktree at that SHA" $?
[ "$(git rev-parse HEAD)" = "$new_sha" ]
check "gate worktree does not change the current checkout" $?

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

rm -rf "$tmp/green-cache"
FAIL_GATE=1
printf 'refs/heads/feature %s refs/heads/feature %s\n' "$sha" "$ZERO" | run_hook_stdin
grep -q 'full gate log' "$tmp/hook.out" && grep -q 'BLOCKED' "$tmp/hook.out"
check "red gate names the gate log" $?
FAIL_GATE=0

FAIL_GATE=0
run_hook_stdin <<EOF
refs/heads/feature $ZERO refs/heads/feature $sha
EOF
rc=$?
[ "$rc" -eq 0 ] && [ ! -s "$GATE_LOG" ]
check "branch delete does not call the gate" $?

rm -rf "$tmp/green-cache"

FAIL_GATE=1
export FAIL_GATE
run_git_push "$tmp/push-red.out" refs/heads/red-branch
[ "$push_rc" -ne 0 ] && grep -q 'stub-gate' "$GATE_LOG"
check "red git push is blocked" $?
cp "$tmp/push-red.out" "$tmp/proof-red.log"

FAIL_GATE=0
export FAIL_GATE
run_git_push "$tmp/push-green.out" refs/heads/green-branch
[ "$push_rc" -eq 0 ] && grep -q 'stub-gate' "$GATE_LOG"
check "green git push is allowed" $?
cp "$tmp/push-green.out" "$tmp/proof-green.log"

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

cd "$tmp/clone"
grep -q 'install-hooks\.sh' scripts/start-loop.sh
check "start-loop.sh calls install-hooks.sh" $?

grep -q 'ci-local-gate\.sh' scripts/pre-push-check.sh
check "pre-push-check defaults to ci-local-gate.sh" $?
! grep -E 'ci-local\.sh[[:space:]]+all' scripts/pre-push-check.sh .githooks/pre-push
check "pre-push does not call raw ci-local.sh all" $?

echo "PROOF red=$tmp/proof-red.log green=$tmp/proof-green.log force=$tmp/proof-force.log"

exit "$fails"
