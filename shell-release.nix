{ lib, mkShell, rust-bin, zig, cargo-zigbuild, nodejs }:
let
  targets = builtins.fromJSON (builtins.readFile ./npm/scripts/targets.json);
  toolchain = rust-bin.stable.latest.default.override {
    targets = lib.unique (map (t: t.rust) (builtins.attrValues targets));
  };
in
mkShell {
  packages = [ toolchain zig cargo-zigbuild nodejs ];
}
