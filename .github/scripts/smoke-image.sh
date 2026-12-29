#!/usr/bin/env bash
# Starts a container image as the README describes it, with the host network
# and an empty volume on /data, and checks that it serves the start page within
# 60 s (FR-1579). Usage: smoke-image.sh <image> <platform>
set -euo pipefail
image="$1"
platform="$2"
name="dmx-studio-smoke"
docker volume create "$name" >/dev/null
trap 'docker rm -f "$name" >/dev/null 2>&1 || true; docker volume rm "$name" >/dev/null 2>&1 || true' EXIT
docker run -d --name "$name" --platform "$platform" --network host -v "$name:/data" "$image" >/dev/null
deadline=$((SECONDS + 60))
while [ "$SECONDS" -lt "$deadline" ]; do
  if page=$(curl -fsS --max-time 5 http://127.0.0.1:8080/ 2>/dev/null); then
    if grep -q "<title>dmx-studio</title>" <<<"$page"; then
      echo "start page served by $image ($platform)"
      exit 0
    fi
    echo "::error::$image ($platform) serves no client"
    exit 1
  fi
  sleep 1
done
docker logs "$name" || true
echo "::error::$image ($platform) did not answer on port 8080 within 60 s"
exit 1
