//! Golden values from the original encoder (sharp + colour-thief pipeline),
//! on synthetic images generated here (no fixtures needed).
//! The generator must stay byte-identical to the one used to produce the expectations.

use image::{DynamicImage, ImageFormat, Rgb, RgbImage, Rgba, RgbaImage};
use lrlqip::{Error, encode_bytes, encode_image, encode_rgb};
use std::io::Cursor;

fn pix(kind: u32, x: u32, y: u32, w: u32, h: u32) -> [u8; 3] {
	match kind {
		0 => [(x * 255 / (w - 1).max(1)) as u8, (y * 255 / (h - 1).max(1)) as u8, 128],
		1 => {
			let c = ((x / 8) + (y / 8)) % 2;
			[if c == 0 { 20 } else { 220 }, if c == 0 { 200 } else { 40 }, ((x + y) % 256) as u8]
		}
		3 => [
			((x * 3 + y * 2) % 256) as u8,
			((x * y) % 256) as u8,
			(((x * x + y * y) / w) % 256) as u8,
		],
		4 => [40, 120, 200],
		5 => {
			if x < w / 2 {
				[250; 3]
			} else {
				[10; 3]
			}
		}
		6 => [
			(x * 60 / (w - 1).max(1)) as u8,
			(y * 50 / (h - 1).max(1)) as u8,
			(30 + (x + y) % 20) as u8,
		],
		_ => unreachable!(),
	}
}

fn make(kind: u32, w: u32, h: u32, seed: u32) -> Vec<[u8; 3]> {
	let mut st = seed;
	let mut out = Vec::with_capacity((w * h) as usize);
	for y in 0..h {
		for x in 0..w {
			if kind == 2 {
				st = st.wrapping_mul(1664525).wrapping_add(1013904223);
				out.push([(st >> 24) as u8, (st >> 16) as u8, (st >> 8) as u8]);
			} else {
				out.push(pix(kind, x, y, w, h));
			}
		}
	}
	out
}

// (kind, width, height, seed, expected --lqip)
const GOLDEN: &[(u32, u32, u32, u32, i32)] = &[
	(0, 120, 80, 0, -502052),
	(1, 64, 64, 0, -174636),
	(2, 64, 48, 1, 174748),
	(2, 301, 199, 2, 174754),
	(3, 200, 150, 0, 174692),
	(4, 10, 10, 0, -174695),
	(5, 50, 20, 0, 74979),
	(6, 90, 60, 0, -153054),
	(0, 3, 2, 0, 196385),
	(2, 4, 3, 5, 17874),
	(2, 7, 5, 6, 261930),
	(3, 1000, 7, 0, 174699),
	(6, 333, 500, 0, -153046),
	(2, 640, 427, 9, 174754),
	(1, 257, 129, 0, 174771),
	(0, 2048, 3, 0, -147614),
];

#[test]
fn matches_original_encoder_on_synthetic_images() {
	for &(kind, w, h, seed, expected) in GOLDEN {
		let px = make(kind, w, h, seed);
		let got = encode_rgb(&px, w as usize, h as usize).unwrap().value;
		assert_eq!(got, expected, "kind {kind} {w}x{h} seed {seed}");
	}
}

#[test]
fn value_is_within_signed_20_bit_range() {
	for &(kind, w, h, seed, _) in GOLDEN {
		let v = encode_rgb(&make(kind, w, h, seed), w as usize, h as usize).unwrap().value;
		assert!((-(1 << 19)..(1 << 19)).contains(&v), "{v}");
	}
}

fn rgb_image(kind: u32, w: u32, h: u32, seed: u32) -> RgbImage {
	let px = make(kind, w, h, seed);
	RgbImage::from_fn(w, h, |x, y| Rgb(px[(y * w + x) as usize]))
}

#[test]
fn png_and_rgba_png_roundtrip_through_decoder() {
	let img = rgb_image(2, 64, 48, 1);
	let mut png = Vec::new();
	DynamicImage::ImageRgb8(img.clone())
		.write_to(&mut Cursor::new(&mut png), ImageFormat::Png)
		.unwrap();
	let from_png = encode_bytes(&png, None).unwrap().value;
	assert_eq!(from_png, 174748); // same as the golden entry for this image

	// An alpha channel that is fully opaque must encode identically.
	let rgba = RgbaImage::from_fn(64, 48, |x, y| {
		let p = img.get_pixel(x, y).0;
		Rgba([p[0], p[1], p[2], 255])
	});
	let mut png = Vec::new();
	DynamicImage::ImageRgba8(rgba).write_to(&mut Cursor::new(&mut png), ImageFormat::Png).unwrap();
	assert_eq!(encode_bytes(&png, None).unwrap().value, from_png);
}

#[test]
fn jpeg_decodes_and_encodes() {
	let img = DynamicImage::ImageRgb8(rgb_image(0, 120, 80, 0));
	let mut jpg = Vec::new();
	img.write_to(&mut Cursor::new(&mut jpg), ImageFormat::Jpeg).unwrap();
	let v = encode_bytes(&jpg, None).unwrap().value;
	assert!((-(1 << 19)..(1 << 19)).contains(&v));
}

