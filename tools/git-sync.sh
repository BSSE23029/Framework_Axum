#!/usr/bin/env bash
# git:sync: move a project built on Framework_Axum to the framework's latest commit.
# Run from the project root:  git-sync.sh [--dry-run]
# Framework code and migrations travel together (migrations are embedded in fw-core),
# so there is nothing to merge: update the lockfile, build, and restore it if the build fails.
set -euo pipefail

[ -f Cargo.toml ] && [ -f Cargo.lock ] || { echo "run from the project root" >&2; exit 1; }
package=$(sed -nE 's/^(fw-[a-z0-9-]+)[[:space:]]*=.*git[[:space:]]*=.*/\1/p' Cargo.toml | head -1)
[ -n "$package" ] || { echo "Cargo.toml has no fw-* git dependency" >&2; exit 1; }

# Updating one package moves every package from the same git source.
if [ "${1:-}" = "--dry-run" ]; then
  exec cargo update -p "$package" --dry-run
fi

git diff --quiet HEAD -- Cargo.toml Cargo.lock || { echo "commit Cargo.toml and Cargo.lock first" >&2; exit 1; }
backup=$(mktemp)
cp Cargo.lock "$backup"
trap 'cp "$backup" Cargo.lock; rm -f "$backup"; echo "sync failed: Cargo.lock restored" >&2' EXIT
cargo update -p "$package"
SQLX_OFFLINE=true cargo build
trap 'rm -f "$backup"' EXIT
echo "synced. Start the server with MIGRATE=1 to apply new framework migrations."
