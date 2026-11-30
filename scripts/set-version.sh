#!/usr/bin/env bash

# Set the version of the crate and of the npm package together.
# Cargo is the source of truth:
# `cargo set-version` (from cargo-edit) changes Cargo.toml and Cargo.lock,
# and the result is then given to `npm version`,
# which changes npm/package.json and npm/package-lock.json.
# Nothing is committed or tagged.
#
# Usage: scripts/set-version.sh <version | major | minor | patch>

set -euo pipefail
cd "$(dirname "$0")/.."

[[ $# -eq 1 ]] || { echo "usage: $0 <version | major | minor | patch>" >&2; exit 1; }

case $1 in
major | minor | patch) cargo set-version -p lrlqip --bump "$1" ;;
*) cargo set-version -p lrlqip "$1" ;;
esac

version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
(cd npm && npm version "$version" --no-git-tag-version --allow-same-version >/dev/null)

echo "version is now $version in Cargo.toml, Cargo.lock, npm/package.json and npm/package-lock.json"
echo "next: review with git diff, commit, then run scripts/release-check.sh"
