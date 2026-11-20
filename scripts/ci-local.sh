#!/usr/bin/env bash
# Local CI with parity to .github/workflows/ci.yml (issue 75, decisions R12 and R13).
# Usage: scripts/ci-local.sh [--update-pr N] <job|all|jobs>
# Versions come from ci.yml at run time. The job list in JOBS must equal the jobs in ci.yml.
# Exit codes: 0 pass, 1 job failed, 2 usage error, 3 not enough free disk.
set -uo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
WORKFLOW="${E1003_CI_WORKFLOW:-$ROOT/.github/workflows/ci.yml}"
MIN_FREE_GIB="${E1003_CI_MIN_FREE_GIB:-6}"
JOBS=(format lint test deny build-xtensa actionlint privacy secrets)
START_MARK='<!-- ci-local:start -->'
END_MARK='<!-- ci-local:end -->'

# Durable SHA-keyed merge-gate records (issue 185). Sourced for write/check helpers.
# shellcheck source=/dev/null
. "$ROOT/scripts/ci-local-record.sh"

# Redact secret values and common token shapes. Reads stdin, writes stdout.
mask() {
  local secrets="${E1003_PRIVACY_NAMES:-}"
  local file="${E1003_PRIVACY_NAMES_FILE:-}"
  [ -n "$file" ] && [ -r "$file" ] && secrets+=$'\n'"$(cat "$file")"
  secrets+=$'\n'"${GH_TOKEN:-}"$'\n'"${GITHUB_TOKEN:-}"
  CI_LOCAL_MASK="$secrets" awk '
    BEGIN { n = split(ENVIRON["CI_LOCAL_MASK"], s, "\n") }
    {
      line = $0
      for (i = 1; i <= n; i++) {
        if (s[i] == "") continue
        out = ""
        while ((p = index(line, s[i])) > 0) {
          out = out substr(line, 1, p - 1) "***"
          line = substr(line, p + length(s[i]))
        }
        line = out line
      }
      print line
    }' | sed -E 's/(gh[pousr]_|github_pat_|glpat-|sk-)[A-Za-z0-9_]{16,}/***/g'
}

# Print the list of job ids in ci.yml, in order.
workflow_jobs() {
  awk '/^jobs:/ {j=1; next} j && /^  [a-z][a-z0-9-]*:[[:space:]]*$/ {sub(/^  /, ""); sub(/:.*/, ""); print}' "$WORKFLOW"
}

# Print the value of a top-level or job env key from ci.yml.
workflow_env() {
  local v
  v=$(sed -nE "s/^ +$1: \"?([^\"]+)\"?[[:space:]]*\$/\\1/p" "$WORKFLOW" | head -n1)
  [ -n "$v" ] || { echo "ci-local: $1 not found in $WORKFLOW" >&2; return 1; }
  printf '%s\n' "$v"
}

# Print the pinned version of a tool from the "tool:" lines of ci.yml.
workflow_tool_version() {
  local v
  v=$(grep -E '^ +tool: ' "$WORKFLOW" | tr ',' '\n' | sed -E 's/^ +tool: //' | sed -nE "s/^$1@(.+)\$/\\1/p" | head -n1)
  [ -n "$v" ] || { echo "ci-local: tool $1 not pinned in $WORKFLOW" >&2; return 1; }
  printf '%s\n' "$v"
}

actionlint_version() {
  sed -nE 's#.*actionlint/releases/download/v([0-9.]+)/.*#\1#p' "$WORKFLOW" | head -n1
}

# Fail when the installed tool does not report the pinned version.
require_version() { # label command version
  local out
  out=$("$2" --version 2>&1 | head -n3) || true
  if [[ "$out" != *"$3"* ]]; then
    echo "ci-local: $1 must be version $3, found: ${out:-none}" >&2
    return 1
  fi
}

free_gib() { df -BG --output=avail "${1:-/}" | tail -n1 | tr -dc '0-9'; }

check_disk() {
  local free
  free=$(free_gib /)
  if [ "$free" -lt "$MIN_FREE_GIB" ]; then
    echo "ci-local: only ${free} GiB free on /. At least ${MIN_FREE_GIB} GiB is required. Free some disk space and run again." >&2
    return 3
  fi
}

# Replace the marked block in a body, or append it when the body has no block.
merge_block() { # body block
  local body="$1" block="$2"
  if [[ "$body" == *"$START_MARK"* && "$body" == *"$END_MARK"* ]]; then
    local before="${body%%"$START_MARK"*}"
    local after="${body#*"$END_MARK"}"
    printf '%s%s%s' "$before" "$block" "$after"
  else
    printf '%s\n\n%s' "$body" "$block"
  fi
}

# The GitHub API can time out for a short time. Try again before it fails.
gh_retry() { # gh arguments
  local n
  for n in 1 2 3; do
    gh "$@" && return 0
    [ "$n" -lt 3 ] && sleep "${GH_RETRY_SLEEP:-5}"
  done
  return 1
}

