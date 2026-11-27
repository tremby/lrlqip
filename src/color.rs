//! Oklab conversion (Björn Ottosson's matrices, MIT), matching the encoder
//! this scheme was published with.

#[derive(Clone, Copy, Debug)]
pub struct Oklab {
    pub l: f64,
    pub a: f64,
    pub b: f64,
}

fn srgb_to_linear(c: u8) -> f64 {
    let x = c as f64 / 255.0;
    if x >= 0.04045 { ((x + 0.055) / 1.055).powf(2.4) } else { x / 12.92 }
}

pub fn srgb_to_oklab(rgb: [u8; 3]) -> Oklab {
    let [r, g, b] = rgb.map(srgb_to_linear);
    let l = (0.4122214708 * r + 0.5363325363 * g + 0.0514459929 * b).cbrt();
    let m = (0.2119034982 * r + 0.6806995451 * g + 0.1073969566 * b).cbrt();
    let s = (0.0883024619 * r + 0.2817188376 * g + 0.6299787005 * b).cbrt();
    Oklab {
        l: l * 0.2104542553 + m * 0.793617785 + s * -0.0040720468,
        a: l * 1.9779984951 + m * -2.428592205 + s * 0.4505937099,
        b: l * 0.0259040371 + m * 0.7827717662 + s * -0.808675766,
    }
}
