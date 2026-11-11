#!/usr/bin/env bash
# Clone or update the RustSec advisory DB for cargo-deny and cargo-audit (ci.yml deny job).
# Retries git network errors. If the DB is present but fetch fails, keep the existing copy.
set -euo pipefail

DB="${CARGO_HOME:-$HOME/.cargo}/advisory-db"
URL="${RUSTSEC_ADVISORY_DB:-https://github.com/RustSec/advisory-db.git}"
TRIES="${RUSTSEC_DB_TRIES:-3}"
SLEEP="${RUSTSEC_DB_RETRY_S:-8}"

db_usable() {
  [ -d "$DB/crates" ] && [ -n "$(ls -A "$DB/crates" 2>/dev/null || true)" ]
}

clone_db() {
  local n=1
  rm -rf "$DB"
  while [ "$n" -le "$TRIES" ]; do
    if GIT_TERMINAL_PROMPT=0 git clone --depth 1 --branch main "$URL" "$DB"; then
      return 0
    fi
    echo "ensure-rustsec-db: clone attempt $n/$TRIES failed" >&2
    rm -rf "$DB"
    n=$((n + 1))
    [ "$n" -le "$TRIES" ] && sleep "$SLEEP"
  done
  return 1
}

update_db() {
  local n=1
  while [ "$n" -le "$TRIES" ]; do
    if GIT_TERMINAL_PROMPT=0 git -C "$DB" fetch --depth 1 origin main &&
      GIT_TERMINAL_PROMPT=0 git -C "$DB" reset --hard FETCH_HEAD; then
      return 0
    fi
    echo "ensure-rustsec-db: fetch attempt $n/$TRIES failed" >&2
    n=$((n + 1))
    [ "$n" -le "$TRIES" ] && sleep "$SLEEP"
  done
  return 1
}

if db_usable; then
  update_db || {
    echo "ensure-rustsec-db: using existing advisory-db (fetch did not complete)" >&2
    exit 0
  }
else
  clone_db || {
    echo "ensure-rustsec-db: could not clone advisory-db from $URL" >&2
    exit 1
  }
fi
