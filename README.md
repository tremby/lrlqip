# lrlqip

Encoder for [Lean Rada's CSS-only LQIP scheme](https://leanrada.com/notes/css-only-lqip/).
It prints one integer per image; `lqip-decoder.css` turns that integer back into a blurry placeholder.

## Usage

First, the encoder is used to produce one integer per image.

- It can be called one image at a time, such as by a custom script:

  ```sh
  lrlqip assets/images/photo.png
  ```

- or it can be called over many images or directories at once
  and automatically manage a file containing the results.

  ```sh
  lrlqip assets/images --datafile generated/lqips.json
  ```

You then use the integers output by the encoder in your HTML,
and include the decoder CSS stylesheet
(included with this project as [`lqip-decoder.css`](lqip-decoder.css))
so that they can be rendered:

```html
<link rel="stylesheet" href="lqip-decoder.css">
<img src="photo.jpg" loading="lazy" style="--lqip:-92437" width="300" height="225">
```

For web projects where it would be useful, an NPM package `lrlqip` exists
which bundles the encoder binary, a thin JS wrapper around it,
and the decoder in a few different forms.

```sh
npm install lrlqip
```

### Single image

Given one image file, `lrlqip` prints the integer and nothing else:

- `lrlqip photo.jpg` prints the integer, for example `-92437`
- Images can be passed in on stdin, such as `cat photo.jpg | lrlqip -`

Exit status:
- `0` ok
- `1` error
- `2` the image has transparent pixels (nothing is printed; the scheme cannot represent alpha).
  An alpha channel that is fully opaque is fine.

### Many images

Given several files, or any number of directories,
`lrlqip` prints results keyed by path.
You choose a format with `-f`/`--format` (`tsv`, `json`, or `yaml`),
or keep the results in a datafile, or both.

```sh
lrlqip -f tsv public/img      # key<TAB>integer, one line per image, sorted by key
lrlqip -f json a.jpg b.png    # { "a.jpg": -92437, "b.png": 1234 }
lrlqip -d lqip.json public/img
```

- Directories are searched recursively, in sorted order, following symlinks.
  Only `.jpg`, `.jpeg` and `.png` files are picked up,
  and names starting with a dot are skipped
  (a dot-file named on the command line is still processed).
- Keys are the paths with duplicate slashes and `.` segments removed and `/` as the separator.
  `--strip N` removes the first N segments (like `tar --strip-components`),
  so that keys can match the URLs your site serves:
  `lrlqip --strip 1 -d lqip.json public/img` gives keys like `img/photo.jpg`.
  The root of an absolute path is not counted as a segment.
  A path with fewer than N segments, a `..` that isn't stripped away,
  or two files with the same key is an error.
- `-j N`/`--jobs N` sets how many images are processed at once.
  The default is the number of cores.
  Each image being processed needs several times its decoded size in memory
  (about 300 MB for a 24 megapixel image), so lower this for very large images.
  The output does not change based on it (though extra output on strerr via `--verbose` may).

### Writing results to a file

`-d PATH`/`--datafile PATH` names a file to read, if it exists, and write when the run is done.
Its format is chosen by extension: `.json`, `.yaml`/`.yml` or `.tsv`
(or `--datafile-format`).
With a datafile, nothing is printed to stdout unless you also give `-f`.
Each entry holds the integer, the SHA-256 of the image file
(the same as `sha256sum` prints) and the version of the encoding algorithm:

```json
{
  "img/a.jpg": { "lqip": -92437, "hash": "e3b0c442…", "version": 1 },
  "img/b.png": { "lqip": 1234, "hash": "ba7816bf…", "version": 1 }
}
```

Yaml has the same shape. TSV is headerless,
with the columns key, integer, hash, version.
Rewriting a Yaml file loses any comments in it.
A file that is already up to date is not rewritten.

An entry is reused if the image's hash and the algorithm version both match,
so after a change to the encoder old values are recomputed rather than trusted.
`--force` recomputes everything.
Entries for images that weren't part of the run are left alone.
`--clean` removes entries beneath the directories you gave whose images are no longer there;
without it, the summary says how many entries it would remove.
(Named files never cause anything else to be cleaned,
and if `--strip` consumes a directory's whole path every entry in the file is in its scope.)

A web application reads the file and writes `style="--lqip:<integer>"`.

### Failures

- An image with transparent pixels is skipped, gets no entry,
  and any entry it had before is removed.
  This does not affect the exit status.
- Any other failure (unreadable, corrupt, unsupported)
  is reported on stderr and gives exit status `1`.
  The image's old entry is kept, and everything else is still processed and written.
- Problems with the request itself (a missing input, a bad `--strip`, duplicate keys,
  a malformed datafile) abort before any work is done and leave the datafile untouched.
- Stderr ends with a summary such as
  `12 computed, 30 skipped, 3 transparent (1 entry removed), 0 failed`.
  `-v` names every image and what happened to it; `-q` silences everything except failures.
  Stdout only ever carries results.

## Usage with Nix

- Run without installing: `nix run github:tremby/lrlqip`
- In a temporary shell: `nix shell github:tremby/lrlqip` then `lrlqip`
- Install to Nix profile: `nix profile install github:tremby/lrlqip`
- NixOS: add flake to your `flake.nix` as usual and add it to your packages,
  then `lrlqip`
- Development: check out the repo, then `nix develop`,
  then use standard Rust tools as below

## Building with the Rust toolchain

- Make a build: `cargo build --release`;
  the binary will then be at `target/release/lrlqip`

## NPM package

`npm/` is a package, also called `lrlqip`, for web projects.
It bundles prebuilt binaries (`npx lrlqip photo.jpg`)
and the decoder as plain CSS, Sass mixins, a Tailwind 4 plugin and a JS module,
so the selector can be chosen by the developer.
See [`npm/README.md`](npm/README.md) for usage.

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

`cargo test` runs the stylesheet contract tests,
golden values produced by the original encoder on synthetic images generated in the test itself (no fixtures),
and tests of the command line (single images, directories, datafiles, failures, `--clean`)
that run the built binary on images generated in the test.

If a change could alter the integer produced for the same pixels
(a quantisation fix, a different sharpen sigma, an image decoder upgrade that changes pixels),
bump `ALGORITHM_VERSION` in `src/lib.rs` so that datafiles recompute their entries.
The golden tests moving is the prompt.

`npm test` (in `npm/`) checks that every CSS form matches `lqip-decoder.css`
(Sass output and Tailwind 4 output, token for token),
and packs the package, installs it into a scratch project and uses it.

## Releasing

GitHub Actions does the release when a version tag is pushed.
From the nix shell (`nix develop`):

```sh
scripts/set-version.sh minor   # or major, patch, or an exact version such as 0.3.0-rc.1
git diff                       # Cargo.toml, Cargo.lock, npm/package.json, npm/package-lock.json
git commit -am "Version 0.3.0"
scripts/release-check.sh       # optional, but it is what CI will run
git push
git tag -a v0.3.0 -m "Version 0.3.0"
git push origin v0.3.0
```

`scripts/set-version.sh` sets the version of the crate and the npm package together.

`scripts/release-check.sh` is the whole check, the same locally and in CI.
It needs no tag and publishes nothing:
it checks that the versions agree,
runs `cargo fmt --check`, clippy and the Rust tests,
builds every platform (`scripts/build-release.sh`),
runs the npm package's tests with those binaries,
and checks the archives and checksums.
Afterwards `dist/` holds what the GitHub release gets
and `npm/vendor/` the binaries for the npm package.

The workflows, in `.github/workflows/`:

- `ci.yml`, on every push to main and pull request:
  the Rust tests on Linux (x64 and arm64), macOS and Windows,
  then everything in `build.yml`.
- `build.yml`: runs `scripts/release-check.sh` in the nix shell,
  then runs each built binary on its own platform
  (`scripts/smoke-test.sh`, with the images in `scripts/smoke/`),
  since the macOS and Windows binaries are cross-built on Linux.
- `release.yml`, on a tag `v*` on main:
  requires the tag to be `v` plus the version,
  does all of `build.yml`, creates the GitHub release with the archives and checksums,
  and publishes to npm (a version with a `-`, such as `0.3.0-rc.1`,
  becomes a GitHub prerelease and the npm `next` tag).
  Both steps are safe to re-run, and a version already on npm is skipped.
  Running it by hand from the Actions tab rehearses everything without publishing.

npm publishing uses trusted publishing, configured on npmjs.com
for this repository and the workflow file name `release.yml`,
so renaming that file breaks publishing.

If the encoder's output legitimately changes,
the values in `scripts/smoke/expected.txt` need regenerating along with the golden tests.

## Licence

MIT; see `LICENCE`.
This project incorporates or derives from third-party work;
the notices are in `THIRD-PARTY-NOTICES.md` and must be kept with the affected files:

- `lqip-decoder.css` and the scheme: leanrada.com (MIT for code samples and algorithms).
- `src/quant.rs`: a port of `@lokesh.dhakar/quantize` (MIT).
- `src/color.rs`: Bjorn Ottosson's Oklab (public domain, MIT alternative).
- `src/resample.rs`: written from scratch to reproduce libvips (LGPL) behaviour; see the notes.
