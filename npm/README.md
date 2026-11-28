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

For a whole folder of images, keep the results in a datafile
that your templates or build can read:

```sh
npx lrlqip --strip 1 -d lqip.json public/img
```

Only new and changed images are encoded on later runs,
and images are processed in parallel.
The datafile is JSON, YAML or TSV, chosen by extension.
See the output of the `--help` flag
or [the encoder's readme](https://github.com/tremby/lrlqip#readme)
for full details: keys and `--strip`, `--clean`, `--format`, and how failures
and transparent images are handled.

The meaning of the printed integer will not change as the command line grows:
`lrlqip photo.jpg` always prints just the integer,
and the exit statuses (0 ok, 1 error, 2 transparent) stay as they are.

Binaries are bundled for linux-x64, linux-arm64,
darwin-x64, darwin-arm64,
and win32-x64 (Windows on ARM uses the x64 binary under emulation).
Nothing is downloaded at install time.
Elsewhere, build the Rust crate yourself and set `LRLQIP_BINARY` to its path.

From a build script:

```js
import { execFileSync } from "node:child_process";
import { binaryPath } from "lrlqip";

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

Sass's own `pkg:` importer (`@use "pkg:lrlqip/mixins"`, Sass 1.71+) and a `node_modules` load path both work.
The package's export map also carries `sass` and `style` conditions, for resolvers that look for them.

### Tailwind CSS

The plugin needs Tailwind 4 and adds the decoder to the `base` layer.

```css
@plugin "lrlqip/tailwind";                         /* the default selector */
@plugin "lrlqip/tailwind" { selector: ".lqip"; }   /* your selector */
```

### Javascript

For CSS-in-JS and other tooling:

```js
import { selector, declarations } from "lrlqip";
// declarations: { "--lqip-ca": "mod(round(down, …), 4)", …, "background-image": "…" }
```
