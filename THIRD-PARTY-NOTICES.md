# Third-party notices

This project is MIT licensed (see `LICENCE`).
It incorporates or derives from the work below.
Every licence on the code is permissive;
the demo's example photos have their own, below.

## Incorporated or derived

### `lqip-decoder.css` and the encoding scheme: leanrada.com

- The stylesheet is the non-simplified decoder from
  <https://github.com/Kalabasa/leanrada.com> (`main/site/common.css`),
  copied verbatim apart from removing the site's `@layer base` wrapper
  and its indentation. The scheme and algorithm are from
  <https://leanrada.com/notes/css-only-lqip/>.
- Licence: MIT. That repository's README states:
  "All code samples and algorithms in blog posts are released under the MIT License",
  and reserves everything else (site design, artwork, written content)
  as "(c) leanrada.com, all rights reserved".
  The repository has no `LICENSE`/`LICENSE` file
  and the README names no individual copyright holder,
  so the holder is given as it appears there: (c) leanrada.com.
  Only the code and algorithm are used here;
  none of the site's images, text or design.

### `src/quant.rs`: colour quantiser (MMCQ)

- A port of `@lokesh.dhakar/quantize` 1.4.0 (MIT), which is a fork of `quantize` (MIT).
  Lineage of copyright, as stated in those sources:
  - quantize.js (c) 2008 Nick Rabinowitz, MIT
  - node.js port (c) 2014 Olivier Lesnicki, MIT
- The upstream file also credits Protovis (c) 2010 Stanford Visualization Group, BSD,
  for three small helper functions (`naturalOrder`, `sum`, `max`).
  Those helpers are not used in this port.
- The pixel-sampling approach and parameters (every 10th pixel, 4 colours)
  follow color-thief, (c) 2015 Lokesh Dhakar, MIT,
  as adapted by the reference encoder.

### `src/color.rs`: Oklab

- The Oklab matrices and formulas are Bjorn Ottosson's
  (<https://bottosson.github.io/posts/oklab/>).
  He releases the code into the public domain,
  and also offers it under the MIT licence below
  for those who cannot or do not want to use public-domain software.

### `web/examples/`: example photos for the web demo

- Photos from Unsplash by
  [AJ](https://unsplash.com/photos/McsNra2VRQQ),
  [H&CO](https://unsplash.com/photos/3JFVNo4ukKQ),
  and [Tienko Dima](https://unsplash.com/photos/uYoVf9I6ANI),
  copied from the examples in
  <https://leanrada.com/notes/css-only-lqip/>.
- Licence: the Unsplash License (<https://unsplash.com/license>), not MIT.
  They are not covered by this project's licence.

## Consulted, not copied

- **The reference encoder** (`lqip.mjs`, `convert.mjs`, `thief.mjs` in Kalabasa/leanrada.com)
  was read closely and used as a behavioural reference.
  `convert.mjs` carries BSD-2-Clause (c) 2023 Beeno Tung and MIT (c) 2019 Christopher Michael Buck notices.
  No code was copied from it; `color.rs` is written directly from Ottosson's published formulas.
- **libvips** (<https://github.com/libvips/libvips>, LGPL-2.1-or-later):
  the 3x2 downscale in `src/resample.rs` reproduces the algorithms of libvips's
  resize, reduce, shrink, gamma, sharpen and colour-conversion operations,
  and was checked to be byte-exact against it.
  It was written from scratch rather than copied,
  but follows those algorithms and their fixed-point rounding closely,
  because exact agreement required it.
  Files consulted:
  `resize.c`, `reduceh.cpp`, `reducev.cpp`, `reduce.c`, `shrinkh.c`,
  `shrinkv.c`, `templates.h`, `sharpen.c`, `gaussmat.c`, `convsep.c`, `convi.c`,
  `gamma.c`, `LabQ2sRGB.c`, `XYZ2Lab.c`, `Lab2XYZ.c`, `Lab2LabS.c`,
  `LabS2Lab.c`, `sRGB2scRGB.c`, `scRGB2sRGB.c`.
- **sharp** (<https://github.com/lovell/sharp>, Apache-2.0):
  its operation order and default parameters (`pipeline.cc`, `operations.cc`)
  were read to reproduce its behaviour. No code was copied.

## Licence texts

### MIT, for the copyright holders listed above

> Copyright (c) 2008 Nick Rabinowitz
> Copyright (c) 2014 Olivier Lesnicki
> Copyright (c) 2015 Lokesh Dhakar
> Copyright (c) 2020 Bjorn Ottosson
> Copyright (c) leanrada.com
>
> Permission is hereby granted, free of charge, to any person obtaining a copy
> of this software and associated documentation files (the "Software"), to deal
> in the Software without restriction, including without limitation the rights
> to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
> copies of the Software, and to permit persons to whom the Software is
> furnished to do so, subject to the following conditions:
>
> The above copyright notice and this permission notice shall be included in all
> copies or substantial portions of the Software.
>
> THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
> IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
> FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
> AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
> LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
> OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
> SOFTWARE.
