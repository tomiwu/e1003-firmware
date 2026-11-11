#!/usr/bin/env bash
# Tests for the durable ci-local merge-gate record (issue 185). No network.
# Does not call gh pr merge. Uses invented SHAs and a temp record dir.
set -uo pipefail
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
RECORD_SH="$ROOT/scripts/ci-local-record.sh"
CHECK_SH="$ROOT/scripts/ci-local-merge-check.sh"
fails=0
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT

check() { # name status
  if [ "$2" -eq 0 ]; then echo "ok   $1"; else echo "FAIL $1"; fails=$((fails + 1)); fi
}

# Invented full SHAs (40 hex). Not real commits.
SHA_A="$(printf '%040d' 1 | tr '0' 'a')"
SHA_B="$(printf '%040d' 2 | tr '0' 'b')"
export E1003_CI_LOCAL_RECORD_DIR="$tmp/records"

[ -x "$RECORD_SH" ] && [ -x "$CHECK_SH" ]
check "record and merge-check scripts exist and are executable" $?

# --- no record for SHA A refuses the merge
"$CHECK_SH" "$SHA_A" >"$tmp/out" 2>&1
rc=$?
[ "$rc" -ne 0 ] && grep -qiE 'no (green )?record|missing|refuse' "$tmp/out"
check "no record for SHA A refuses the merge" $?

# --- green record for SHA A allows it
"$RECORD_SH" write "$SHA_A" pass $'| format | pass | 1 s |\n| lint | pass | 2 s |' >"$tmp/write.out" 2>&1
rc=$?
[ "$rc" -eq 0 ]
check "write green record for SHA A exits 0" $?
[ -f "$E1003_CI_LOCAL_RECORD_DIR/$SHA_A" ]
check "green record file exists for SHA A" $?
grep -q "^sha=$SHA_A$" "$E1003_CI_LOCAL_RECORD_DIR/$SHA_A" &&
  grep -q '^result=pass$' "$E1003_CI_LOCAL_RECORD_DIR/$SHA_A" &&
  grep -q 'format' "$E1003_CI_LOCAL_RECORD_DIR/$SHA_A"
check "green record includes sha, result and summary" $?

"$CHECK_SH" "$SHA_A" >"$tmp/out" 2>&1
[ $? -eq 0 ]
check "green record for SHA A allows the merge" $?

# --- green record for SHA B does not allow a merge of SHA A
rm -rf "$E1003_CI_LOCAL_RECORD_DIR"
"$RECORD_SH" write "$SHA_B" pass $'| format | pass | 1 s |' >/dev/null 2>&1
"$CHECK_SH" "$SHA_A" >"$tmp/out" 2>&1
rc=$?
[ "$rc" -ne 0 ]
check "green record for SHA B does not allow merge of SHA A" $?

# --- red record refuses the merge
rm -rf "$E1003_CI_LOCAL_RECORD_DIR"
"$RECORD_SH" write "$SHA_A" FAIL $'| format | FAIL | 1 s |' >/dev/null 2>&1
"$CHECK_SH" "$SHA_A" >"$tmp/out" 2>&1
rc=$?
[ "$rc" -ne 0 ] && grep -qiE 'red|FAIL|not green|refuse' "$tmp/out"
check "red record for SHA A refuses the merge" $?

# --- red write must not leave a green record
rm -rf "$E1003_CI_LOCAL_RECORD_DIR"
"$RECORD_SH" write "$SHA_A" pass $'| format | pass | 1 s |' >/dev/null 2>&1
"$RECORD_SH" write "$SHA_A" FAIL $'| format | FAIL | 1 s |' >/dev/null 2>&1
! grep -q '^result=pass$' "$E1003_CI_LOCAL_RECORD_DIR/$SHA_A"
check "red run overwrites and does not leave a green record" $?
"$CHECK_SH" "$SHA_A" >/dev/null 2>&1
[ $? -ne 0 ]
check "after red overwrite, merge check still refuses" $?

# --- short SHA or wrong length is not a valid key for check
"$CHECK_SH" "abc" >"$tmp/out" 2>&1
[ $? -ne 0 ]
check "short SHA refuses the merge" $?

# --- mask: record path and check output must not echo secret-like tokens
out=$(E1003_PRIVACY_NAMES=$'SecretName\n' "$CHECK_SH" "$SHA_A" 2>&1 || true)
[[ "$out" != *SecretName* ]]
check "merge-check output has no private name" $?

# --- proof: example green record for a known SHA (built at runtime; no long-hex literal in source)
rm -rf "$E1003_CI_LOCAL_RECORD_DIR"
# Invented proof SHA: ten repeats of "cafe" (avoid a 40-hex literal that trips privacy-scan).
PROOF_SHA="$(printf 'cafe%.0s' 1 2 3 4 5 6 7 8 9 10)"
"$RECORD_SH" write "$PROOF_SHA" pass $'| format | pass | 0 s |\n| lint | pass | 0 s |\n| test | pass | 0 s |\n| deny | pass | 0 s |\n| build-xtensa | pass | 0 s |\n| actionlint | pass | 0 s |\n| privacy | pass | 0 s |\n| secrets | pass | 0 s |' >/dev/null
echo "--- example record for known SHA ---"
# Print the record with the sha line masked to short form in the log? Keep full for audit in tmp only.
cat "$E1003_CI_LOCAL_RECORD_DIR/$PROOF_SHA"
echo "--- end example ---"
grep -q "^sha=$PROOF_SHA$" "$E1003_CI_LOCAL_RECORD_DIR/$PROOF_SHA"
check "example record for known SHA is printable" $?

# --- helper: record_result_from_run writes green only when rc=0
# shellcheck source=/dev/null
. "$RECORD_SH"
rm -rf "$E1003_CI_LOCAL_RECORD_DIR"
record_result_from_run "$SHA_A" 1 $'| format | FAIL | 1 s |'
[ -f "$E1003_CI_LOCAL_RECORD_DIR/$SHA_A" ] && grep -q '^result=FAIL$' "$E1003_CI_LOCAL_RECORD_DIR/$SHA_A"
check "record_result_from_run with rc!=0 writes FAIL" $?
"$CHECK_SH" "$SHA_A" >/dev/null 2>&1
[ $? -ne 0 ]
check "FAIL from record_result_from_run refuses merge" $?

rm -rf "$E1003_CI_LOCAL_RECORD_DIR"
record_result_from_run "$SHA_A" 0 $'| format | pass | 1 s |'
grep -q '^result=pass$' "$E1003_CI_LOCAL_RECORD_DIR/$SHA_A"
check "record_result_from_run with rc=0 writes pass" $?
"$CHECK_SH" "$SHA_A" >/dev/null 2>&1
[ $? -eq 0 ]
check "pass from record_result_from_run allows merge" $?

# Guard: this test must never invoke gh pr merge (fake gh would catch it).
mkdir -p "$tmp/bin"
cat >"$tmp/bin/gh" <<'GH'
#!/usr/bin/env bash
echo "gh called: $*" >>"${FAKE_GH_LOG:?}"
exit 1
GH
chmod +x "$tmp/bin/gh"
: >"$tmp/gh.log"
FAKE_GH_LOG="$tmp/gh.log" PATH="$tmp/bin:$PATH" "$CHECK_SH" "$SHA_A" >/dev/null 2>&1 || true
FAKE_GH_LOG="$tmp/gh.log" PATH="$tmp/bin:$PATH" "$RECORD_SH" write "$SHA_B" pass 'x' >/dev/null 2>&1 || true
! grep -q . "$tmp/gh.log"
check "test path does not call gh" $?

exit "$fails"
