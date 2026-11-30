{ lib, mkShell, rust-bin, zig, cargo-zigbuild, cargo-edit, nodejs, wasm-bindgen-cli }:
let
  rows = builtins.filter
    (line: line != "" && !(lib.hasPrefix "#" line))
    (lib.splitString "\n" (builtins.readFile ./scripts/targets.txt));
  triples = map (line: builtins.head (lib.splitString " " line)) rows;
  toolchain = rust-bin.stable.latest.default.override {
    # The released platforms, and the web demo's
    targets = lib.unique triples ++ [ "wasm32-unknown-unknown" ];
  };
in
mkShell {
  packages = [ toolchain zig cargo-zigbuild cargo-edit nodejs wasm-bindgen-cli ];
}
