#!/usr/bin/env bash

# Download the original encoder from Lean Rada's site into upstream/ (gitignored),
# and make it importable on its own.
# Also download the images from his article about the scheme, to compare on.
#
# Usage: oracle/fetch.sh

set -euo pipefail
cd "$(dirname "$0")"

# The last commit on the src branch to change these files, at the time of writing.
# To move to a newer one, change this and the checksums,
# and check that package.json still has the versions the author uses.
commit=10ac3f8f657e54aac0970563cd33e488ec36d42f
repository=Kalabasa/leanrada.com
base=https://raw.githubusercontent.com/$repository/$commit/main/scripts/update

rm -rf upstream
mkdir -p upstream/lqip upstream/lib/color upstream/rewrite
while read -r sum file; do
	curl -fsSL "$base/$file" -o "upstream/$file"
	echo "$sum  upstream/$file" | sha256sum --check --quiet
done <<'END'
ac36edd9a20204e2d1f3b23e5282653da33e2e14ee710cd3a46d82e81e8350d0 lqip/lqip.mjs
2c469cc582649f2a4ec212d608204250d1d87382ec06ea4d80362a4daa4633f6 lib/color/convert.mjs
248564ba4656b235f081519ae7a370f40fa4c415d606e69effed4d756916461a lib/color/thief.mjs
END

# lqip.mjs is part of the site's build. Stand in for the two parts of that build
# it imports (neither takes part in encoding),
# and export the function which encodes an image and writes the result to an element.
echo 'export const getDirs = () => ({});' >upstream/lib/script.mjs
echo 'export const rewrite = () => {};' >upstream/rewrite/rewrite.mjs
printf '\nexport { applyElementLQIP };\n' >>upstream/lqip/lqip.mjs

# Only the article's images, in their place in the site's tree.
# Git checks their contents against the commit.
git init -q upstream/site
git -C upstream/site remote add origin "https://github.com/$repository.git"
article=/main/site/notes/css-only-lqip
git -C upstream/site sparse-checkout set --no-cone "$article/**/*.jpg" "$article/**/*.png"
git -C upstream/site fetch -q --depth 1 --filter=blob:none origin "$commit"
git -C upstream/site checkout -q FETCH_HEAD

echo "fetched the original encoder and the article's images at $commit"
