#!/usr/bin/env bash
# Merge-gate runner for the Sandcastle loop.
# Non-xtensa jobs run in the sandcastle:e1003-firmware image (rustc, llvm-cov,
# cargo-deny, cargo-audit, gitleaks, actionlint). build-xtensa runs on the host
# (ESP toolchain, ldproxy). The host often lacks cargo-deny and cargo-llvm-cov,
# so a raw `scripts/ci-local.sh all` on the host is not a valid gate.
# Usage: scripts/ci-local-gate.sh [--update-pr N] [all|job]
set -uo pipefail
umask 077

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
IMAGE="${SANDCASTLE_IMAGE:-localhost/sandcastle:e1003-firmware}"
CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-/workspace/e1003-ci-local-target}"
NAMES_HOST="${E1003_PRIVACY_NAMES_FILE:-/workspace/.secrets/e1003-privacy-names.txt}"
EMBUILD_SRC="${E1003_EMBUILD_SRC:-/workspace/e1003-firmware/fw/e1003-fw/.embuild}"
MIN_FREE_GIB="${E1003_LOOP_MIN_FREE_GIB:-8}"
JOBS=(format lint test deny build-xtensa actionlint privacy secrets)
START_MARK='<!-- ci-local:start -->'
END_MARK='<!-- ci-local:end -->'

# shellcheck source=/dev/null
. "$ROOT/scripts/ci-local.sh"

free_exact() {
  python3 -c "import os; a=os.statvfs('/'); print(a.f_bavail*a.f_frsize/1024**3)"
}

if python3 -c "import sys; sys.exit(0 if float(sys.argv[1]) < float(sys.argv[2]) else 1)" "$(free_exact)" "$MIN_FREE_GIB"; then
  echo "ci-local-gate: only $(free_exact) GiB free on /. At least ${MIN_FREE_GIB} GiB is required." >&2
  exit 3
fi

ensure_embuild() {
  local dest="$ROOT/fw/e1003-fw/.embuild"
  if [ -e "$dest" ] || [ -L "$dest" ]; then
    return 0
  fi
  if [ -d "$EMBUILD_SRC" ]; then
    ln -s "$EMBUILD_SRC" "$dest"
  fi
}

ensure_host_esp_tools() {
  export PATH="/home/box/.cargo/bin:/home/box/.local/bin:/home/box/.rustup/toolchains/esp/bin:${PATH:-}"
  # shellcheck source=/dev/null
  [ -r "$HOME/export-esp.sh" ] && . "$HOME/export-esp.sh"
  local missing=0
  command -v ldproxy >/dev/null 2>&1 || missing=1
  command -v espflash >/dev/null 2>&1 || missing=1
  command -v espup >/dev/null 2>&1 || missing=1
  if [ "$missing" -eq 0 ]; then
    return 0
  fi
  echo "ci-local-gate: install pinned host ESP tools (ldproxy, espflash 4.7.0, espup 0.19.0)." >&2
  cargo install ldproxy --locked &&
    cargo install espflash --version 4.7.0 --locked &&
    cargo install espup --version 0.19.0 --locked
}

