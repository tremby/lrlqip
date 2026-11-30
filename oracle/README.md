# Reference comparison

This compares `lrlqip` with the original encoder,
[`lqip.mjs` from Lean Rada's site](https://github.com/Kalabasa/leanrada.com/blob/10ac3f8f657e54aac0970563cd33e488ec36d42f/main/scripts/update/lqip/lqip.mjs),
running under Node with the versions of its dependencies which his site locks.
It is run by hand, not in CI.

## Setting up

From this directory, with Node, Cargo, Bash, curl, and Git available:

```sh
npm ci
npm run fetch
```

The second command downloads the original into `upstream/`, at a pinned commit,
and checks it against known checksums.
It also downloads the images from his article about the scheme,
into `upstream/site/`.
None of this is kept in this repository.
The original is run as downloaded,
apart from an added export and stand-ins for two imports from the rest of the site
(see `fetch.sh`).

## Comparing

```sh
node compare.mjs --originals upstream/site    # the article's images
node compare.mjs ~/photos
node compare.mjs --originals ~/photos one-more.jpg
```

Directories are searched recursively for Jpeg, PNG, WebP, and Gif files.
sharp can't read Jpeg XL, so those can't be compared.
The release binary is built first, unless `--lrlqip PATH` names one to test.

Each image is saved as a lossless PNG copy, and both encoders are run on that.
This compares the encoders themselves,
without differences between their image decoders.
The copy is made by sharp,
with Exif orientation and any colour profile already applied.
All of these are expected to match,
except for images smaller than 3×2 pixels, which are counted separately.

`--originals` runs both on the original files as well.
Some mismatches are expected there, for the reasons under
"Fidelity to the original encoder" in [the main readme](../README.md#fidelity-to-the-original-encoder).
Images with colour profiles are counted separately.

`--html report.html` also writes a page showing each mismatch:
the image, then the placeholders for `lrlqip`'s value and for the original's,
both drawn by this repository's `lqip-decoder.css`.
The file is self-contained, with small copies of the images in it.

The exit status is 0 if every lossless copy which is expected to match did,
1 if any didn't,
and 2 if any image couldn't be compared, or on other errors.
