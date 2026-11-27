//! The 3x2 downscale, reproducing what `sharp` (libvips) does for
//! `.gamma(2).resize(3, 2, { fit: "fill" }).sharpen({ sigma: 0.5 })`.
//!
//! The 6 output pixels decide 2-bit buckets, so only fine detail is at stake,
//! but the lanczos support overlaps the whole 3x2 image, so the kernel shape
//! and edge handling really do matter. Everything here follows the libvips
//! sources (resize/reduce/shrink/sharpen/gamma) step by step, including their
//! fixed-point rounding. sharp's order of operations is:
//!   gamma(1/2 -> squares) -> resize -> sharpen -> gamma(2 -> square root)

pub type Px = [u8; 3];
pub const OUT_W: usize = 3;
pub const OUT_H: usize = 2;

// ---------------------------------------------------------------- gamma ----

/// libvips `gamma`: out = 255 * (in/255)^(1/exponent), computed in f32 and
/// truncated (libvips float->uchar casts truncate). Verified against sharp.
fn gamma_lut(exponent: f64) -> [u8; 256] {
    let scale = 255f64.powf(1.0 / exponent) / 255.0;
    let mut lut = [0u8; 256];
    for (i, o) in lut.iter_mut().enumerate() {
        let t = (i as f64).powf(1.0 / exponent) as f32;
        *o = ((t as f64 * (1.0 / scale)) as f32) as u8; // `as u8` saturates + truncates
    }
    lut
}

// --------------------------------------------------------------- shrink ----

/// vips_shrinkh/v with `ceil`: edge-extend to a multiple of `k`, then average
/// each block with libvips' multiply-shift (not round-to-nearest).
fn shrink(line: &[Px], k: usize) -> Vec<Px> {
    let out_n = line.len().div_ceil(k);
    let multiplier = ((1u64 << 32) / (256 * k as u64)) as u64;
    let amend = (k / 2) as u64;
    let mut out = Vec::with_capacity(out_n);
    for o in 0..out_n {
        let mut sum = [0u64; 3];
        for j in 0..k {
            let p = line[(o * k + j).min(line.len() - 1)];
            for c in 0..3 {
                sum[c] += p[c] as u64;
            }
        }
        out.push([0, 1, 2].map(|c| (((sum[c] + amend) * multiplier) >> 24) as u8));
    }
    out
}

// --------------------------------------------------------------- reduce ----

fn sinc(x: f64) -> f64 {
    if x == 0.0 { 1.0 } else { let x = x * std::f64::consts::PI; x.sin() / x }
}

fn lanczos3(x: f64) -> f64 {
    if (-3.0..=3.0).contains(&x) { sinc(x) * sinc(x / 3.0) } else { 0.0 }
}

/// vips_reduce_make_mask, then truncated to 12-bit fixed point like libvips.
fn mask(n: usize, shrink: f64, x: f64) -> Vec<i32> {
    let half = x + n as f64 / 2.0 - 1.0;
    let scale = 1.0 / shrink;
    let mut c: Vec<f64> = (0..n).map(|i| lanczos3((i as f64 - half) * scale)).collect();
    let sum: f64 = c.iter().sum();
    c.iter_mut().for_each(|v| *v /= sum);
    c.iter().map(|v| (*v * 4096.0) as i16 as i32).collect()
}

/// One axis of vips_resize: integer box shrink (reducing gap 2), then a
/// lanczos3 reduce by the residual factor, with edge replication.
fn reduce_line(line: &[Px], out_n: usize) -> Vec<Px> {
    let in_n = line.len();
    if in_n == out_n {
        return line.to_vec();
    }
    if in_n < out_n {
        // Upscaling is not what this tool is for; replicate nearest pixels.
        return (0..out_n).map(|o| line[(o * 2 + 1) * in_n / (out_n * 2)]).collect();
    }
    let scale = 1.0 / (in_n as f64 / out_n as f64);
    let hshrink = 1.0 / scale;
    let mut extra = out_n as f64 * hshrink - in_n as f64;
    let mut resid = hshrink;
    let int_shrink = ((in_n as f64 / out_n as f64 / 2.0).floor() as usize).max(1);
    let mut data = line.to_vec();
    if int_shrink > 1 {
        data = shrink(&data, int_shrink);
        resid /= int_shrink as f64;
        extra /= int_shrink as f64;
    }
    if resid == 1.0 {
        return data;
    }
    let n = 2 * (3.0 * resid).round_ties_even() as usize + 1;
    let offset = (1.0 + extra) / 2.0 - 1.0;
    let pad_left = (n as f64 / 2.0).ceil() as i64 - 1;
    let masks: Vec<Vec<i32>> = (0..=64).map(|t| mask(n, resid, t as f64 / 64.0)).collect();

    let mut out = Vec::with_capacity(out_n);
    let mut x = 0.5 * resid - 0.5 - offset;
    for _ in 0..out_n {
        let ix = x as i64; // C `(int)` truncates toward zero
        let six = ((x * 128.0) as i32) & 127;
        let m = &masks[((six + 1) >> 1) as usize];
        let mut px = [0u8; 3];
        for c in 0..3 {
            let mut sum = 0i32;
            for (i, w) in m.iter().enumerate() {
                let src = (ix + i as i64 - pad_left).clamp(0, data.len() as i64 - 1) as usize;
                sum += w * data[src][c] as i32;
            }
            px[c] = ((sum + 2048) >> 12).clamp(0, 255) as u8;
        }
        out.push(px);
        x += resid;
    }
    out
}

