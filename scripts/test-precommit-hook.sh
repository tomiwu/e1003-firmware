#!/usr/bin/env bash
# Tests for the fast pre-commit hook (issue 183). No network. No real secrets.
# Builds a temporary clone, installs hooks, and drives the hook with fakes.
set -uo pipefail
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
fails=0
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT

check() { # name status
  if [ "$2" -eq 0 ]; then echo "ok   $1"; else echo "FAIL $1"; fails=$((fails + 1)); fi
}

# Invented leak text built at runtime so this file does not hold a privacy match.
make_leak_line() {
  local a=192 b=168
  printf 'router %s.%s.0.50\n' "$a" "$b"
}

# Drop staged probe edits after each case.
undo_staged() {
  git checkout -- "$1"
  git reset -q HEAD
}

# Fresh clone of HEAD so install-hooks cannot touch the loop common git config.
git clone --quiet --local --no-hardlinks "$ROOT" "$tmp/clone"
# Overlay the working-tree hook files under test (clone has the last commit only).
mkdir -p "$tmp/clone/.githooks"
cp "$ROOT/scripts/install-hooks.sh" "$ROOT/scripts/pre-commit-check.sh" \
  "$ROOT/scripts/privacy-scan.sh" "$ROOT/scripts/privacy-patterns.txt" \
  "$ROOT/scripts/privacy-allowlist.txt" "$ROOT/scripts/start-loop.sh" \
  "$tmp/clone/scripts/"
cp "$ROOT/.githooks/pre-commit" "$tmp/clone/.githooks/pre-commit"
# install-hooks also requires pre-push (issue 184); overlay it when present.
if [ -f "$ROOT/.githooks/pre-push" ]; then
  cp "$ROOT/.githooks/pre-push" "$tmp/clone/.githooks/pre-push"
fi
if [ -f "$ROOT/scripts/pre-push-check.sh" ]; then
  cp "$ROOT/scripts/pre-push-check.sh" "$tmp/clone/scripts/pre-push-check.sh"
fi
chmod +x "$tmp/clone/scripts/install-hooks.sh" "$tmp/clone/scripts/pre-commit-check.sh" \
  "$tmp/clone/scripts/privacy-scan.sh" "$tmp/clone/.githooks/pre-commit" \
  "$tmp/clone/scripts/start-loop.sh"
[ -f "$tmp/clone/.githooks/pre-push" ] && chmod +x "$tmp/clone/.githooks/pre-push"
[ -f "$tmp/clone/scripts/pre-push-check.sh" ] && chmod +x "$tmp/clone/scripts/pre-push-check.sh"
cd "$tmp/clone"
# Build the address at runtime so this file does not match the email privacy rule.
git config user.email "$(printf '%s%s%s' 'hook-test' '@' 'users.noreply.github.com')"
git config user.name "Hook Test"
git add .githooks/pre-commit scripts/install-hooks.sh scripts/pre-commit-check.sh scripts/start-loop.sh
[ -f .githooks/pre-push ] && git add .githooks/pre-push
[ -f scripts/pre-push-check.sh ] && git add scripts/pre-push-check.sh
git commit --quiet --no-verify -m "test overlay: pre-commit hook files"
# Empty family-name list: privacy-scan warns and continues outside CI.
mkdir -p "$tmp/home/.config"
: >"$tmp/home/.config/e1003-privacy-names.txt"
export HOME="$tmp/home"
export E1003_PRIVACY_NAMES_FILE="$tmp/home/.config/e1003-privacy-names.txt"
unset E1003_PRIVACY_NAMES || true
unset CI || true

# --- install-hooks sets core.hooksPath on the common repo config
scripts/install-hooks.sh >"$tmp/install.out" 2>&1
path=$(git config --get core.hooksPath)
[ "$path" = ".githooks" ] && [ -x .githooks/pre-commit ] && ! grep -q '\.git/hooks/pre-commit' scripts/install-hooks.sh
check "install-hooks sets core.hooksPath to .githooks" $?
grep -q 'hooksPath\|pre-commit' "$tmp/install.out"
check "install output mentions hook" $?

# Worktree inherits the common hooksPath and has the committed hook.
git worktree add "$tmp/wt" -b hook-wt >/dev/null 2>&1
wt_path=$(git -C "$tmp/wt" config --get core.hooksPath)
[ "$wt_path" = ".githooks" ] && [ -x "$tmp/wt/.githooks/pre-commit" ]
check "worktree sees core.hooksPath .githooks" $?

# --- hook source must not call the full CI scripts (invocation paths only)
[ -f .githooks/pre-commit ] && [ -f scripts/pre-commit-check.sh ] &&
  ! grep -E 'scripts/(precommit|ci-local)\.sh' .githooks/pre-commit scripts/pre-commit-check.sh
check "hook does not invoke precommit.sh or ci-local.sh" $?

