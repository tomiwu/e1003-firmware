#!/usr/bin/env bash
# Tests for scripts/ci-local.sh. No network. A fake gh records its calls.
set -uo pipefail
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
SCRIPT="$ROOT/scripts/ci-local.sh"
fails=0
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT

check() { # name status
  if [ "$2" -eq 0 ]; then echo "ok   $1"; else echo "FAIL $1"; fails=$((fails + 1)); fi
}

# shellcheck source=/dev/null
. "$SCRIPT"

diff <(workflow_jobs) <("$SCRIPT" jobs) >/dev/null
check "parity: ci.yml jobs equal sub-commands" $?

missing=0
for j in "${JOBS[@]}"; do declare -F "$(job_function "$j")" >/dev/null || missing=1; done
check "every sub-command has a job function" $missing

[ "$(workflow_env GITLEAKS_VERSION)" = "8.28.0" ]
check "reads GITLEAKS_VERSION" $?
[ "$(workflow_tool_version cargo-deny)" = "0.20.2" ]
check "reads cargo-deny version" $?
[ "$(workflow_tool_version espup)" = "0.19.0" ]
check "reads espup version" $?
[ -n "$(workflow_env ESP_TOOLCHAIN_VERSION)" ]
check "reads ESP_TOOLCHAIN_VERSION" $?
[ "$(actionlint_version)" = "1.7.12" ]
check "reads actionlint version" $?

sed 's/8.28.0/9.9.9/' "$WORKFLOW" > "$tmp/ci.yml"
[ "$(E1003_CI_WORKFLOW="$tmp/ci.yml" bash -c ". '$SCRIPT'; workflow_env GITLEAKS_VERSION")" = "9.9.9" ]
check "workflow change changes the version" $?

E1003_CI_MIN_FREE_GIB=99999999 "$SCRIPT" format >"$tmp/out" 2>&1
rc=$?
[ "$rc" -eq 3 ] && grep -q "GiB free" "$tmp/out"
check "disk guard exits 3 with a message" $?

"$SCRIPT" nonsense >/dev/null 2>&1
[ $? -eq 2 ]
check "unknown job exits 2" $?
"$SCRIPT" --update-pr abc all >/dev/null 2>&1
[ $? -eq 2 ]
check "bad PR number exits 2" $?

out=$(printf 'name Alpha here\ntoken ghp_%s\n' "abcdefghijklmnopqrstuvwx" |
  E1003_PRIVACY_NAMES=$'Alpha\nBeta' mask)
[[ "$out" != *Alpha* && "$out" != *ghp_abc* && "$out" == *"name *** here"* ]]
check "mask hides names and tokens" $?

body=$'Intro\n\n<!-- ci-local:start -->\nold\n<!-- ci-local:end -->\n\nCloses #1'
block=$'<!-- ci-local:start -->\nnew\n<!-- ci-local:end -->'
merged=$(merge_block "$body" "$block")
[[ "$merged" == $'Intro\n\n<!-- ci-local:start -->\nnew\n<!-- ci-local:end -->\n\nCloses #1' ]]
check "merge_block replaces only the block" $?
merged=$(merge_block "Intro" "$block")
[[ "$merged" == "Intro"$'\n\n'"$block" ]]
check "merge_block appends when no block" $?

mkdir "$tmp/bin"
cat > "$tmp/bin/gh" <<'GH'
#!/usr/bin/env bash
echo "$*" >> "$FAKE_GH_LOG"
case "$1 $2" in
  "pr view") printf '%s' "$FAKE_GH_BODY" ;;
  "pr edit") while [ $# -gt 0 ]; do [ "$1" = "--body-file" ] && cp "$2" "$FAKE_GH_OUT"; shift; done ;;
esac
GH
chmod +x "$tmp/bin/gh"
FAKE_GH_LOG="$tmp/gh.log" FAKE_GH_BODY="$body" FAKE_GH_OUT="$tmp/body.out" PATH="$tmp/bin:$PATH" \
  update_pr 7 "$block"
grep -q '^pr edit 7 --body-file' "$tmp/gh.log" && ! grep -Eq 'merge|label' "$tmp/gh.log" &&
  grep -q 'Closes #1' "$tmp/body.out" && grep -q '^new$' "$tmp/body.out" && ! grep -q '^old$' "$tmp/body.out"
check "update_pr edits only the body" $?

grep -q -- '--features fixture-home' "$SCRIPT"
check "build-xtensa builds fixture-home" $?
grep -q 'cargo:rerun-if-env-changed=E1003_FIXTURE' "$ROOT/fw/e1003-fw/build.rs"
check "build.rs reruns when E1003_FIXTURE changes" $?

exit "$fails"
