#!/bin/sh
# Keeps the container's node_modules volume in sync with package-lock.json,
# so pulling new dependencies never requires deleting Docker volumes by hand.
set -eu

STAMP="node_modules/.package-lock.sha256"
CURRENT="$(sha256sum package-lock.json | cut -d ' ' -f 1)"

if [ ! -f "$STAMP" ] || [ "$(cat "$STAMP")" != "$CURRENT" ]; then
  echo "Installing dependencies (package-lock.json changed)..."
  npm install --no-audit --no-fund
  echo "$CURRENT" > "$STAMP"
fi

exec "$@"
