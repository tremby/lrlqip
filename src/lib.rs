//! Encoder for Lean Rada's CSS-only LQIP scheme (https://leanrada.com/notes/css-only-lqip/).
//!
//! The placeholder is one integer, stored as the CSS custom property `--lqip`:
//!
//! ```text
//! value = -2^19 + (c0<<18) + (c1<<16) + (c2<<14) + (c3<<12) + (c4<<10) + (c5<<8)
//!                + (ll<<6) + (aaa<<3) + bbb
//! ```
//!
//! * c0..c5: six 2-bit brightness cells of a 3x2 grid (row-major),
//!   each the cell's Oklab lightness relative to the base color, as `0.5 + dL` in 0..3.
//! * ll (2 bits), aaa, bbb (3 bits each): the base color in Oklab, quantized.
//!   Decoded as L = ll/3*0.6+0.2, a = aaa/8*0.7-0.35, b = (bbb+1)/8*0.7-0.35
//!   (note the asymmetric +1 on b; the encoder and decoder must agree on it).

/// The version of this crate.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

/// The bit layout shared with `lqip-decoder.css`.
/// `tests/css_contract.rs` checks the stylesheet against these constants.
pub mod layout {
	/// The stored integer is the 20-bit packed value minus this offset.
	pub const OFFSET: i32 = 1 << 19;
	/// Bit position of each 2-bit cell (row-major: top row left to right, then bottom row).
	pub const CELL_SHIFTS: [u32; 6] = [18, 16, 14, 12, 10, 8];
	pub const LL_SHIFT: u32 = 6;
	pub const AAA_SHIFT: u32 = 3;
	// Base color decode: L = ll/3*L_SCALE + L_OFFSET, a = aaa/8*AB_SCALE - AB_OFFSET,
	// b = (bbb+1)/8*AB_SCALE - AB_OFFSET
	pub const L_SCALE: f64 = 0.6;
	pub const L_OFFSET: f64 = 0.2;
	pub const AB_SCALE: f64 = 0.7;
	pub const AB_OFFSET: f64 = 0.35;
}

/// Version of the encoding algorithm, stored alongside each cached value.
///
/// Bump this whenever the integer produced for the same pixels could change:
/// a quantization fix, a different sharpen sigma,
/// or a dependency upgrade that changes decoded pixels (such as the Jpeg decoder).
/// Ordinary releases leave it alone so cached values stay valid.
/// If the golden tests need new expectations, that is the prompt to bump it.
pub const ALGORITHM_VERSION: u32 = 2;

mod color;
mod quant;
mod resample;

use color::{Oklab, srgb_to_oklab};
use image::metadata::Orientation;
use image::{DynamicImage, ImageDecoder, ImageReader};
use std::fmt;
use std::io::Cursor;

#[derive(Debug)]
pub enum Error {
	/// The image has pixels that are not fully opaque; the scheme can't express alpha.
	Transparent,
	/// The palette quantizer failed (mirrors a crash in the reference implementation).
	Quantize,
	Decode(image::ImageError),
}

impl fmt::Display for Error {
	fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
		match self {
			Error::Transparent => write!(f, "image has transparent pixels; not supported"),
			Error::Quantize => write!(f, "colour quantisation failed"),
			Error::Decode(e) => write!(f, "cannot decode image: {e}"),
		}
	}
}

impl std::error::Error for Error {}

impl From<image::ImageError> for Error {
	fn from(e: image::ImageError) -> Self {
		Error::Decode(e)
	}
}

/// Intermediate values, for debugging and tuning.
#[derive(Debug, Clone)]
pub struct Details {
	pub dominant: [u8; 3],
	pub ll: u32,
	pub aaa: u32,
	pub bbb: u32,
	/// The 3x2 cell colors (row-major) after the downscale.
	pub cells: [[u8; 3]; 6],
	/// The six 2-bit cell values.
	pub q: [u32; 6],
}

#[derive(Debug, Clone)]
pub struct Encoded {
	pub value: i32,
	/// Whether the image had transparency and was composited onto a background.
	pub composited: bool,
	pub details: Details,
}

fn bits_to_lab(ll: u32, aaa: u32, bbb: u32) -> Oklab {
	Oklab {
		l: ll as f64 / 3.0 * layout::L_SCALE + layout::L_OFFSET,
		a: aaa as f64 / 8.0 * layout::AB_SCALE - layout::AB_OFFSET,
		b: (bbb as f64 + 1.0) / 8.0 * layout::AB_SCALE - layout::AB_OFFSET,
	}
}

