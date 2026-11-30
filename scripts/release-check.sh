#!/usr/bin/env bash

# Check that everything is ready to release,
# and build everything that a release needs.
# Run it from the nix shell (nix develop), locally or in CI:
# it is the same check either way.
# Nothing is published and nothing needs a tag.
#
# It checks that the versions agree,
# runs the formatting,
# lint and test checks,
# builds the web demo (scripts/build-demo.sh),
# builds the binaries for every platform (scripts/build-release.sh),
# tests the npm package with them,
# and checks the files a release would upload.
# Afterwards dist/ holds the archives and checksums for the Github release
# and npm/vendor/ the binaries for the npm package.
#
# Usage: scripts/release-check.sh [--tag <tag>]
#   --tag <tag>  also require the tag to be v<version> (the release workflow passes the pushed tag)

set -euo pipefail
cd "$(dirname "$0")/.."

tag=
while [[ $# -gt 0 ]]; do
	case $1 in
	--tag)
		tag=${2:?--tag needs a value}
		shift 2
		;;
	*)
		echo "usage: $0 [--tag <tag>]" >&2
		exit 1
		;;
	esac
done

step() { printf '\n==> %s\n' "$*"; }
fail() {
	echo "release-check: $*" >&2
	exit 1
}

step "versions"
version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
npm_version=$(node -p 'require("./npm/package.json").version')
lock_versions=$(node -p 'const l = require("./npm/package-lock.json"); l.version + " " + l.packages[""].version')
[[ $version == "$npm_version" ]] || fail "Cargo.toml is $version but npm/package.json is $npm_version (see scripts/set-version.sh)"
[[ $lock_versions == "$version $version" ]] || fail "npm/package-lock.json has versions '$lock_versions', expected $version (see scripts/set-version.sh)"
if [[ -n $tag && $tag != "v$version" ]]; then
	fail "the tag is $tag but the version is $version, so it should be v$version"
fi
echo "version $version"

step "formatting and lint"
cargo fmt --all --check
cargo clippy --workspace --all-targets --locked -- -D warnings

step "rust tests"
cargo test --locked

step "web demo"
scripts/build-demo.sh

step "build every platform"
rm -rf dist npm/vendor
scripts/build-release.sh

step "npm package tests"
(
	cd npm
	npm ci
	npm test
)

step "release files"
count=0
while read -r triple _ exe _; do
	case $triple in '' | '#'*) continue ;; esac
	ext=tar.gz
	[[ $exe == *.exe ]] && ext=zip
	file=dist/lrlqip-$triple-v$version.$ext
	[[ -f $file ]] || fail "missing $file"
	count=$((count + 1))
done <scripts/targets.txt
(cd dist && sha256sum --check --quiet SHA256SUMS)
echo "$count archives, checksums match"

if [[ $(uname -sm) == "Linux x86_64" ]]; then
	step "smoke test of the linux-x64 binary"
	scripts/smoke-test.sh npm/vendor/linux-x64/lrlqip
fi

step "ready"
echo "version $version is ready to release"
if git rev-parse -q --verify "refs/tags/v$version" >/dev/null; then
	echo "note: the tag v$version already exists"
else
	echo "note: the tag v$version does not exist yet"
fi
if [[ -n $(git status --porcelain) ]]; then
	echo "note: the working tree has uncommitted changes"
fi