fn resize(rgb: &[Px], w: usize, h: usize) -> [Px; OUT_W * OUT_H] {
    // vertical first (full width), then horizontal, as vips_resize does
    let mut cols: Vec<Vec<Px>> = Vec::with_capacity(w);
    for x in 0..w {
        let col: Vec<Px> = (0..h).map(|y| rgb[y * w + x]).collect();
        cols.push(reduce_line(&col, OUT_H));
    }
    let mut out = [[0u8; 3]; OUT_W * OUT_H];
    for y in 0..OUT_H {
        let row: Vec<Px> = (0..w).map(|x| cols[x][y]).collect();
        for (x, p) in reduce_line(&row, OUT_W).into_iter().enumerate() {
            out[y * OUT_W + x] = p;
        }
    }
    out
}

// -------------------------------------------------------------- sharpen ----
// libvips sharpen: sRGB -> LabS, unsharp-mask the L channel only with a
// 3-tap integer gaussian, a clamped piecewise-linear response, back to sRGB.

const D65: [f64; 3] = [95.0470, 100.0, 108.8827];
const CBRT_N: usize = 100_000;

/// libvips' lookup tables (colour/LabQ2sRGB.c, colour/XYZ2Lab.c).
struct Tables {
    v2y: [f32; 256],     // 8-bit sRGB -> linear
    y2v: [i32; 257],     // 8-bit linear -> sRGB, integer entries, +1 for interpolation
    cbrt: Vec<f32>,      // cube root, linear below 0.008856
}

fn tables() -> &'static Tables {
    static T: std::sync::OnceLock<Tables> = std::sync::OnceLock::new();
    T.get_or_init(|| {
        let mut v2y = [0f32; 256];
        let mut y2v = [0i32; 257];
        for i in 0..256 {
            let f = i as f32 / 255.0;
            let v = if f as f64 <= 0.0031308 { 12.92f32 * f } else { (1.0f32 + 0.055f32) * f.powf(1.0f32 / 2.4f32) - 0.055f32 };
            y2v[i] = (255.0f32 * v).round_ties_even() as i32;
            v2y[i] = if f as f64 <= 0.04045 { f / 12.92f32 } else { ((f + 0.055f32) / (1.0f32 + 0.055f32)).powf(2.4f32) };
        }
        y2v[256] = y2v[255];
        let cbrt = (0..CBRT_N)
            .map(|i| {
                let y = (i as f64 / CBRT_N as f64) as f32;
                if (y as f64) < 0.008856 { 7.787f32 * y + (16.0f32 / 116.0f32) } else { y.cbrt() }
            })
            .collect();
        Tables { v2y, y2v, cbrt }
    })
}

fn vips_cbrt(n: f32) -> f32 {
    if !(0.0..=1.0).contains(&n) {
        return n.cbrt();
    }
    let t = &tables().cbrt;
    let v = n * CBRT_N as f32;
    let i = (v as i32).clamp(0, CBRT_N as i32 - 2) as usize;
    let f = v - i as f32;
    t[i] + f * (t[i + 1] - t[i])
}

/// sRGB (8-bit) -> LabS, via scRGB and XYZ, as libvips does it.
fn to_labs(p: Px) -> [i32; 3] {
    let t = tables();
    let lin = p.map(|c| (t.v2y[c as usize] as f64 * D65[1]) as f32); // scRGB -> XYZ input scale
    let (r, g, b) = (lin[0], lin[1], lin[2]);
    let x = 0.4124f32 * r + 0.3576f32 * g + 0.1805f32 * b;
    let y = 0.2126f32 * r + 0.7152f32 * g + 0.0722f32 * b;
    let z = 0.0193f32 * r + 0.1192f32 * g + 0.9505f32 * b;
    let cbx = vips_cbrt((x as f64 / D65[0]) as f32);
    let cby = vips_cbrt((y as f64 / D65[1]) as f32);
    let cbz = vips_cbrt((z as f64 / D65[2]) as f32);
    let (l, a, b) = (116.0f32 * cby - 16.0f32, 500.0f32 * (cbx - cby), 200.0f32 * (cby - cbz));
    // Lab -> LabS: clip, then truncate
    [
        (l as f64 * (32767.0 / 100.0)).clamp(0.0, 32767.0) as i32,
        (a as f64 * (32768.0 / 128.0)).clamp(-32768.0, 32767.0) as i32,
        (b as f64 * (32768.0 / 128.0)).clamp(-32768.0, 32767.0) as i32,
    ]
}

