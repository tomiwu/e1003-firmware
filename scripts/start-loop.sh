#!/usr/bin/env bash
# Usage: LOOP_GH_PAT=<repo PAT> scripts/start-loop.sh <project-name> <repo-dir>
# Generic template. The e1003-firmware loop uses /workspace/bin/e1003-firmware-start-loop.sh on the box (docs/PRD.md section 17).
set -euo pipefail
NAME="${1:?project name}"
DIR="${2:?repository directory}"
exec 9>"/tmp/${NAME}-loop.lock"
flock -n 9 || { echo "locked: another start is in progress"; exit 0; }
PIDFILE="/tmp/${NAME}-loop.pid"
if [ -f "$PIDFILE" ] && kill -0 "$(cat "$PIDFILE")" 2>/dev/null; then
  echo "running: pid $(cat "$PIDFILE")"; exit 0
fi
cd "$DIR"
DIR="$(pwd -P)"
# pgrep: a main.mts that runs in this directory without a live pidfile is a second loop. Do not start.
for p in $(pgrep -f 'main\.mts' || true); do
  if [ "$(readlink "/proc/$p/cwd" 2>/dev/null)" = "$DIR" ]; then echo "running: main.mts pid $p in $DIR"; exit 0; fi
done
# The box GH_TOKEN is read-only. LOOP_GH_PAT is the fine-grained PAT of this repo (never printed).
if [ -n "${LOOP_GH_PAT:-}" ]; then export GH_TOKEN="$LOOP_GH_PAT"; fi
if [ -x scripts/install-hooks.sh ]; then
  scripts/install-hooks.sh
fi
LOGDIR="${LOGDIR:-/workspace}"
n=$(ls "$LOGDIR/${NAME}-loop"*.log 2>/dev/null | sed -E "s/.*${NAME}-loop([0-9]+)\.log/\1/" | sort -n | tail -1 || true)
LOG="$LOGDIR/${NAME}-loop$(( ${n:-0} + 1 )).log"
set -o noclobber
: >"$LOG"
set +o noclobber
setsid nohup bash -c "cd '$DIR' && exec npm run sandcastle" >>"$LOG" 2>&1 9>&- &
echo $! >"$PIDFILE"
sleep 5
echo "started: pid $(cat "$PIDFILE") log $LOG"
