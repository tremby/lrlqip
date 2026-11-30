#!/usr/bin/env bash

# Build what the web demo (web/index.html) needs, into web/pkg:
# the encoder as Wasm with its Javascript bindings,
# and a copy of the decoder stylesheet.
# Run it from the nix shell (nix develop), locally or in CI.
# Afterwards web/ is the whole site; serve it over HTTP, such as with
#   python3 -m http.server -d web --bind 127.0.0.1

set -euo pipefail
cd "$(dirname "$0")/.."

cargo build --locked -p lrlqip-web --profile wasm --target wasm32-unknown-unknown
rm -rf web/pkg
# The removed sections are only for debugging.
wasm-bindgen --target web --no-typescript --out-dir web/pkg \
	--remove-name-section --remove-producers-section \
	target/wasm32-unknown-unknown/wasm/lrlqip_web.wasm
cp lqip-decoder.css web/pkg/