update_pr() { # number block
  local body tmp
  body=$(gh_retry pr view "$1" --json body --jq .body) || return 1
  tmp=$(mktemp)
  merge_block "$body" "$2" > "$tmp"
  gh_retry pr edit "$1" --body-file "$tmp"
  local rc=$?
  rm -f "$tmp"
  return $rc
}

# Job bodies. Each one matches a job of ci.yml.
job_format() {
  cargo fmt --all --check &&
    rustfmt --edition 2024 --check fw/e1003-fw/src/main.rs fw/e1003-fw/build.rs
}

job_lint() {
  cargo clippy --workspace --all-targets -- -D warnings
}

job_test() {
  # The binary cargo-llvm-cov rejects "--version". The cargo subcommand accepts it.
  local ver out
  ver=$(workflow_tool_version cargo-llvm-cov) || return 1
  out=$(cargo llvm-cov --version 2>&1 | head -n3) || true
  if [[ "$out" != *"$ver"* ]]; then
    echo "ci-local: cargo-llvm-cov must be version $ver, found: ${out:-none}" >&2
    return 1
  fi
  cargo llvm-cov --workspace --fail-under-lines 80 --summary-only &&
    scripts/test-fw-host.sh &&
    scripts/test-device-scripts.sh &&
    scripts/test-precommit-hook.sh
}

job_deny() {
  require_version cargo-deny cargo-deny "$(workflow_tool_version cargo-deny)" &&
    require_version cargo-audit cargo-audit "$(workflow_tool_version cargo-audit)" &&
    scripts/ensure-rustsec-db.sh &&
    scripts/fetch-fw-crates.sh &&
    cargo deny --offline check &&
    cargo deny --offline --manifest-path fw/e1003-fw/Cargo.toml --config deny.toml check &&
    cargo audit --no-fetch --deny warnings &&
    cargo audit --no-fetch --deny warnings --file fw/e1003-fw/Cargo.lock
}

# Print the cargo features of a Cargo.toml, in file order, without "default" (issue 303).
fw_features() { # manifest
  awk '/^\[/ {f = ($0 == "[features]"); next}
    f && /^[A-Za-z0-9_-]+[[:space:]]*=/ {sub(/[[:space:]]*=.*/, ""); if ($0 != "default") print}' "$1"
}

# Build the firmware once per feature of the manifest. Stops at the first failed build.
build_fw_features() { # manifest
  local feature
  for feature in $(fw_features "$1"); do
    echo "ci-local: build feature $feature"
    cargo build --release --locked --features "$feature" || return 1
  done
}

# The sandcastle image has no espup, espflash, ldproxy or Xtensa toolchain.
# Run this job with the host toolchain (see docs/ci.md).
job_build_xtensa() {
  local esp espup
  esp=$(workflow_env ESP_TOOLCHAIN_VERSION) || return 1
  espup=$(workflow_tool_version espup) || return 1
  require_version espup espup "$espup" &&
    require_version espflash espflash "$(workflow_tool_version espflash)" || return 1
  # ci.yml installs ldproxy (the linker in fw/e1003-fw/.cargo/config.toml).
  if ! command -v ldproxy >/dev/null 2>&1; then
    echo "ci-local: ldproxy is missing. Install it with: cargo install ldproxy --locked" >&2
    return 1
  fi
  if [ ! -r "$HOME/export-esp.sh" ]; then
    espup install --targets esp32s3 --std --toolchain-version "$esp" || return 1
  fi
  # shellcheck source=/dev/null
  . "$HOME/export-esp.sh"
  (cd fw/e1003-fw && cargo build --release --locked &&
    cargo clippy --release --locked -- -D warnings) || return 1
  # The self-check build (issue 111) uses its own target dir, as in ci.yml.
  (cd fw/e1003-fw &&
    ESP_IDF_SDKCONFIG_DEFAULTS="sdkconfig.defaults;sdkconfig.self-check" \
      CARGO_TARGET_DIR=target/self-check cargo build --release --locked) || return 1
  # build_fw_features builds fixture-home with the default fixture; then the other fixtures.
  (cd fw/e1003-fw &&
    build_fw_features Cargo.toml &&
    E1003_FIXTURE=dense-day cargo build --release --locked --features fixture-home &&
    E1003_FIXTURE=dense-titles cargo build --release --locked --features fixture-home &&
    E1003_FIXTURE=dense-titles E1003_FIXTURE_SELECTED_DAY=11 cargo build --release --locked --features fixture-home &&
    E1003_FIXTURE=cancelled-events cargo build --release --locked --features fixture-home &&
    E1003_FIXTURE=two-all-day cargo build --release --locked --features fixture-home &&
    E1003_FIXTURE=exam-events cargo build --release --locked --features fixture-home &&
    E1003_FIXTURE=payment-due cargo build --release --locked --features fixture-home &&
    E1003_FIXTURE=payment-due E1003_FIXTURE_SELECTED_DAY=12 cargo build --release --locked --features fixture-home &&
    E1003_FIXTURE=payment-overdue cargo build --release --locked --features fixture-home &&
    E1003_FIXTURE=payment-pending cargo build --release --locked --features fixture-home &&
    E1003_FIXTURE=no-payment cargo build --release --locked --features fixture-home) || return 1
  # cargo writes the ELF into CARGO_TARGET_DIR when it is set, else into fw/e1003-fw/target.
  local elf="${CARGO_TARGET_DIR:-fw/e1003-fw/target}/xtensa-esp32s3-espidf/release/e1003-fw"
  mkdir -p out
  cp "$elf" out/e1003-fw.elf &&
    espflash save-image --chip esp32s3 --flash-size 16mb "$elf" out/e1003-fw.bin &&
    cargo run --quiet -p xtask -- size --max 4MiB out/e1003-fw.bin
}