fn scale_for_diff(x: f64, chroma: f64) -> f64 {
	x / (1e-6 + chroma.powf(0.5))
}

/// Nearest of the 4*8*8 representable base colors:
/// lightness plus the (chroma-normalized) direction of a/b,
/// with a small penalty on the gray cell.
fn find_oklab_bits(t: Oklab) -> (u32, u32, u32) {
	let tc = t.a.hypot(t.b);
	let (sa, sb) = (scale_for_diff(t.a, tc), scale_for_diff(t.b, tc));
	let (mut best, mut best_d) = ((0, 0, 0), f64::INFINITY);
	for ll in 0..4 {
		for aaa in 0..8 {
			for bbb in 0..8 {
				let c = bits_to_lab(ll, aaa, bbb);
				let gray = if aaa == 4 && bbb == 3 { 0.04 } else { 0.0 };
				let cc = c.a.hypot(c.b);
				let d = gray
					+ (c.l - t.l)
						.hypot(scale_for_diff(c.a, cc) - sa)
						.hypot(scale_for_diff(c.b, cc) - sb);
				// The reference computes Math.hypot of three terms at once;
				// hypot(hypot(x, y), z) is the same value up to rounding.
				if d < best_d {
					best_d = d;
					best = (ll, aaa, bbb);
				}
			}
		}
	}
	best
}

/// Encode already-decoded, fully opaque 8-bit RGB pixels (row-major).
pub fn encode_rgb(rgb: &[[u8; 3]], w: usize, h: usize) -> Result<Encoded, Error> {
	assert_eq!(rgb.len(), w * h);

	// Dominant color: palette[0] of a 4-color MMCQ over every 10th pixel.
	let sampled: Vec<[u8; 3]> = rgb.iter().step_by(10).copied().collect();
	let dominant = quant::first_palette_color(&sampled, 4)
		.map_err(|_| Error::Quantize)?
		.ok_or(Error::Quantize)?;
	let (ll, aaa, bbb) = find_oklab_bits(srgb_to_oklab(dominant));
	let base = bits_to_lab(ll, aaa, bbb);

	let cells = resample::thumb_3x2(rgb, w, h);
	let mut q = [0u32; 6];
	for (i, cell) in cells.iter().enumerate() {
		let v = (0.5 + srgb_to_oklab(*cell).l - base.l).clamp(0.0, 1.0);
		q[i] = (v * 3.0).round() as u32;
	}

	let cells_bits: u32 = q.iter().zip(layout::CELL_SHIFTS).map(|(v, s)| v << s).sum();
	let packed = cells_bits + (ll << layout::LL_SHIFT) + (aaa << layout::AAA_SHIFT) + bbb;
	Ok(Encoded {
		value: packed as i32 - layout::OFFSET,
		composited: false,
		details: Details { dominant, ll, aaa, bbb, cells, q },
	})
}

/// Composite a color channel onto a background channel, in gamma-encoded sRGB as browsers do,
/// rounding to the nearest value.
fn over(c: u8, alpha: u8, bg: u8) -> u8 {
	let (c, alpha, bg) = (u32::from(c), u32::from(alpha), u32::from(bg));
	((c * alpha + bg * (255 - alpha) + 127) / 255) as u8
}

/// Encode a decoded image.
///
/// If any pixel is not fully opaque,
/// the image is composited onto `background` (an sRGB color) if one is given,
/// and otherwise refused with `Error::Transparent`.
pub fn encode_image(img: &DynamicImage, background: Option<[u8; 3]>) -> Result<Encoded, Error> {
	let (w, h) = (img.width() as usize, img.height() as usize);
	// Images that are already 8-bit RGB or RGBA are borrowed rather than copied.
	if !img.color().has_alpha() {
		let converted;
		let rgb = match img.as_rgb8() {
			Some(rgb) => rgb,
			None => {
				converted = img.to_rgb8();
				&converted
			}
		};
		return encode_rgb(rgb.as_raw().as_chunks().0, w, h);
	}
	let (pixels, opaque) = {
		let converted;
		let rgba = match img.as_rgba8() {
			Some(rgba) => rgba,
			None => {
				converted = img.to_rgba8();
				&converted
			}
		};
		let opaque = rgba.pixels().all(|p| p.0[3] == 255);
		let bg = match background {
			_ if opaque => [0; 3],
			Some(bg) => bg,
			None => return Err(Error::Transparent),
		};
		let pixels: Vec<[u8; 3]> = rgba
			.pixels()
			.map(|p| {
				let [r, g, b, a] = p.0;
				[over(r, a, bg[0]), over(g, a, bg[1]), over(b, a, bg[2])]
			})
			.collect();
		(pixels, opaque)
	};
	let mut encoded = encode_rgb(&pixels, w, h)?;
	encoded.composited = !opaque;
	Ok(encoded)
}

