#!/usr/bin/env bash

# Run a built lrlqip binary on the synthetic images in scripts/smoke/
# and check that it prints what scripts/smoke/expected.txt says.
# This is for binaries built for another platform than the one that built them:
# run it on that platform.
#
# Usage: scripts/smoke-test.sh <path to the lrlqip binary>

set -euo pipefail

[[ $# -eq 1 ]] || { echo "usage: $0 <path to the lrlqip binary>" >&2; exit 1; }
bin=$1
dir=$(cd "$(dirname "$0")" && pwd)/smoke

failed=0
"$bin" --version >/dev/null || { echo "FAIL: --version"; failed=1; }

while read -r name expected; do
	case $name in '' | '#'*) continue ;; esac
	status=0
	# Strip CR in case the platform's output has CRLF line endings.
	actual=$("$bin" "$dir/$name" 2>/dev/null | tr -d '\r') || status=$?
	if [[ $expected == transparent ]]; then
		[[ $status -eq 2 && -z $actual ]] && result=ok || result="FAIL (exit $status, printed '$actual')"
	else
		[[ $status -eq 0 && $actual == "$expected" ]] && result=ok || result="FAIL (exit $status, printed '$actual', expected $expected)"
	fi
	echo "$name: $result"
	[[ $result == ok ]] || failed=1
done <"$dir/expected.txt"

exit "$failed"
