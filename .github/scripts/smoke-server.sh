#!/usr/bin/env bash
# Starts a server program and checks that it serves the embedded start page
# (NFR-007, ADR-0021). Usage: smoke-server.sh <path to program>
set -euo pipefail
program="$1"
# A bare name such as the macOS universal program "dmx-studio" is a file in
# the current folder, not a command on PATH.
case "$program" in */*) ;; *) program="./$program" ;; esac
"$program" &
pid=$!
trap 'kill "$pid" 2>/dev/null || true' EXIT
for _ in $(seq 1 30); do
  if page=$(curl -fsS http://127.0.0.1:8080/ 2>/dev/null); then
    if grep -q "<title>dmx-studio</title>" <<<"$page"; then
      echo "start page served by $program"
      exit 0
    fi
    echo "::error::$program serves no client; build the client before the server"
    exit 1
  fi
  sleep 1
done
echo "::error::$program did not answer on port 8080 within 30 s"
exit 1
