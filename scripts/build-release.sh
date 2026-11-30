#!/usr/bin/env bash

# Build the encoder for every platform in scripts/targets.txt,
# from this one machine,
# using Zig as the linker (the crate has only pure-Rust dependencies).
#
# The platforms are built in parallel:
# each build has stretches that use only one or two cores
# (some dependencies, the final codegen and linking),
# so building them one after another leaves cores idle.
# Each platform has its own target directory (target/cross/<triple>),
# because parallel cargo runs sharing one would wait on each other's lock,
# and its own cargo-zigbuild cache directory (target/cross/<triple>/zigbuild):
# every cargo-zigbuild run creates the same `ar` and `lib` links in its cache directory,
# checking first whether they exist, so runs starting together on a fresh machine can race,
# and the loser fails with "File exists".
# Zig's own cache is safe to share.
# The builds' output is shown as it comes, each line prefixed with its platform,
# and kept in target/cross/<triple>.log; a failed build's log is shown again at the end.
#
# Then for each platform:
# - put the binary in npm/vendor/<platform>/, for the npm package, and
# - write dist/lrlqip-<triple>-v<version>.tar.gz (.zip on Windows),
#   holding the binary and the license files, which have to travel with it.
# dist/SHA256SUMS covers this version's archives. Nothing is published.
#
# Needs cargo-zigbuild, `zig` on PATH, GNU tar, zip (for Windows),
# and the Rust standard library for each target
# (`rustup target add <triple>`, or the nix shell).
# Run from anywhere.

set -euo pipefail
cd "$(dirname "$0")/.."

version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
mkdir -p dist target/cross

# Download every dependency first, so the parallel builds don't all try to at once.
cargo fetch --locked

# Rust's std links `synchronization` on Windows, which zig's bundled mingw-w64 lacks,
# so make a stand-in import library for the Windows builds.
# (Breaks if this path contains spaces.)
stub=$PWD/target/winlibs
mkdir -p "$stub"
printf 'LIBRARY api-ms-win-core-synch-l1-2-0\nEXPORTS\nWaitOnAddress\nWakeByAddressAll\nWakeByAddressSingle\n' >"$stub/synchronization.def"
zig dlltool -m i386:x86-64 -d "$stub/synchronization.def" -l "$stub/libsynchronization.a"

# The exit status is cargo's, since pipefail is set.
build() {
	local triple=$1 key=$2 flags=${RUSTFLAGS:-}
	[[ $triple == *windows-gnu ]] && flags+=" -L native=$stub"
	RUSTFLAGS=$flags CARGO_TARGET_DIR=target/cross/$triple CARGO_ZIGBUILD_CACHE_DIR=$PWD/target/cross/$triple/zigbuild \
		cargo zigbuild --release --locked --target "$triple" 2>&1 |
		tee "target/cross/$triple.log" |
		sed -u "s/^/[$key] /"
}

echo "building every platform in parallel..."
triples=()
pids=()
while read -r triple key _; do
	case $triple in '' | '#'*) continue ;; esac
	build "$triple" "$key" &
	triples+=("$triple")
	pids+=($!)
done <scripts/targets.txt

start=$SECONDS
failed=()
for i in "${!pids[@]}"; do
	if wait "${pids[$i]}"; then
		echo "built ${triples[$i]} ($((SECONDS - start))s)"
	else
		failed+=("${triples[$i]}")
	fi
done
if [[ ${#failed[@]} -gt 0 ]]; then
	for triple in "${failed[@]}"; do
		echo
		echo "==== ${triple} failed; its build output (target/cross/$triple.log):"
		cat "target/cross/$triple.log"
	done
	echo
	echo "failed: ${failed[*]}" >&2
	exit 1
fi

while read -r triple key exe _; do
	case $triple in '' | '#'*) continue ;; esac
	built=target/cross/$triple/$triple/release/$exe

	mkdir -p "npm/vendor/$key"
	cp "$built" "npm/vendor/$key/$exe"

	name=lrlqip-$triple-v$version
	rm -rf "dist/$name" && mkdir "dist/$name"
	cp "$built" LICENCE THIRD-PARTY-NOTICES.md README.md "dist/$name/"
	case $exe in
	*.exe) (cd dist && rm -f "$name.zip" && zip -qr "$name.zip" "$name") ;;
	*) tar -C dist --owner=0 --group=0 --numeric-owner -czf "dist/$name.tar.gz" "$name" ;;
	esac
	rm -r "dist/$name"
done <scripts/targets.txt

(cd dist && sha256sum lrlqip-*-v"$version".* >SHA256SUMS)
archives=(dist/lrlqip-*-v"$version".*)
echo "built: npm/vendor/ and ${#archives[@]} archives in dist/ (see dist/SHA256SUMS)"
