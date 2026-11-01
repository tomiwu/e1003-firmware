#!/usr/bin/env bash
# Privacy guard. The repo will be public: no private data may enter it.
# Usage: scripts/privacy-scan.sh [--staged]   (default: all tracked + untracked, not ignored, files)
# 1) gitleaks (pinned 8.28.0) on the files. 2) Own patterns in scripts/privacy-patterns.txt.
# 3) Family names from ~/.config/e1003-privacy-names.txt (outside the repo, never committed; CI: secret E1003_PRIVACY_NAMES).
# 4) Fixtures (fixtures/, **/tests/fixtures/) must carry a "_note" marker for invented data.
# Output prints file:line and the rule name only, never the matched value.
set -uo pipefail
cd "$(dirname "$0")/.."
mode="${1:-all}"
if [ "$mode" = "--staged" ]; then
  mapfile -t files < <(git diff --cached --name-only --diff-filter=ACMR)
else
  mapfile -t files < <(git ls-files --cached --others --exclude-standard)
fi
fail=0
allowed() { # file line
  local f="$1" l="$2" g r
  while IFS=$'\t' read -r g r; do
    [[ -z "$g" || "$g" == \#* ]] && continue
    # shellcheck disable=SC2053
    if [[ "$f" == $g ]] && grep -Eq -- "$r" <<<"$l"; then return 0; fi
  done < scripts/privacy-allowlist.txt
  return 1
}
check_rule() { # name regex flags
  local name="$1" re="$2" f hit ln text
  for f in "${files[@]}"; do
    [ -f "$f" ] || continue
    grep -Iq . "$f" 2>/dev/null || continue   # skip binary/empty
    while IFS= read -r hit; do
      ln="${hit%%:*}"; text="${hit#*:}"
      allowed "$f" "$text" && continue
      echo "PRIVACY: $f:$ln rule=$name"; fail=1
    done < <(grep -nE $3 -- "$re" "$f" 2>/dev/null)
  done
}
# 1) gitleaks
if command -v gitleaks >/dev/null; then
  tmp=$(mktemp -d); for f in "${files[@]}"; do [ -f "$f" ] && mkdir -p "$tmp/$(dirname "$f")" && cp "$f" "$tmp/$f"; done
  if ! gitleaks dir --redact --no-banner --exit-code 1 "$tmp" >/tmp/e1003-gitleaks.log 2>&1; then
    echo "PRIVACY: gitleaks found secrets (redacted log: /tmp/e1003-gitleaks.log)"; fail=1; fi
  rm -rf "$tmp"
else
  echo "PRIVACY: gitleaks is not installed (pinned 8.28.0 required)"; fail=1
fi
# 2) own patterns
while IFS= read -r line; do
  [[ -z "$line" || "$line" == \#* ]] && continue
  check_rule "${line%%:*}" "${line#*: }" ""
done < scripts/privacy-patterns.txt
# 3) family names (case-insensitive, whole word)
names="${E1003_PRIVACY_NAMES_FILE:-$HOME/.config/e1003-privacy-names.txt}"
if [ -n "${E1003_PRIVACY_NAMES:-}" ]; then names=$(mktemp); printf '%s\n' "$E1003_PRIVACY_NAMES" > "$names"; fi
if [ -s "$names" ]; then
  while IFS= read -r n; do [[ -z "$n" || "$n" == \#* ]] && continue; check_rule "family-name" "\\b$n\\b" "-i"; done < "$names"
else
  echo "PRIVACY: warning: no family name list ($names). Name check skipped."
  [ "${CI:-}" = "true" ] && fail=1
fi
# 4) fixtures allowlist: every fixture file must mark invented data
for f in "${files[@]}"; do
  case "$f" in fixtures/*|*/fixtures/*)
    [ -f "$f" ] || continue
    grep -q '_note\|INVENTED' "$f" || { echo "PRIVACY: $f rule=fixture-without-invented-marker"; fail=1; } ;;
  esac
done
[ "$fail" = 0 ] && echo "privacy OK (${#files[@]} files)"
exit "$fail"