# Fake cargo/rustfmt: record calls, honour FAIL_FMT / FAIL_CLIPPY.
mkdir -p "$tmp/bin"
cat >"$tmp/bin/cargo" <<'FAKE'
#!/usr/bin/env bash
echo "cargo $*" >>"$FAKE_LOG"
case " $* " in
  *" fmt "*)
    if [ "${FAIL_FMT:-0}" = "1" ]; then
      echo "Diff in fake.rs:1:" >&2
      exit 1
    fi
    exit 0
    ;;
  *" clippy "*)
    if [ "${FAIL_CLIPPY:-0}" = "1" ]; then
      echo "clippy fake failure" >&2
      exit 1
    fi
    exit 0
    ;;
esac
echo "unexpected cargo args: $*" >&2
exit 2
FAKE
cat >"$tmp/bin/rustfmt" <<'FAKE'
#!/usr/bin/env bash
echo "rustfmt $*" >>"$FAKE_LOG"
if [ "${FAIL_FMT:-0}" = "1" ]; then
  echo "Diff in fake fw" >&2
  exit 1
fi
exit 0
FAKE
chmod +x "$tmp/bin/cargo" "$tmp/bin/rustfmt"
export PATH="$tmp/bin:$PATH"
export FAKE_LOG="$tmp/cargo.log"
: >"$FAKE_LOG"

run_hook() {
  : >"$FAKE_LOG"
  local start end
  start=$(date +%s)
  env PATH="$PATH" HOME="$HOME" E1003_PRIVACY_NAMES_FILE="$E1003_PRIVACY_NAMES_FILE" \
    FAKE_LOG="$FAKE_LOG" FAIL_FMT="${FAIL_FMT:-0}" FAIL_CLIPPY="${FAIL_CLIPPY:-0}" \
    .githooks/pre-commit >"$tmp/hook.out" 2>&1
  local rc=$?
  end=$(date +%s)
  echo "HOOK_SECONDS=$((end - start))" >"$tmp/time.txt"
  return "$rc"
}

# --- clean staged Rust change passes (privacy + fmt + clippy via fakes)
cat >>crates/it8951-driver/src/lib.rs <<'RS'

/// Hook test marker (invented).
pub fn hook_test_marker_183() {}
RS
git add crates/it8951-driver/src/lib.rs
FAIL_FMT=0 FAIL_CLIPPY=0 run_hook
rc=$?
grep -q 'pre-commit OK' "$tmp/hook.out" && [ "$rc" -eq 0 ] &&
  grep -q 'cargo fmt' "$FAKE_LOG" && grep -q 'clippy' "$FAKE_LOG" &&
  ! grep -E 'scripts/(precommit|ci-local)\.sh' "$tmp/hook.out" &&
  ! grep -E 'scripts/(precommit|ci-local)\.sh' "$FAKE_LOG"
check "clean staged Rust change passes" $?
secs=$(sed -n 's/^HOOK_SECONDS=//p' "$tmp/time.txt")
[ -n "$secs" ] && awk -v s="$secs" 'BEGIN { exit !(s+0 >= 0 && s+0 < 60) }'
check "hook finished in seconds (under 60s with fakes: ${secs:-missing}s)" $?
undo_staged crates/it8951-driver/src/lib.rs

# --- format error on a changed file stops the commit
cat >>crates/e1003-core/src/lib.rs <<'RS'

pub fn hook_fmt_probe_183(){}
RS
git add crates/e1003-core/src/lib.rs
FAIL_FMT=1 FAIL_CLIPPY=0 run_hook
rc=$?
[ "$rc" -ne 0 ] && grep -q 'fmt\|Diff\|rustfmt' "$tmp/hook.out"
check "format error on changed file stops the hook" $?
undo_staged crates/e1003-core/src/lib.rs

# --- lint error on a changed file stops the commit
cat >>crates/e1003-sim/src/lib.rs <<'RS'

pub fn hook_lint_probe_183() {}
RS
git add crates/e1003-sim/src/lib.rs
FAIL_FMT=0 FAIL_CLIPPY=1 run_hook
rc=$?
[ "$rc" -ne 0 ] && grep -qi 'clippy' "$tmp/hook.out"
check "lint error on changed file stops the hook" $?
undo_staged crates/e1003-sim/src/lib.rs

# --- staged synthetic leak stops the hook (privacy-scan, real gitleaks path)
make_leak_line >"$tmp/clone/leak-probe.txt"
git add leak-probe.txt
FAIL_FMT=0 FAIL_CLIPPY=0 run_hook
rc=$?
[ "$rc" -ne 0 ] && grep -q 'PRIVACY:' "$tmp/hook.out"
check "staged synthetic leak stops the hook" $?
# Output must not print the leak value or a private family name.
leak_val=$(make_leak_line | awk '{print $2}')
! grep -F "$leak_val" "$tmp/hook.out" && ! grep -qiE 'family-name value|password=' "$tmp/hook.out"
check "hook output has no secret value" $?
git reset -q HEAD
rm -f leak-probe.txt

# --- start-loop runs the installer
grep -q 'install-hooks\.sh' scripts/start-loop.sh
check "start-loop.sh calls install-hooks.sh" $?

exit "$fails"