/// Convert an image with an embedded color profile to sRGB,
/// which is what the encoding (and CSS colors, for the background) assume.
///
/// The image is returned as it was if the profile can't be read or isn't an RGB one,
/// or if converting to sRGB would change nothing at 8 bits,
/// so that images tagged as sRGB keep exactly the integer they had before profiles were read.
fn to_srgb(img: DynamicImage, icc: &[u8]) -> DynamicImage {
	use moxcms::{ColorProfile, DataColorSpace, Layout, TransformOptions};
	let Ok(profile) = ColorProfile::new_from_slice(icc) else { return img };
	if profile.color_space != DataColorSpace::Rgb || img.color().channel_count() < 3 {
		return img;
	}
	let srgb = ColorProfile::new_srgb();
	let alpha = img.color().has_alpha();
	let layout = if alpha { Layout::Rgba } else { Layout::Rgb };
	let options = TransformOptions::default();
	let Ok(transform) = profile.create_in_place_transform_8bit(layout, &srgb, options) else {
		return img;
	};

	// A color profile of this kind is a curve per channel and then a matrix,
	// so if every pure-channel ramp comes through unchanged, so does everything else.
	let channels = layout.channels();
	let mut ramps = Vec::with_capacity(256 * 3 * channels);
	for v in 0..=255u8 {
		for px in [[v, 0, 0], [0, v, 0], [0, 0, v]] {
			ramps.extend_from_slice(&px);
			if alpha {
				ramps.push(255);
			}
		}
	}
	let mut out = ramps.clone();
	if transform.transform(&mut out).is_err() || out == ramps {
		return img;
	}

	let transform = |buf: &mut [u8]| transform.transform(buf).expect("the buffer is whole pixels");
	if alpha {
		let mut rgba = img.into_rgba8();
		transform(&mut rgba);
		DynamicImage::ImageRgba8(rgba)
	} else {
		let mut rgb = img.into_rgb8();
		transform(&mut rgb);
		DynamicImage::ImageRgb8(rgb)
	}
}

/// Whether the bytes start like a Jpeg XL file, either a bare codestream or a container.
fn is_jxl(bytes: &[u8]) -> bool {
	bytes.starts_with(&[0xff, 0x0a]) || bytes.starts_with(b"\0\0\0\x0cJXL \r\n\x87\n")
}

/// Decode, apply the orientation if `orient` and convert to sRGB.
fn decode(mut decoder: impl ImageDecoder, orient: bool) -> Result<DynamicImage, Error> {
	let orientation = if orient { decoder.orientation()? } else { Orientation::NoTransforms };
	let icc = decoder.icc_profile()?;
	let mut img = DynamicImage::from_decoder(decoder)?;
	img.apply_orientation(orientation);
	Ok(match icc {
		Some(icc) => to_srgb(img, &icc),
		None => img,
	})
}

/// Decode (honoring orientation and any color profile) and encode, as `encode_image` does.
pub fn encode_bytes(bytes: &[u8], background: Option<[u8; 3]>) -> Result<Encoded, Error> {
	let img = if is_jxl(bytes) {
		// jxl-oxide renders with the codestream's orientation applied; the default
		// `orientation()` would apply an Exif box's orientation on top of that.
		decode(jxl_oxide::integration::JxlDecoder::new(Cursor::new(bytes))?, false)?
	} else {
		let reader = ImageReader::new(Cursor::new(bytes))
			.with_guessed_format()
			.map_err(image::ImageError::IoError)?;
		decode(reader.into_decoder()?, true)?
	};
	encode_image(&img, background)
}

