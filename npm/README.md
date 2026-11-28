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

### Examples

From a build script:

```js
import { execFileSync } from "node:child_process";
import { binaryPath } from "lrlqip/encoder";

const lqip = Number(execFileSync(binaryPath(), [file], { encoding: "utf8" }));
```

`execFileSync` throws if the binary exits non-zero; the exit status is on `error.status`.

To use a datafile from the same script, run the binary to update it and then read it:

```js
import { readFileSync } from "node:fs";

execFileSync(binaryPath(), ["--strip", "1", "-d", "lqip.json", "public/img"], { stdio: "inherit" });
const lqip = JSON.parse(readFileSync("lqip.json", "utf8"));
const value = lqip["img/photo.jpg"].lqip;
```

## Decoder

The decoder is one rule.
By default its selector targets
elements with `--lqip` in their inline style that are `loading=lazy`, `preload=none` or `.force-lqip`.
Pick whichever form below lets you change that, if you want to.

It needs modern CSS (`mod()`/`round()`, relative colour syntax, `oklab()`, `background-blend-mode`).

### Plain CSS

If you're using some kind of bundler, you can import it straight from the module.

- From JS: `import "lrlqip/lqip-decoder.css";`
- Or from CSS: `@import "lrlqip/lqip-decoder.css";`

Otherwise, copy or symlink the `lqip-decoder.css` file,
then either import it into your stylesheet or link it from your HTML.

### Sass

Needs Dart Sass 1.69 or later (older versions reject relative colour syntax).
Loading the module emits nothing until you include a mixin.

```scss
@use "lrlqip/mixins" as lqip;

@include lqip.rule;                    // the default's selector
@include lqip.rule(".thumbnail");      // your selector
.card img { @include lqip.decoder; }   // inside a rule of your own
```

To change the default selector for the module:

```scss
@use "lrlqip/mixins" as lqip with ($selector: ".lqip");
@include lqip.rule;
```

Or you can use Sass's own `pkg:` importer (`@use "pkg:lrlqip/mixins"`, Sass 1.71+).

### Tailwind CSS

The plugin needs Tailwind 4 and adds the decoder to the `base` layer.

```css
@plugin "lrlqip/tailwind";                         /* the default selector */
@plugin "lrlqip/tailwind" { selector: ".lqip"; }   /* your selector */
```

### Javascript

For CSS-in-JS and other tooling:

```js
import { selector, declarations } from "lrlqip/decoder";
// declarations: { "--lqip-ca": "mod(round(down, …), 4)", …, "background-image": "…" }
```

This module imports nothing, so it is safe to use in code that ends up in a browser bundle.
The package has two entry points, `lrlqip/decoder` (this)
and `lrlqip/encoder` (for build scripts, Node only),
and no root export, so that using one never pulls in the other.
Both work as ES modules and as CommonJS, and come with TypeScript types.
