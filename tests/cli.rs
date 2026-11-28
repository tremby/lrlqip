//! The command line as a user sees it: arguments in, stdout, stderr and exit status out.
//! Images are generated here; nothing third-party is bundled.

use image::{ImageFormat, Rgb, RgbImage, Rgba, RgbaImage};
use std::io::{Cursor, Write};
use std::process::{Command, Output, Stdio};

fn lrlqip() -> Command {
	Command::new(env!("CARGO_BIN_EXE_lrlqip"))
}

fn gradient_png() -> Vec<u8> {
	let img = RgbImage::from_fn(64, 48, |x, y| Rgb([(x * 4) as u8, (y * 5) as u8, 128]));
	let mut out = Vec::new();
	img.write_to(&mut Cursor::new(&mut out), ImageFormat::Png).unwrap();
	out
}

fn rgba_png(alpha: u8) -> Vec<u8> {
	let img = RgbaImage::from_fn(16, 16, |x, y| Rgba([(x * 8) as u8, (y * 8) as u8, 90, alpha]));
	let mut out = Vec::new();
	img.write_to(&mut Cursor::new(&mut out), ImageFormat::Png).unwrap();
	out
}

fn run_stdin(args: &[&str], input: &[u8]) -> Output {
	let mut child = lrlqip()
		.args(args)
		.stdin(Stdio::piped())
		.stdout(Stdio::piped())
		.stderr(Stdio::piped())
		.spawn()
		.unwrap();
	// the binary might exit without reading all of stdin
	let _ = child.stdin.take().unwrap().write_all(input);
	child.wait_with_output().unwrap()
}

fn text(bytes: &[u8]) -> String {
	String::from_utf8_lossy(bytes).into_owned()
}

#[test]
fn single_file_prints_the_bare_integer() {
	let dir = tempfile::tempdir().unwrap();
	let png = gradient_png();
	let path = dir.path().join("a.png");
	std::fs::write(&path, &png).unwrap();

	let out = lrlqip().arg(&path).output().unwrap();
	assert_eq!(out.status.code(), Some(0));
	let expected = lrlqip::encode_bytes(&png).unwrap().value;
	assert_eq!(text(&out.stdout), format!("{expected}\n"));
	assert_eq!(text(&out.stderr), "");
}

#[test]
fn stdin_is_read_with_a_dash() {
	let png = gradient_png();
	let out = run_stdin(&["-"], &png);
	assert_eq!(out.status.code(), Some(0));
	let expected = lrlqip::encode_bytes(&png).unwrap().value;
	assert_eq!(text(&out.stdout), format!("{expected}\n"));
}

#[test]
fn fully_opaque_alpha_channel_is_fine() {
	let out = run_stdin(&["-"], &rgba_png(255));
	assert_eq!(out.status.code(), Some(0));
	assert!(!out.stdout.is_empty());
}

#[test]
fn transparent_image_exits_2_with_nothing_on_stdout() {
	let out = run_stdin(&["-"], &rgba_png(10));
	assert_eq!(out.status.code(), Some(2));
	assert_eq!(text(&out.stdout), "");
	assert!(text(&out.stderr).contains("transparen"));
}

#[test]
fn missing_file_exits_1_and_names_the_file() {
	let out = lrlqip().arg("no-such-file.png").output().unwrap();
	assert_eq!(out.status.code(), Some(1));
	assert_eq!(text(&out.stdout), "");
	assert!(text(&out.stderr).contains("no-such-file.png"));
}

#[test]
fn undecodable_file_exits_1() {
	let out = run_stdin(&["-"], b"this is not an image");
	assert_eq!(out.status.code(), Some(1));
	assert_eq!(text(&out.stdout), "");
}

#[test]
fn help_goes_to_stdout_and_exits_0() {
	let out = lrlqip().arg("--help").output().unwrap();
	assert_eq!(out.status.code(), Some(0));
	assert!(text(&out.stdout).contains("Usage: lrlqip"));
}

#[test]
fn usage_errors_exit_1_not_2() {
	// Status 2 means "transparent", so a usage error must not use it.
	let none = lrlqip().output().unwrap();
	assert_eq!(none.status.code(), Some(1));
	assert_eq!(text(&none.stdout), "");
	assert!(text(&none.stderr).contains("Usage: lrlqip"));

	let unknown = lrlqip().arg("--nonsense").output().unwrap();
	assert_eq!(unknown.status.code(), Some(1));
}
