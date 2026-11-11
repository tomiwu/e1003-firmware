#!/usr/bin/env bash
# Point Git at the committed hooks directory (works for worktrees).
# Sets core.hooksPath on the common repository config. Does not write only into .git/hooks.
set -euo pipefail
cd "$(dirname "$0")/.."
hooks_dir=".githooks"
if [ ! -f "$hooks_dir/pre-commit" ]; then
  echo "install-hooks: missing $hooks_dir/pre-commit" >&2
  exit 1
fi
chmod +x "$hooks_dir/pre-commit" scripts/pre-commit-check.sh
# Local scope writes the common repo config, shared by every worktree.
git config --local core.hooksPath "$hooks_dir"
command -v gitleaks >/dev/null || echo "Install gitleaks 8.28.0: https://github.com/gitleaks/gitleaks/releases/tag/v8.28.0"
[ -s "${E1003_PRIVACY_NAMES_FILE:-$HOME/.config/e1003-privacy-names.txt}" ] ||
  echo "Create ~/.config/e1003-privacy-names.txt (one family name per line). Never commit it."
echo "core.hooksPath=$hooks_dir (pre-commit: privacy, fmt, lint on staged files)"
