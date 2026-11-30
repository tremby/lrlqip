# lrlqip

Encoder and decoder for
[Lean Rada's CSS-only LQIP scheme](https://leanrada.com/notes/css-only-lqip/).

The encoder, [a Rust command-line tool](https://github.com/tremby/lrlqip)
bundled here as a binary, turns an image into one integer at build time.
Put it in a `--lqip` custom property,
and the decoder stylesheet renders a blurry placeholder until the image loads,
with no Javascript in the browser.
[Try it in your browser](https://tremby.github.io/lrlqip/).

```html
<img src="photo.jpg" loading="lazy" style="--lqip:-92437" width="300" height="225">
```

## Encoder

### From a shell

`npx lrlqip photo.jpg` prints the integer for one image.
Given several images or directories,
it prints results by path (`--format`) or keeps them in a datafile (`-d`),
which lets later runs skip unchanged images:

```sh
npx lrlqip -d lqip.json --strip 1 public/img
```

See [the options](https://github.com/tremby/lrlqip#options)
in the encoder's readme, or `--help` for the details.

Binaries are bundled for linux-x64, linux-arm64, darwin-x64, darwin-arm64,
and win32-x64 (which Windows on ARM runs under emulation).
Elsewhere, build the Rust crate and set `LRLQIP_BINARY` to its path.

### From Javascript

`lrlqip/encoder` wraps the binary for Node.

```js
import { encode, encodeMany } from "lrlqip/encoder";

// The integer, or null if the image has transparent pixels
const lqip = await encode("public/img/photo.jpg");

// Integers by key; takes the strip, prefix, jobs, and background options
const lqips = await encodeMany(["public/img"], { strip: 1 });
// { "img/photo.jpg": -92437, "img/other.png": 1234, … }
```

Both reject with the binary's message if an image can't be read or decoded.
Each `encode` starts a process, so for many images use `encodeMany`.

To use a datafile from Node,
run the binary (at `binaryPath()`) to update it, then read it:

```js
import { execFileSync } from "node:child_process";
import { readFileSync } from "node:fs";
import { binaryPath } from "lrlqip/encoder";

execFileSync(binaryPath(), ["--strip", "1", "-d", "lqip.json", "public/img"]);
const lqip = JSON.parse(readFileSync("lqip.json", "utf8"))["img/photo.jpg"].lqip;
```

## Decoder

The decoder is one CSS rule,
needing modern CSS
(`mod()`, `round()`, relative colours, `oklab()`, and `background-blend-mode`).
By default it applies to elements with `--lqip` in their inline style
that are `loading=lazy`, `preload=none`, or `.force-lqip`.
The forms other than plain CSS let you choose your own selector.

### Plain CSS

With a bundler, import `lrlqip/decoder/decoder.css` from JS or CSS.
Otherwise, copy `decoder/decoder.css` from the package.

### Sass

Needs Dart Sass 1.69 or later.

```scss
@use "lrlqip/decoder/sass" as lqip;

@include lqip.rule;                    // the default selector
@include lqip.rule(".thumbnail");      // your selector
.card img { @include lqip.decoder; }   // inside a rule of your own
```

The default selector can also be set with
`@use "lrlqip/decoder/sass" as lqip with ($selector: ".lqip");`.

### Tailwind CSS

Needs Tailwind 4.

```css
@plugin "lrlqip/decoder/tailwind";                         /* the default selector */
@plugin "lrlqip/decoder/tailwind" { selector: ".lqip"; }   /* your selector */
```

### Javascript

For CSS-in-JS and other tooling:

```js
import { selector, declarations } from "lrlqip/decoder";
```

## Import paths

| Import | What it is |
|---|---|
| `lrlqip/encoder` | `encode`, `encodeMany`, and `binaryPath` (Node only) |
| `lrlqip/decoder` | `selector` and `declarations` as data |
| `lrlqip/decoder/decoder.css` | the plain stylesheet |
| `lrlqip/decoder/sass` (or `…/sass.scss`) | Sass mixins |
| `lrlqip/decoder/tailwind` | the Tailwind 4 plugin |

There is no root export, so using one half never loads the other.
The JS modules work as ES modules and CommonJS, with Typescript types.
