#!/usr/bin/env bash
# Installs a git pre-commit hook that runs the privacy guard on staged files.
set -euo pipefail
cd "$(dirname "$0")/.."
hook=.git/hooks/pre-commit
cat > "$hook" <<'H'
#!/usr/bin/env bash
exec scripts/privacy-scan.sh --staged
H
chmod +x "$hook"
command -v gitleaks >/dev/null || echo "Install gitleaks 8.28.0: https://github.com/gitleaks/gitleaks/releases/tag/v8.28.0"
[ -s "$HOME/.config/e1003-privacy-names.txt" ] || echo "Create ~/.config/e1003-privacy-names.txt (one family name per line). Never commit it."
echo "pre-commit hook installed"