#[test]
fn transparent_pixels_are_refused() {
	let mut rgba = RgbaImage::from_pixel(8, 8, Rgba([10, 20, 30, 255]));
	rgba.put_pixel(3, 3, Rgba([10, 20, 30, 254])); // a single translucent pixel is enough
	assert!(matches!(encode_image(&DynamicImage::ImageRgba8(rgba), None), Err(Error::Transparent)));

	let mut png = Vec::new();
	DynamicImage::ImageRgba8(RgbaImage::from_pixel(4, 4, Rgba([1, 2, 3, 0])))
		.write_to(&mut Cursor::new(&mut png), ImageFormat::Png)
		.unwrap();
	assert!(matches!(encode_bytes(&png, None), Err(Error::Transparent)));
}

#[test]
fn transparent_pixels_are_composited_onto_a_background() {
	let (w, h) = (40u32, 30u32);
	let rgba = RgbaImage::from_fn(w, h, |x, y| {
		Rgba([(x * 6) as u8, (y * 8) as u8, 200, ((x * 7 + y * 13) % 256) as u8])
	});
	let bg = [30, 160, 250];
	// The same compositing worked out in floating point.
	let flat: Vec<[u8; 3]> = rgba
		.pixels()
		.map(|p| {
			let a = p.0[3] as f64 / 255.0;
			[0, 1, 2].map(|i| (p.0[i] as f64 * a + bg[i] as f64 * (1.0 - a)).round() as u8)
		})
		.collect();
	let expected = encode_rgb(&flat, w as usize, h as usize).unwrap().value;
	let got = encode_image(&DynamicImage::ImageRgba8(rgba), Some(bg)).unwrap();
	assert_eq!(got.value, expected);
	assert!(got.composited);
}

#[test]
fn a_background_changes_nothing_for_an_opaque_image() {
	let img = rgb_image(2, 64, 48, 1);
	let rgba = RgbaImage::from_fn(64, 48, |x, y| {
		let p = img.get_pixel(x, y).0;
		Rgba([p[0], p[1], p[2], 255])
	});
	for img in [DynamicImage::ImageRgb8(img), DynamicImage::ImageRgba8(rgba)] {
		let enc = encode_image(&img, Some([255, 0, 0])).unwrap();
		assert_eq!(enc.value, 174748);
		assert!(!enc.composited);
	}
}

/// The image as a PNG or Jpeg with this colour profile embedded.
fn tagged(img: &RgbImage, format: ImageFormat, icc: &[u8]) -> Vec<u8> {
	use image::ImageEncoder;
	let mut out = Vec::new();
	let (w, h) = img.dimensions();
	let rgb = image::ExtendedColorType::Rgb8;
	if format == ImageFormat::Png {
		let mut enc = image::codecs::png::PngEncoder::new(&mut out);
		enc.set_icc_profile(icc.to_vec()).unwrap();
		enc.write_image(img.as_raw(), w, h, rgb).unwrap();
	} else {
		let mut enc = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, 95);
		enc.set_icc_profile(icc.to_vec()).unwrap();
		enc.write_image(img.as_raw(), w, h, rgb).unwrap();
	}
	out
}

#[test]
fn colour_profiles_are_converted_to_srgb() {
	use moxcms::{ColorProfile, Layout, TransformOptions};
	let img = rgb_image(3, 64, 48, 2);
	let p3 = ColorProfile::new_display_p3();
	let icc = p3.encode().unwrap();
	let to_srgb = p3
		.create_transform_8bit(
			Layout::Rgb,
			&ColorProfile::new_srgb(),
			Layout::Rgb,
			TransformOptions::default(),
		)
		.unwrap();
	for format in [ImageFormat::Png, ImageFormat::Jpeg] {
		let bytes = tagged(&img, format, &icc);
		let decoded = image::load_from_memory(&bytes).unwrap().to_rgb8();
		let mut srgb = vec![0; decoded.as_raw().len()];
		to_srgb.transform(decoded.as_raw(), &mut srgb).unwrap();
		let px: Vec<[u8; 3]> = srgb.chunks(3).map(|c| [c[0], c[1], c[2]]).collect();
		let expected = encode_rgb(&px, 64, 48).unwrap().value;
		let untagged = encode_rgb(&decoded.pixels().map(|p| p.0).collect::<Vec<_>>(), 64, 48);
		assert_ne!(expected, untagged.unwrap().value, "{format:?}: the test needs a visible shift");
		assert_eq!(encode_bytes(&bytes, None).unwrap().value, expected, "{format:?}");
	}
}

#[test]
fn an_srgb_profile_changes_nothing() {
	let img = rgb_image(2, 64, 48, 1);
	let icc = moxcms::ColorProfile::new_srgb().encode().unwrap();
	let bytes = tagged(&img, ImageFormat::Png, &icc);
	assert_eq!(encode_bytes(&bytes, None).unwrap().value, 174748);
}