/// Parse a hex color such as `fff`, `#fff` or `#1a2b3c`, or `black` or `white`.
pub fn parse_color(s: &str) -> Option<[u8; 3]> {
	if s.eq_ignore_ascii_case("black") {
		return Some([0; 3]);
	}
	if s.eq_ignore_ascii_case("white") {
		return Some([255; 3]);
	}
	let hex = s.strip_prefix('#').unwrap_or(s);
	if !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
		return None;
	}
	let digit = |i: usize| u8::from_str_radix(&hex[i..i + 1], 16).ok();
	match hex.len() {
		3 => Some([digit(0)? * 17, digit(1)? * 17, digit(2)? * 17]),
		6 => Some([0, 2, 4].map(|i| u8::from_str_radix(&hex[i..i + 2], 16).unwrap())),
		_ => None,
	}
}

/// A color as `#rrggbb`.
pub fn color_hex([r, g, b]: [u8; 3]) -> String {
	format!("#{r:02x}{g:02x}{b:02x}")
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn over_rounds_to_nearest_and_keeps_the_extremes() {
		assert_eq!(over(200, 255, 0), 200);
		assert_eq!(over(200, 0, 17), 17);
		assert_eq!(over(255, 128, 0), 128);
		assert_eq!(over(0, 128, 255), 127);
		assert_eq!(over(100, 1, 0), 0); // 0.39
		assert_eq!(over(100, 2, 0), 1); // 0.78
	}

	fn srgb_decode(v: u8) -> f64 {
		let v = v as f64 / 255.0;
		if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
	}

	fn srgb_encode(v: f64) -> f64 {
		let v = v.clamp(0.0, 1.0);
		255.0 * if v <= 0.0031308 { v * 12.92 } else { 1.055 * v.powf(1.0 / 2.4) - 0.055 }
	}

	#[test]
	fn display_p3_is_converted_to_srgb() {
		let icc = moxcms::ColorProfile::new_display_p3().encode().unwrap();
		let p3 = [200, 120, 80];
		// Display P3 has sRGB's transfer curve and white point; only the primaries differ.
		const M: [[f64; 3]; 3] = [
			[1.2249401762805598, -0.22494017628055996, 0.0],
			[-0.04205695470968816, 1.0420569547096882, 0.0],
			[-0.019637554590334432, -0.07863604555063188, 1.0982736001409663],
		];
		let lin = p3.map(srgb_decode);
		let expected =
			M.map(|row| srgb_encode(row[0] * lin[0] + row[1] * lin[1] + row[2] * lin[2]));

		for alpha in [None, Some(100)] {
			let img = match alpha {
				None => DynamicImage::ImageRgb8(image::RgbImage::from_pixel(4, 4, image::Rgb(p3))),
				Some(a) => DynamicImage::ImageRgba8(image::RgbaImage::from_pixel(
					4,
					4,
					image::Rgba([p3[0], p3[1], p3[2], a]),
				)),
			};
			let out = to_srgb(img, &icc).to_rgba8();
			let px = out.get_pixel(1, 1).0;
			for i in 0..3 {
				assert!((px[i] as f64 - expected[i]).abs() <= 1.0, "{px:?} vs {expected:?}");
			}
			assert_eq!(px[3], alpha.unwrap_or(255));
		}
	}

	#[test]
	fn srgb_and_unusable_profiles_change_nothing() {
		let img = DynamicImage::ImageRgb8(image::RgbImage::from_fn(16, 16, |x, y| {
			image::Rgb([(x * 16) as u8, (y * 16) as u8, ((x + y) * 8) as u8])
		}));
		let srgb = moxcms::ColorProfile::new_srgb().encode().unwrap();
		let gray = moxcms::ColorProfile::new_gray_with_gamma(2.2).encode().unwrap();
		for icc in [&srgb[..], &gray[..], b"not a profile"] {
			assert_eq!(to_srgb(img.clone(), icc), img);
		}
	}

	#[test]
	fn colors() {
		for (s, c) in [
			("fff", [255, 255, 255]),
			("#000", [0, 0, 0]),
			("#1a2B3c", [0x1a, 0x2b, 0x3c]),
			("8f0", [0x88, 0xff, 0x00]),
			("white", [255, 255, 255]),
			("Black", [0, 0, 0]),
		] {
			assert_eq!(parse_color(s), Some(c), "{s}");
		}
		for s in ["", "#", "ff", "ffff", "#fffffff", "ggg", "#+12345", "red", "fff "] {
			assert_eq!(parse_color(s), None, "{s}");
		}
		assert_eq!(color_hex([0x1a, 0x2b, 0xff]), "#1a2bff");
	}
}