job_actionlint() {
  require_version actionlint actionlint "$(actionlint_version)" &&
    actionlint -color
}

job_privacy() {
  require_version gitleaks gitleaks "$(workflow_env GITLEAKS_VERSION)" &&
    scripts/privacy-scan.sh
}

job_secrets() {
  require_version gitleaks gitleaks "$(workflow_env GITLEAKS_VERSION)" &&
    gitleaks git --redact --verbose --exit-code 1 .
}

job_function() { printf 'job_%s' "${1//-/_}"; }

tool_versions() {
  {
    printf 'rustc %s; ' "$(rustc --version 2>/dev/null | cut -d' ' -f2)"
    printf 'gitleaks %s; ' "$(workflow_env GITLEAKS_VERSION)"
    printf 'esp %s; ' "$(workflow_env ESP_TOOLCHAIN_VERSION)"
    printf 'actionlint %s' "$(actionlint_version)"
  } 2>/dev/null
}

RESULTS=()

# Run one job from the repository root: disk guard, masked output, result and time recorded.
run_job() {
  local name="$1" start rc fn
  check_disk || return 3
  cd "$ROOT" || return 1
  fn=$(job_function "$name")
  echo "== ci-local: $name"
  start=$SECONDS
  "$fn" 2>&1 | mask
  rc=${PIPESTATUS[0]}
  local result=pass
  [ "$rc" -eq 0 ] || result=FAIL
  RESULTS+=("| $name | $result | $((SECONDS - start)) s |")
  return "$rc"
}

summary_block() {
  local sha
  sha=$(git -C "$ROOT" rev-parse --short HEAD 2>/dev/null || echo unknown)
  printf '%s\n' "$START_MARK"
  printf '### ci-local\n\n'
  printf 'Commit: `%s`\n\nTools: %s\n\n' "$sha" "$(tool_versions)"
  printf '| Job | Result | Time |\n|---|---|---|\n'
  printf '%s\n' "${RESULTS[@]}"
  printf '%s\n' "$END_MARK"
}

# Write a durable merge-gate record for HEAD after a full `all` run.
# Call only for full runs. Green only when rc=0; a red run writes FAIL.
record_full_run() { # rc
  local rc="$1" sha summary
  [ "${#RESULTS[@]}" -gt 0 ] || return 0
  sha=$(current_full_sha) || sha=""
  is_full_sha "$sha" || return 0
  summary=$(printf '%s\n' "${RESULTS[@]}")
  record_result_from_run "$sha" "$rc" "$summary" || true
}

run_selected() { # jobs...
  local rc=0 job
  export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$HOME/.cache/e1003-ci-local/target}"
  for job in "$@"; do
    run_job "$job"
    rc=$?
    [ "$rc" -eq 0 ] || break
  done
  local block
  block=$(summary_block | mask)
  printf '\n%s\n' "$block"
  if [ -n "${PR_NUMBER:-}" ] && [ "${#RESULTS[@]}" -gt 0 ]; then
    update_pr "$PR_NUMBER" "$block" || rc=1
  fi
  return "$rc"
}

is_job() {
  local j
  for j in "${JOBS[@]}"; do [ "$j" = "$1" ] && return 0; done
  return 1
}

main() {
  PR_NUMBER=""
  local rc=0
  if [ "${1:-}" = "--update-pr" ]; then
    [[ "${2:-}" =~ ^[0-9]+$ ]] || { echo "ci-local: --update-pr needs a PR number" >&2; return 2; }
    PR_NUMBER="$2"
    shift 2
  fi
  case "${1:-}" in
    jobs) printf '%s\n' "${JOBS[@]}" ;;
    all)
      run_selected "${JOBS[@]}"
      rc=$?
      record_full_run "$rc"
      return "$rc"
      ;;
    *)
      if [ -n "${1:-}" ] && is_job "$1"; then
        run_selected "$1"
      else
        echo "usage: ci-local.sh [--update-pr N] {all|jobs|${JOBS[*]}}" >&2
        return 2
      fi
      ;;
  esac
}

if [ "${BASH_SOURCE[0]}" = "$0" ]; then
  main "$@"
fi
