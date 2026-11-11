#!/usr/bin/env bash
# Fast pre-commit checks (issue 183). Runs in seconds on staged files.
# 1) privacy-scan --staged (gitleaks + privacy patterns).
# 2) cargo fmt --check and Clippy on touched host packages/files only.
# 3) rustfmt --check on touched fw Rust files.
# Does not run tests, cargo-deny, cargo-audit, actionlint, the xtensa build, or full local CI.
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
cd "$ROOT"

start=$(date +%s)

echo "== privacy (staged)"
scripts/privacy-scan.sh --staged

mapfile -t staged < <(git diff --cached --name-only --diff-filter=ACMR)

host_rs=()
fw_rs=()
pkgs=()
declare -A pkg_seen=()

# Record each workspace package once (order preserved for stable clippy -p args).
remember_pkg() {
  local name="$1"
  if [[ -z ${pkg_seen[$name]+x} ]]; then
    pkg_seen[$name]=1
    pkgs+=("$name")
  fi
}

for f in "${staged[@]}"; do
  [[ "$f" == *.rs && -f "$f" ]] || continue
  case "$f" in
    crates/it8951-driver/*)
      remember_pkg it8951-driver
      host_rs+=("$f")
      ;;
    crates/e1003-core/*)
      remember_pkg e1003-core
      host_rs+=("$f")
      ;;
    crates/e1003-sim/*)
      remember_pkg e1003-sim
      host_rs+=("$f")
      ;;
    xtask/*)
      remember_pkg xtask
      host_rs+=("$f")
      ;;
    fw/e1003-fw/*)
      fw_rs+=("$f")
      ;;
  esac
done

if ((${#host_rs[@]} > 0)); then
  echo "== fmt (changed host Rust)"
  cargo fmt --check -- "${host_rs[@]}"
fi
if ((${#fw_rs[@]} > 0)); then
  echo "== rustfmt (changed fw Rust)"
  rustfmt --edition 2024 --check "${fw_rs[@]}"
fi
if ((${#pkgs[@]} > 0)); then
  echo "== clippy (touched packages)"
  clippy_args=()
  for p in "${pkgs[@]}"; do
    clippy_args+=(-p "$p")
  done
  cargo clippy "${clippy_args[@]}" --all-targets -- -D warnings
fi

end=$(date +%s)
echo "pre-commit OK ($((end - start))s)"
