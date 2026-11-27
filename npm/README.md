# lrlqip

Encoder and decoder stylesheets for [Lean Rada's CSS-only LQIP scheme](https://leanrada.com/notes/css-only-lqip/).

The encoder turns an image into one integer. You put that integer in a `--lqip` custom property on the `<img>`, and a stylesheet turns it into a blurry placeholder until the real image loads. No JavaScript in the browser.

```html
<img src="photo.jpg" loading="lazy" style="--lqip:-92437" width="300" height="225">
```

This package has two halves: the **encoder** (a native binary, run at build time) and the **decoder** (CSS, in the form that suits your project).

## Encoder

```sh
npx lrlqip photo.jpg        # prints e.g. -92437
cat photo.png | npx lrlqip -
```

JPEG and PNG are supported. Exit status is `0` on success, `1` on error, and `2` if the image has transparent pixels (nothing is printed; the scheme cannot represent alpha). An alpha channel that is fully opaque is fine.

Binaries are bundled for linux-x64, linux-arm64, darwin-x64, darwin-arm64 and win32-x64 (Windows on ARM uses the x64 binary under emulation). Nothing is downloaded at install time. Elsewhere, build the Rust crate yourself and set `LRLQIP_BINARY` to its path.

From a build script:

```js
import { execFileSync } from "node:child_process";
import { binaryPath } from "lrlqip";

const lqip = Number(execFileSync(binaryPath(), [file], { encoding: "utf8" }));
```

`execFileSync` throws if the binary exits non-zero; the exit status is on `error.status`.

## Decoder

The decoder is one rule. By default its selector is the original author's: elements with `--lqip` in their inline style that are `loading=lazy`, `preload=none` or `.force-lqip`. Pick whichever form below lets you change that, if you want to.

It needs modern CSS (`mod()`/`round()`, relative colour syntax, `oklab()`, `background-blend-mode`).

### Plain CSS

The author's selector, fixed:

```css
@import "lrlqip/lqip-decoder.css";
```

or `<link rel="stylesheet" href="node_modules/lrlqip/lqip-decoder.css">`, or copy the file.

### Sass

Needs Dart Sass 1.69 or later (older versions reject relative colour syntax). Loading the module emits nothing until you include a mixin.

```scss
@use "lrlqip/mixins" as lqip;

@include lqip.rule;                    // the author's selector
@include lqip.rule(".thumbnail");      // your selector
.card img { @include lqip.decoder; }   // inside a rule of your own
```

To change the default selector for the module:

```scss
@use "lrlqip/mixins" as lqip with ($selector: ".lqip");
@include lqip.rule;
```

Sass's own `pkg:` importer (`@use "pkg:lrlqip/mixins"`, Sass 1.71+) and a `node_modules` load path both work. The package's export map also carries `sass` and `style` conditions, for resolvers that look for them.

### Tailwind CSS

The plugin needs Tailwind 4 and adds the decoder to the `base` layer.

```css
@plugin "lrlqip/tailwind";                         /* the author's selector */
@plugin "lrlqip/tailwind" { selector: ".lqip"; }   /* your selector */
```

### JavaScript

For CSS-in-JS and other tooling:

```js
import { selector, declarations } from "lrlqip";
// declarations: { "--lqip-ca": "mod(round(down, …), 4)", …, "background-image": "…" }
```

## Notes

- The CLI currently prints just the integer. It will grow; the integer's meaning will not change.
- The decoder stylesheet and the encoder are tested against each other, so a placeholder always means what the encoder says it does.
- Licence: MIT. Third-party notices are in `THIRD-PARTY-NOTICES.md`.
- Source and issues: <https://github.com/tremby/lrlqip>