/// LabS -> sRGB (8-bit), as libvips does it (integer LUT with interpolation).
fn from_labs(v: [i32; 3]) -> Px {
    let t = tables();
    let l = (v[0] as f64 / (32767.0 / 100.0)) as f32;
    let a = (v[1] as f64 / (32768.0 / 128.0)) as f32;
    let b = (v[2] as f64 / (32768.0 / 128.0)) as f32;

    // Lab -> XYZ (doubles inside, floats out)
    let (l64, a64, b64) = (l as f64, a as f64, b as f64);
    let (y, cby) = if l64 < 8.0 {
        let y = ((l64 * D65[1]) / 903.3) as f32;
        (y, 7.787 * (y as f64 / D65[1]) + 16.0 / 116.0)
    } else {
        let cby = (l64 + 16.0) / 116.0;
        ((D65[1] * cby * cby * cby) as f32, cby)
    };
    let inv = |tmp: f64, white: f64| -> f32 {
        (if tmp < 0.2069 { white * (tmp - 0.13793) / 7.787 } else { white * tmp * tmp * tmp }) as f32
    };
    let x = inv(a64 / 500.0 + cby, D65[0]);
    let z = inv(cby - b64 / 200.0, D65[2]);

    // XYZ -> scRGB (6-decimal inverse matrix, as in libvips)
    let (x, y, z) = ((x as f64 / D65[1]) as f32, (y as f64 / D65[1]) as f32, (z as f64 / D65[1]) as f32);
    let lin = [
        3.240625f32 * x + -1.537208f32 * y + -0.498629f32 * z,
        -0.968931f32 * x + 1.875756f32 * y + 0.041518f32 * z,
        0.055710f32 * x + -0.204021f32 * y + 1.056996f32 * z,
    ];
    // scRGB -> sRGB: interpolate the integer LUT, then round to even
    lin.map(|c| {
        if c.is_nan() {
            return 0;
        }
        let yf = (c * 255.0f32).clamp(0.0, 255.0);
        let yi = yf as usize;
        let (lo, hi) = (t.y2v[yi] as f32, t.y2v[yi + 1] as f32);
        (lo + (hi - lo) * (yf - yi as f32)).round_ties_even() as u8
    })
}

/// sharp's defaults: m1 (flat) 1.0, m2 (jagged) 2.0, x1 2.0, y2 10.0, y3 20.0
fn sharpen_lut(diff: i32) -> i32 {
    let (m1, m2, x1, y2, y3) = (1.0, 2.0, 2.0, 10.0, 20.0);
    let v = ((diff + 32768) as f64 - 32767.0) / 327.67;
    let y = if v < -x1 { (v + x1) * m2 + -x1 * m1 } else if v < x1 { v * m1 } else { (v - x1) * m2 + x1 * m1 };
    ((y.clamp(-y3, y2)) * 327.67).round_ties_even() as i32
}

fn sharpen(img: &[Px; OUT_W * OUT_H]) -> [Px; OUT_W * OUT_H] {
    let lab: Vec<[i32; 3]> = img.iter().map(|p| to_labs(*p)).collect();
    // gaussmat(sigma 0.5, min_ampl 0.1, integer) = [3, 20, 3], scale 26, edge-extended
    const M: [i32; 3] = [3, 20, 3];
    let conv = |get: &dyn Fn(usize, usize) -> i32, set: &mut [i32], horizontal: bool| {
        for y in 0..OUT_H {
            for x in 0..OUT_W {
                let mut sum = 0;
                for (k, w) in M.iter().enumerate() {
                    let d = k as i64 - 1;
                    let (sx, sy) = if horizontal {
                        ((x as i64 + d).clamp(0, OUT_W as i64 - 1) as usize, y)
                    } else {
                        (x, (y as i64 + d).clamp(0, OUT_H as i64 - 1) as usize)
                    };
                    sum += w * get(sx, sy);
                }
                set[y * OUT_W + x] = (sum + 13) / 26;
            }
        }
    };
    let l: Vec<i32> = lab.iter().map(|v| v[0]).collect();
    let mut tmp = vec![0; l.len()];
    conv(&|x, y| l[y * OUT_W + x], &mut tmp, true);
    let mut blur = vec![0; l.len()];
    conv(&|x, y| tmp[y * OUT_W + x], &mut blur, false);

    let mut out = [[0u8; 3]; OUT_W * OUT_H];
    for i in 0..out.len() {
        let nl = (l[i] + sharpen_lut(l[i] - blur[i])).clamp(0, 32767);
        out[i] = from_labs([nl, lab[i][1], lab[i][2]]);
    }
    out
}

// ------------------------------------------------------------- pipeline ----

/// 8-bit RGB (row-major, `w * h` pixels) -> the 6 cells, row-major.
pub fn thumb_3x2(rgb: &[Px], w: usize, h: usize) -> [Px; OUT_W * OUT_H] {
    let (pre, post) = (gamma_lut(0.5), gamma_lut(2.0));
    let darkened: Vec<Px> = rgb.iter().map(|p| p.map(|c| pre[c as usize])).collect();
    let small = sharpen(&resize(&darkened, w, h));
    small.map(|p| p.map(|c| post[c as usize]))
}
