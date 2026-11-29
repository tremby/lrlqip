# lrlqip

Encoder and decoder stylesheets for [Lean Rada's CSS-only LQIP scheme](https://leanrada.com/notes/css-only-lqip/).

The encoder turns an image into one integer.
You put that integer in a `--lqip` custom property on the `<img>`,
and a stylesheet turns it into a blurry placeholder until the real image loads.
No Javascript in the browser.

```html
<img src="photo.jpg" loading="lazy" style="--lqip:-92437" width="300" height="225">
```

This package has two halves:
the **encoder** (a native binary, run at build time)
and the **decoder** (CSS, in the form that suits your project).

## Encoder

### From a shell

Basic use: `npx lrlqip photo.jpg` prints the integer for one image.
You could use this for each image as part of a build script
or your application logic.

Alternatively you can pass in multiple images or any number of directories.
If you do this you need to either specify a stdout format with `--format`,
or a datafile with `-d`/`--datafile`, or both.

```sh
npx lrlqip --strip 1 -d lqip.json public/img
```

If a datafile is given,
only new and changed images are processed on later runs.
The datafile is Json, Yaml, or TSV, chosen by extension by default.
See the output of the `--help` flag
or [the encoder's readme](https://github.com/tremby/lrlqip#readme)
for full details and more options,
including keys and `--strip`, `--clean`, `--format`,
and how failures and transparent images are handled.

Binaries are bundled for linux-x64, linux-arm64,
darwin-x64, darwin-arm64,
and win32-x64 (Windows on ARM uses the x64 binary under emulation).
Nothing is downloaded at install time.
Elsewhere, build the Rust crate yourself and set `LRLQIP_BINARY` to its path.

### From Javascript

`lrlqip/encoder` wraps the binary for use in build scripts and application logic.
It is for Node only, works as an ES module or CommonJS, and has Typescript types.

```js
import { encode, encodeMany } from "lrlqip/encoder";

// One image, by path or as bytes: the integer, or null if it has transparent pixels
const lqip = await encode("public/img/photo.jpg");

// Many images, by key. Takes files and directories, and the --strip and --jobs options.
const lqips = await encodeMany(["public/img"], { strip: 1 });
// { "img/photo.jpg": -92437, "img/other.png": 1234, … }
```

Both reject, with the binary's error message, if an image can't be read or decoded.
`encodeMany` also rejects if any one image fails,
and returns no partial result;
transparent images are simply absent from it.

Each `encode` call starts a process.
For many images, `encodeMany` is faster
(they are processed in parallel in one process).

Potentially faster still is to use a datafile,
which allows skipping images that haven't changed since last time.
To use a datafile from Node, run the binary to update it and then read it.
`binaryPath()` is the absolute path of the binary for this machine.

```js
import { execFileSync } from "node:child_process";
import { readFileSync } from "node:fs";
import { binaryPath } from "lrlqip/encoder";

execFileSync(binaryPath(), ["--strip", "1", "-d", "lqip.json", "public/img"], { stdio: "inherit" });
const lqip = JSON.parse(readFileSync("lqip.json", "utf8"));
const value = lqip["img/photo.jpg"].lqip;
```

`execFileSync` throws if the binary exits non-zero; the exit status is on `error.status`.

## Decoder

The decoder is one CSS rule.
By default its selector targets
elements with `--lqip` in their inline style that are `loading=lazy`, `preload=none` or `.force-lqip`.
Pick whichever form below lets you change that, if you want to.

It needs modern CSS (`mod()`/`round()`, relative colour syntax, `oklab()`, `background-blend-mode`).

### Plain CSS

If you're using some kind of bundler, you can import it straight from the module.

- From JS: `import "lrlqip/decoder/decoder.css";`
- Or from CSS: `@import "lrlqip/decoder/decoder.css";`

Otherwise, copy or symlink the `decoder/decoder.css` file from the package,
then either import it into your stylesheet or link it from your HTML.

### Sass

Needs Dart Sass 1.69 or later (older versions reject relative colour syntax).
Loading the module emits nothing until you include a mixin.

```scss
@use "lrlqip/decoder/sass" as lqip;

@include lqip.rule;                    // the default's selector
@include lqip.rule(".thumbnail");      // your selector
.card img { @include lqip.decoder; }   // inside a rule of your own
```

To change the default selector for the module:

```scss
@use "lrlqip/decoder/sass" as lqip with ($selector: ".lqip");
@include lqip.rule;
```

Or you can use Sass's own `pkg:` importer (`@use "pkg:lrlqip/decoder/sass"`, Sass 1.71+).

### Tailwind CSS

The plugin needs Tailwind 4 and adds the decoder to the `base` layer.

```css
@plugin "lrlqip/decoder/tailwind";                         /* the default selector */
@plugin "lrlqip/decoder/tailwind" { selector: ".lqip"; }   /* your selector */
```

### Javascript

For CSS-in-JS and other tooling:

```js
import { selector, declarations } from "lrlqip/decoder";
// declarations: { "--lqip-ca": "mod(round(down, …), 4)", …, "background-image": "…" }
```

This module imports nothing, so it is safe to use in code that ends up in a browser bundle.

## Import paths

| Import | What it is |
|---|---|
| `lrlqip/encoder` | `encode`, `encodeMany` and `binaryPath` for build scripts (Node only) |
| `lrlqip/decoder` | `selector` and `declarations` as data |
| `lrlqip/decoder/decoder.css` | the plain stylesheet |
| `lrlqip/decoder/sass` | Sass mixins (`lrlqip/decoder/sass.scss` also works) |
| `lrlqip/decoder/tailwind` | the Tailwind 4 plugin |

There is no root export (`import "lrlqip"` fails),
so using one half never loads the other.
The JS modules work as ES modules and as CommonJS, and come with TypeScript types.