#[test]
fn lossless_webp_decodes_to_the_same_pixels() {
	let img = rgb_image(2, 64, 48, 1);
	let mut webp = Vec::new();
	DynamicImage::ImageRgb8(img).write_to(&mut Cursor::new(&mut webp), ImageFormat::WebP).unwrap();
	assert_eq!(encode_bytes(&webp, None).unwrap().value, 174748);
}

#[test]
fn gif_uses_the_first_frame_and_its_transparency() {
	use image::codecs::gif::GifEncoder;
	use image::{Delay, Frame};
	let gif = |frames: Vec<RgbaImage>| {
		let mut out = Vec::new();
		let frames = frames
			.into_iter()
			.map(|f| Frame::from_parts(f, 0, 0, Delay::from_numer_denom_ms(100, 1)));
		GifEncoder::new(&mut out).encode_frames(frames).unwrap();
		out
	};
	let dark = RgbaImage::from_fn(30, 20, |x, _| Rgba([x as u8 * 2, 10, 10, 255]));
	let light = RgbaImage::from_pixel(30, 20, Rgba([240, 240, 240, 255]));
	let first = encode_bytes(&gif(vec![dark.clone()]), None).unwrap().value;
	assert_eq!(encode_bytes(&gif(vec![dark.clone(), light.clone()]), None).unwrap().value, first);
	assert_ne!(encode_bytes(&gif(vec![light, dark]), None).unwrap().value, first);

	let mut holey = RgbaImage::from_pixel(30, 20, Rgba([200, 30, 30, 255]));
	holey.put_pixel(5, 5, Rgba([0, 0, 0, 0]));
	let holey = gif(vec![holey]);
	assert!(matches!(encode_bytes(&holey, None), Err(Error::Transparent)));
	assert!(encode_bytes(&holey, Some([255; 3])).is_ok());
}

/// A lossless Jpeg XL file of 8-bit RGB or RGBA pixels, optionally with Display P3 primaries.
fn jxl(raw: &[u8], w: usize, h: usize, alpha: bool, p3: bool) -> Vec<u8> {
	use zune_core::bit_depth::BitDepth;
	use zune_core::colorspace::{ColorPrimaries, ColorSpace, SingleColorPrimary};
	use zune_core::options::EncoderOptions;
	let space = if alpha { ColorSpace::RGBA } else { ColorSpace::RGB };
	let options = EncoderOptions::new(w, h, space, BitDepth::Eight);
	let mut enc = zune_jpegxl::JxlSimpleEncoder::new(raw, options);
	if p3 {
		let xy = |x, y| SingleColorPrimary { x, y, z: 1.0 - x - y };
		enc.set_color_primaries(ColorPrimaries {
			red: xy(0.680, 0.320),
			green: xy(0.265, 0.690),
			blue: xy(0.150, 0.060),
			white_point: xy(0.3127, 0.3290),
		});
	}
	let mut out = Vec::new();
	enc.encode(&mut out).unwrap();
	out
}

#[test]
fn jpeg_xl_decodes_to_the_same_pixels() {
	let img = rgb_image(2, 64, 48, 1);
	assert_eq!(encode_bytes(&jxl(img.as_raw(), 64, 48, false, false), None).unwrap().value, 174748);
}

#[test]
fn jpeg_xl_transparency_is_refused_or_composited() {
	let mut rgba = RgbaImage::from_pixel(30, 20, Rgba([200, 30, 30, 255]));
	rgba.put_pixel(5, 5, Rgba([0, 0, 0, 0]));
	let bytes = jxl(rgba.as_raw(), 30, 20, true, false);
	assert!(matches!(encode_bytes(&bytes, None), Err(Error::Transparent)));
	let png = {
		let mut out = Vec::new();
		DynamicImage::ImageRgba8(rgba)
			.write_to(&mut Cursor::new(&mut out), ImageFormat::Png)
			.unwrap();
		out
	};
	let white = Some([255; 3]);
	assert_eq!(
		encode_bytes(&bytes, white).unwrap().value,
		encode_bytes(&png, white).unwrap().value
	);
}

#[test]
fn jpeg_xl_in_display_p3_is_converted_to_srgb() {
	let img = rgb_image(3, 64, 48, 2);
	let p3_jxl = jxl(img.as_raw(), 64, 48, false, true);
	let icc = moxcms::ColorProfile::new_display_p3().encode().unwrap();
	let p3_png = tagged(&img, ImageFormat::Png, &icc);
	let srgb_jxl = jxl(img.as_raw(), 64, 48, false, false);
	let value = encode_bytes(&p3_jxl, None).unwrap().value;
	assert_eq!(value, encode_bytes(&p3_png, None).unwrap().value);
	assert_ne!(value, encode_bytes(&srgb_jxl, None).unwrap().value);
}

#[test]
fn garbage_is_a_decode_error_not_a_panic() {
	assert!(matches!(encode_bytes(b"definitely not an image", None), Err(Error::Decode(_))));
}
