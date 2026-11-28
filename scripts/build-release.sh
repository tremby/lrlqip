#!/usr/bin/env bash
# Builds the encoder for every platform in scripts/targets.txt, from this one
# machine, using Zig as the linker (the crate has only pure-Rust dependencies).
#
# For each platform it
#   * puts the binary in npm/vendor/<platform>/, for the npm package, and
#   * writes dist/lrlqip-<triple>-v<version>.tar.gz (.zip on Windows), holding the
#     binary and the licence files, which have to travel with it.
# dist/SHA256SUMS covers this version's archives. Nothing is published.
#
# Needs cargo-zigbuild, `zig` on PATH, GNU tar, zip (for Windows), and the Rust
# standard library for each target (`rustup target add <triple>`, or the nix
# release shell). Run from anywhere.

set -euo pipefail
cd "$(dirname "$0")/.."

version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
mkdir -p dist

while read -r triple key exe _; do
	case $triple in '' | '#'*) continue ;; esac

	flags=${RUSTFLAGS:-}
	if [[ $triple == *windows-gnu ]]; then
		# Rust's std links `synchronization`, which zig's bundled mingw-w64 lacks, so
		# make a stand-in import library. (Breaks if this path contains spaces.)
		stub=$PWD/target/winlibs
		mkdir -p "$stub"
		printf 'LIBRARY api-ms-win-core-synch-l1-2-0\nEXPORTS\nWaitOnAddress\nWakeByAddressAll\nWakeByAddressSingle\n' >"$stub/synchronization.def"
		zig dlltool -m i386:x86-64 -d "$stub/synchronization.def" -l "$stub/libsynchronization.a"
		flags+=" -L native=$stub"
	fi
	RUSTFLAGS=$flags cargo zigbuild --release --target "$triple"
	built=target/$triple/release/$exe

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
echo "built: npm/vendor/ and $(ls dist | grep -c -- "-v$version\.") archives in dist/ (see dist/SHA256SUMS)"
