# lrlqip

Encoder for [Lean Rada's CSS-only LQIP scheme](https://leanrada.com/notes/css-only-lqip/).
It prints one integer per image; `lqip-decoder.css` turns that integer back into a blurry placeholder.

## Usage

- `lrlqip photo.jpg` encodes the image and prints the integer, for example `-92437`
- `lrlqip -v photo.png` also dumps intermediate values to stderr
- Images can be passed in on stdin, such as `cat photo.jpg | lrlqip -`

Exit status:
- `0` ok
- `1` error
- `2` the image has transparent pixels (nothing is printed; the scheme cannot represent alpha).
  An alpha channel that is fully opaque is fine.

The integers output by the encoder are then used in HTML
along with the decoder CSS stylesheet:

```html
<link rel="stylesheet" href="lqip-decoder.css">
<img src="photo.jpg" loading="lazy" style="--lqip:-92437" width="300" height="225">
```

### With Nix

- Run without installing: `nix run github:tremby/lrlqip`
- In temporary shell: `nix shell github:tremby/lrlqip` then `lrlqip`
- Install to Nix profile: `nix profile install github:tremby/lrlqip`
- NixOS: add flake to your `flake.nix` as usual, then `lrlqip`
- Development: check out the repo, then `nix develop`,
  then use standard Rust tools as below

### Building with the Rust toolchain

- Make a build: `cargo build --release`;
  the binary will then be at `target/release/lrlqip`

## Decoder stylesheet

A suitable stylesheet is included as [`lqip-decoder.css`](lqip-decoder.css),
which can be copied to your project.
As written, placeholders apply to `loading=lazy`, `preload=none`, or `.force-lqip` elements
carrying `--lqip:` in their inline style.
It needs modern CSS (`mod()`/`round()`, relative colour syntax, `oklab()`, `background-blend-mode`).

## npm package

`npm/` is a package, also called `lrlqip`, for web projects.
It bundles prebuilt binaries (`npx lrlqip photo.jpg`)
and the decoder as plain CSS, Sass mixins, a Tailwind 4 plugin and a JS module,
so the selector can be chosen by the developer.
See [`npm/README.md`](npm/README.md) for usage.

### Building and publishing

From Nix:

```sh
# bump the version in Cargo.toml and npm/package.json (prepack refuses if they differ)
nix develop .#release
rm -rf dist
scripts/build-release.sh # archives and checksums are put in dist, loose binaries in npm/vendor
cd npm
npm ci
npm test
npm pack # optional, to inspect what will be published
npm publish
cd ..
gh release create <version> dist/*
```

Cross builds from Linux print some warnings that can be ignored:

- Linux targets: `ignoring deprecated linker optimization setting "1"`.
  rustc passes `-Wl,-O1`; zig's linker ignores it.
- macOS targets: `invoking "xcrun" ... to find MacOSX.sdk failed`.
  rustc looks for Apple's SDK, which a Linux machine doesn't have.
  Zig links against its own libSystem stubs instead, so the link succeeds;
  the real test is running the binary on a Mac.

For the Windows target the script generates a small `libsynchronization.a` with `zig dlltool`,
because Rust's standard library links it and zig's bundled mingw-w64 doesn't provide it.

The cross-built binaries can't be run on the build machine.
Before publishing, install the packed tarball (or unpack an archive) on a machine of each kind
and run it on an image.
Downloaded macOS binaries are not signed or notarized,
so Gatekeeper may block one that was fetched in a browser (npm installs and `curl` are not affected).

For the npm pack test on this machine only, `cargo build --release`
and copy `target/release/lrlqip` to `npm/vendor/<platform>/` (for example `linux-x64`).

## The encoding

`value = -2^19 + c0<<18 + c1<<16 + c2<<14 + c3<<12 + c4<<10 + c5<<8 + ll<<6 + aaa<<3 + bbb`

- `c0..c5`: six 2-bit cells of a 3x2 grid, row-major,
  each `0.5 + dL` (Oklab lightness relative to the base colour),
  rounded to 0..3.
- `ll, aaa, bbb`: base colour in Oklab.
  Decoded as `L = ll/3*0.6+0.2`, `a = aaa/8*0.7-0.35`, `b = (bbb+1)/8*0.7-0.35`
  (note the asymmetric `+1`).

`src/lib.rs::layout` holds these constants;
`tests/css_contract.rs` parses `lqip-decoder.css` and fails if it disagrees.

## Fidelity to the original encoder

The pipeline follows Lean Rada's script as of the time of writing:
dominant colour from a 4-colour MMCQ (every 10th pixel),
then `gamma(2)` -> 3x2 Lanczos3 resize -> LAB sharpen(0.5) -> Oklab.
The resize, shrink, sharpen and colour round-trip reproduce libvips (what sharp uses) byte for byte;
this was checked against sharp on real and random images.

Known differences:

- Jpeg decoding uses a different decoder from libjpeg,
  so about 1 Jpeg in 40 can land in a neighbouring bucket.
  The original also re-encodes Jpegs at quality 80 before choosing the dominant colour;
  this encoder does not.
- Exif orientation is applied (the original ignores it).
- Images smaller than 3px wide or 2px tall use nearest-pixel upscaling,
  not libvips's bicubic.

## Tests

`cargo test` runs the stylesheet contract tests and golden values produced by the original encoder
on synthetic images generated in the test itself (no fixtures).

`npm test` (in `npm/`) checks that every CSS form matches `lqip-decoder.css`
(Sass output and Tailwind 4 output, token for token),
and packs the package, installs it into a scratch project and uses it.

## Licence

MIT; see `LICENCE`.
This project incorporates or derives from third-party work;
the notices are in `THIRD-PARTY-NOTICES.md` and must be kept with the affected files:

- `lqip-decoder.css` and the scheme: leanrada.com (MIT for code samples and algorithms).
- `src/quant.rs`: a port of `@lokesh.dhakar/quantize` (MIT).
- `src/color.rs`: Bjorn Ottosson's Oklab (public domain, MIT alternative).
- `src/resample.rs`: written from scratch to reproduce libvips (LGPL) behaviour; see the notes.
