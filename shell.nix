{ lib, mkShell, rust-bin, zig, cargo-zigbuild, cargo-edit, nodejs }:
let
  rows = builtins.filter
    (line: line != "" && !(lib.hasPrefix "#" line))
    (lib.splitString "\n" (builtins.readFile ./scripts/targets.txt));
  triples = map (line: builtins.head (lib.splitString " " line)) rows;
  toolchain = rust-bin.stable.latest.default.override {
    targets = lib.unique triples;
  };
in
mkShell {
  packages = [ toolchain zig cargo-zigbuild cargo-edit nodejs ];
}