run_container_job() { # job
  local job="$1"
  mkdir -p /home/box/.cargo/registry /home/box/.cargo/git "$CARGO_TARGET_DIR"
  # Mount the worktree and the shared .git (this repo is often a worktree of the loop clone).
  local mounts=(-v "$ROOT:$ROOT:rw" -v "$CARGO_TARGET_DIR:$CARGO_TARGET_DIR:rw")
  if [ -d /workspace/e1003-firmware-loop/.git ]; then
    mounts+=(-v /workspace/e1003-firmware-loop/.git:/workspace/e1003-firmware-loop/.git:rw)
  fi
  if [ -f "$NAMES_HOST" ]; then
    mounts+=(-v "$NAMES_HOST:/secrets/names.txt:ro")
  fi
  if [ -d /home/box/.cargo/registry ]; then
    mounts+=(-v /home/box/.cargo/registry:/usr/local/cargo/registry:rw)
  fi
  if [ -d /home/box/.cargo/git ]; then
    mounts+=(-v /home/box/.cargo/git:/usr/local/cargo/git:rw)
  fi
  podman run --rm --userns=keep-id --name "e1003-cilocal-job-$$" --entrypoint bash \
    "${mounts[@]}" \
    -e CARGO_TARGET_DIR \
    -e E1003_PRIVACY_NAMES_FILE=/secrets/names.txt \
    -e CARGO_HOME=/usr/local/cargo \
    -e RUSTUP_HOME=/usr/local/rustup \
    -e CARGO_TERM_COLOR=never \
    -w "$ROOT" \
    "$IMAGE" \
    -c "export PATH=/usr/local/cargo/bin:/usr/local/bin:/usr/sbin:/usr/bin:/sbin:/bin; scripts/ci-local.sh $(printf %q "$job")"
}

run_host_job() { # job
  local job="$1"
  export PATH="/home/box/.rustup/toolchains/esp/bin:/home/box/.cargo/bin:/home/box/.local/bin:${PATH:-}"
  # shellcheck source=/dev/null
  [ -r "$HOME/export-esp.sh" ] && . "$HOME/export-esp.sh"
  env E1003_PRIVACY_NAMES_FILE="$NAMES_HOST" \
    CARGO_TARGET_DIR="$CARGO_TARGET_DIR" \
    CARGO_TERM_COLOR=never \
    "$ROOT/scripts/ci-local.sh" "$job"
}

run_one() { # job
  local job="$1" start rc
  echo "== ci-local-gate: $job"
  start=$SECONDS
  if [ "$job" = "build-xtensa" ]; then
    if ! ensure_host_esp_tools; then
      echo "ci-local-gate: host ESP tools missing (ldproxy/espflash/espup)." >&2
      RESULTS+=("| $job | FAIL | $((SECONDS - start)) s |")
      return 1
    fi
    run_host_job "$job"
    rc=$?
  else
    if podman image exists "$IMAGE"; then
      :
    elif podman image exists sandcastle:e1003-firmware; then
      IMAGE=sandcastle:e1003-firmware
    else
      echo "ci-local-gate: image $IMAGE is missing. Cannot run $job." >&2
      RESULTS+=("| $job | FAIL | $((SECONDS - start)) s |")
      return 1
    fi
    run_container_job "$job"
    rc=$?
  fi
  local result=pass
  [ "$rc" -eq 0 ] || result=FAIL
  RESULTS+=("| $job | $result | $((SECONDS - start)) s |")
  return "$rc"
}

PR_NUMBER=""
if [ "${1:-}" = "--update-pr" ]; then
  [[ "${2:-}" =~ ^[0-9]+$ ]] || { echo "ci-local-gate: --update-pr needs a PR number" >&2; exit 2; }
  PR_NUMBER="$2"
  shift 2
fi

ensure_embuild
cd "$ROOT"
RESULTS=()
rc=0
was_all=0
case "${1:-all}" in
  jobs) printf '%s\n' "${JOBS[@]}"; exit 0 ;;
  all)
    was_all=1
    for job in "${JOBS[@]}"; do
      run_one "$job"
      rc=$?
      [ "$rc" -eq 0 ] || break
    done
    ;;
  *)
    if is_job "${1:-}"; then
      run_one "$1"
      rc=$?
    else
      echo "usage: ci-local-gate.sh [--update-pr N] {all|jobs|${JOBS[*]}}" >&2
      exit 2
    fi
    ;;
esac

block=$(summary_block | mask)
printf '\n%s\n' "$block"
if [ -n "$PR_NUMBER" ] && [ "${#RESULTS[@]}" -gt 0 ]; then
  update_pr "$PR_NUMBER" "$block" || rc=1
fi
# Durable merge-gate record for the exact HEAD SHA (issue 185). Not a Git hook.
if [ "$was_all" = "1" ]; then
  record_full_run "$rc"
fi
exit "$rc"
