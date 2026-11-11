#!/usr/bin/env bash
# Point Git at the committed hooks directory (works for worktrees).
# Writes core.hooksPath into the common repository config so every worktree
# inherits it. Does not write a copy into .git/hooks.
set -euo pipefail
cd "$(dirname "$0")/.."
hooks_dir=".githooks"
if [ ! -f "$hooks_dir/pre-commit" ]; then
  echo "install-hooks: missing $hooks_dir/pre-commit" >&2
  exit 1
fi
if [ ! -f "$hooks_dir/pre-push" ]; then
  echo "install-hooks: missing $hooks_dir/pre-push" >&2
  exit 1
fi
chmod +x "$hooks_dir/pre-commit" "$hooks_dir/pre-push" \
  scripts/pre-commit-check.sh scripts/pre-push-check.sh
common_config="$(git rev-parse --git-common-dir)/config"
git config --file "$common_config" core.hooksPath "$hooks_dir"
command -v gitleaks >/dev/null || echo "Install gitleaks 8.28.0: https://github.com/gitleaks/gitleaks/releases/tag/v8.28.0"
[ -s "${E1003_PRIVACY_NAMES_FILE:-$HOME/.config/e1003-privacy-names.txt}" ] ||
  echo "Create ~/.config/e1003-privacy-names.txt (one family name per line). Never commit it."
echo "core.hooksPath=$hooks_dir (pre-commit: privacy, fmt, lint; pre-push: full ci-local-gate)"
