#!/usr/bin/env bash
# Durable SHA-keyed ci-local result records for the merge gate (issue 185).
# A green record is required for the exact PR head SHA before squash-merge.
# A PR-body block alone is not enough. This is not a Git hook; --no-verify cannot skip it.
# Usage:
#   scripts/ci-local-record.sh write <sha> <pass|FAIL> [summary]
#   scripts/ci-local-record.sh check <sha>   # exit 0 only when a green record exists
#   . scripts/ci-local-record.sh             # source: record_dir, write_record, check_green_record, ...
set -uo pipefail

ci_local_record_root() {
  if [ -n "${_CI_LOCAL_RECORD_SOURCED_ROOT:-}" ]; then
    printf '%s\n' "$_CI_LOCAL_RECORD_SOURCED_ROOT"
    return 0
  fi
  cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd
}

# Directory for SHA-keyed result files. Override with E1003_CI_LOCAL_RECORD_DIR.
record_dir() {
  if [ -n "${E1003_CI_LOCAL_RECORD_DIR:-}" ]; then
    printf '%s\n' "$E1003_CI_LOCAL_RECORD_DIR"
    return 0
  fi
  local common
  common=$(git -C "$(ci_local_record_root)" rev-parse --git-common-dir 2>/dev/null) || common=""
  if [ -n "$common" ]; then
    if [[ "$common" != /* ]]; then
      common="$(ci_local_record_root)/$common"
    fi
    printf '%s\n' "$common/e1003-ci-local-results"
    return 0
  fi
  printf '%s\n' "$(ci_local_record_root)/.e1003-ci-local-results"
}

# Accept a 40-hex full SHA only.
is_full_sha() {
  [[ "$1" =~ ^[0-9a-f]{40}$ ]]
}

normalize_result() {
  case "$1" in
    pass|PASS|green|GREEN|ok|OK|0) printf 'pass\n' ;;
    FAIL|fail|red|RED|1) printf 'FAIL\n' ;;
    *) printf '%s\n' "$1" ;;
  esac
}

# Write a result file for the exact SHA. Includes sha, result and summary for audit.
# A red run writes result=FAIL (never result=pass).
write_record() { # sha result [summary]
  local sha="$1" result summary dir path tmp
  result=$(normalize_result "$2")
  summary="${3:-}"
  if ! is_full_sha "$sha"; then
    echo "ci-local-record: need a full 40-hex SHA, got: ${sha:0:16}" >&2
    return 2
  fi
  case "$result" in
    pass|FAIL) ;;
    *)
      echo "ci-local-record: result must be pass or FAIL, got: $result" >&2
      return 2
      ;;
  esac
  dir=$(record_dir)
  mkdir -p "$dir"
  path="$dir/$sha"
  tmp=$(mktemp "$dir/.tmp.XXXXXX")
  {
    printf 'sha=%s\n' "$sha"
    printf 'result=%s\n' "$result"
    printf 'recorded_at=%s\n' "$(date -u +%Y-%m-%dT%H:%M:%SZ)"
    printf 'summary_begin\n'
    if [ -n "$summary" ]; then
      printf '%s\n' "$summary"
    fi
    printf 'summary_end\n'
  } >"$tmp"
  mv -f "$tmp" "$path"
  return 0
}

# Exit 0 only when a durable green (pass) record exists for the exact SHA.
check_green_record() { # sha
  local sha="$1" dir path result
  if ! is_full_sha "$sha"; then
    echo "ci-local-merge-check: refuse: need a full 40-hex SHA for the PR head" >&2
    return 1
  fi
  dir=$(record_dir)
  path="$dir/$sha"
  if [ ! -f "$path" ]; then
    echo "ci-local-merge-check: refuse: no green record for $sha" >&2
    return 1
  fi
  result=$(sed -n 's/^result=//p' "$path" | head -n1)
  if [ "$result" != "pass" ]; then
    echo "ci-local-merge-check: refuse: record for $sha is not green (result=$result)" >&2
    return 1
  fi
  local file_sha
  file_sha=$(sed -n 's/^sha=//p' "$path" | head -n1)
  if [ "$file_sha" != "$sha" ]; then
    echo "ci-local-merge-check: refuse: record sha mismatch" >&2
    return 1
  fi
  echo "ci-local-merge-check: green record ok for $sha"
  return 0
}

# After a ci-local / gate run: write pass when rc=0, FAIL otherwise. Never leaves pass on red.
record_result_from_run() { # sha rc [summary]
  local sha="$1" rc="$2" summary="${3:-}" result=FAIL
  if [ "$rc" -eq 0 ]; then
    result=pass
  fi
  write_record "$sha" "$result" "$summary"
}

# Full HEAD SHA of the repo root, or empty on failure.
current_full_sha() {
  git -C "$(ci_local_record_root)" rev-parse HEAD 2>/dev/null
}

_ci_local_record_main() {
  case "${1:-}" in
    write)
      shift
      [ "${#}" -ge 2 ] || {
        echo "usage: ci-local-record.sh write <sha> <pass|FAIL> [summary]" >&2
        return 2
      }
      write_record "$1" "$2" "${3:-}"
      ;;
    check)
      shift
      [ -n "${1:-}" ] || {
        echo "usage: ci-local-record.sh check <sha>" >&2
        return 2
      }
      check_green_record "$1"
      ;;
    dir)
      record_dir
      ;;
    *)
      echo "usage: ci-local-record.sh {write|check|dir} ..." >&2
      return 2
      ;;
  esac
}

if [ "${BASH_SOURCE[0]}" = "$0" ]; then
  _CI_LOCAL_RECORD_SOURCED_ROOT="$(cd "$(dirname "$0")/.." && pwd)"
  _ci_local_record_main "$@"
  exit $?
fi
_CI_LOCAL_RECORD_SOURCED_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
