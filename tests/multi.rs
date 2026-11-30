//! Runs over several images, directories and datafiles, through the real binary.
//! Images are generated here; nothing third-party is bundled.

use image::{ImageFormat, Rgb, RgbImage, Rgba, RgbaImage};
use sha2::{Digest, Sha256};
use std::fs;
use std::io::{Cursor, Write};
use std::path::Path;
use std::process::{Command, Output, Stdio};
use tempfile::TempDir;

fn encode(img: impl Into<image::DynamicImage>) -> Vec<u8> {
	let mut out = Vec::new();
	img.into().write_to(&mut Cursor::new(&mut out), ImageFormat::Png).unwrap();
	out
}

/// Different seeds give different images (and, mostly, different integers).
fn png(seed: u32) -> Vec<u8> {
	encode(RgbImage::from_fn(40, 30, |x, y| {
		Rgb([
			((x * (seed + 3) + seed * 40) % 256) as u8,
			((y * (seed + 5) + seed * 17) % 256) as u8,
			((x + y) * (seed + 1) % 256) as u8,
		])
	}))
}

fn transparent_png() -> Vec<u8> {
	encode(RgbaImage::from_fn(8, 8, |x, y| Rgba([x as u8 * 30, y as u8 * 30, 100, 40])))
}

fn lqip_of(bytes: &[u8]) -> i32 {
	lrlqip::encode_bytes(bytes, None).unwrap().value
}

fn sha256(bytes: &[u8]) -> String {
	Sha256::digest(bytes).iter().map(|b| format!("{b:02x}")).collect()
}

struct Site {
	dir: TempDir,
}

impl Site {
	fn new() -> Site {
		Site { dir: tempfile::tempdir().unwrap() }
	}
	fn put(&self, rel: &str, bytes: &[u8]) {
		let p = self.dir.path().join(rel);
		fs::create_dir_all(p.parent().unwrap()).unwrap();
		fs::write(p, bytes).unwrap();
	}
	fn read(&self, rel: &str) -> String {
		fs::read_to_string(self.dir.path().join(rel)).unwrap()
	}
	fn exists(&self, rel: &str) -> bool {
		self.dir.path().join(rel).exists()
	}
	fn run(&self, args: &[&str]) -> Output {
		Command::new(env!("CARGO_BIN_EXE_lrlqip"))
			.args(args)
			.current_dir(self.dir.path())
			.output()
			.unwrap()
	}
	fn run_stdin(&self, args: &[&str], input: &[u8]) -> Output {
		let mut child = Command::new(env!("CARGO_BIN_EXE_lrlqip"))
			.args(args)
			.current_dir(self.dir.path())
			.stdin(Stdio::piped())
			.stdout(Stdio::piped())
			.stderr(Stdio::piped())
			.spawn()
			.unwrap();
		// The binary may exit without reading stdin (on a usage error), which is a broken pipe here.
		let _ = child.stdin.take().unwrap().write_all(input);
		child.wait_with_output().unwrap()
	}
	fn path(&self) -> &Path {
		self.dir.path()
	}
}

fn out(o: &Output) -> String {
	String::from_utf8_lossy(&o.stdout).into_owned()
}
fn err(o: &Output) -> String {
	String::from_utf8_lossy(&o.stderr).into_owned()
}
fn code(o: &Output) -> i32 {
	o.status.code().unwrap()
}

// ---- modes ----

#[test]
fn several_files_without_a_format_is_an_error() {
	let s = Site::new();
	s.put("a.png", &png(1));
	s.put("b.png", &png(2));
	let o = s.run(&["a.png", "b.png"]);
	assert_eq!(code(&o), 1);
	assert_eq!(out(&o), "");
	assert!(err(&o).contains("--format"), "{}", err(&o));
}

#[test]
fn a_directory_without_a_format_is_an_error_even_with_one_image_in_it() {
	let s = Site::new();
	s.put("img/a.png", &png(1));
	let o = s.run(&["img"]);
	assert_eq!(code(&o), 1);
	assert_eq!(out(&o), "");
}

#[test]
fn plain_is_only_for_one_image_file() {
	let s = Site::new();
	s.put("img/a.png", &png(1));
	s.put("b.png", &png(2));
	for args in [
		&["-f", "plain", "img"][..],
		&["-f", "plain", "img/a.png", "b.png"],
		&["-f", "plain", "-d", "x.json", "b.png"],
	] {
		let o = s.run(args);
		assert_eq!(code(&o), 1, "{args:?}");
		assert_eq!(out(&o), "", "{args:?}");
	}
	// but it's fine for one file, and is the default
	let o = s.run(&["-f", "plain", "b.png"]);
	assert_eq!(out(&o), format!("{}\n", lqip_of(&png(2))));
}

#[test]
fn stdin_only_works_alone() {
	let s = Site::new();
	s.put("a.png", &png(1));
	assert_eq!(code(&s.run(&["-", "a.png", "-f", "tsv"])), 1);
	assert_eq!(code(&s.run_stdin(&["-", "-f", "tsv"], &png(1))), 1);
	assert_eq!(code(&s.run_stdin(&["-", "-d", "x.json"], &png(1))), 1);
	assert!(!s.exists("x.json"));
	let o = s.run_stdin(&["-"], &png(1));
	assert_eq!(out(&o), format!("{}\n", lqip_of(&png(1))));
}

#[test]
fn a_single_file_can_be_keyed() {
	let s = Site::new();
	s.put("a.png", &png(1));
	let o = s.run(&["-f", "tsv", "a.png"]);
	assert_eq!(code(&o), 0);
	assert_eq!(out(&o), format!("a.png\t{}\n", lqip_of(&png(1))));
}

// ---- stdout formats ----

#[test]
fn keyed_stdout_in_every_format_is_sorted_and_skips_hidden_and_other_files() {
	let s = Site::new();
	s.put("img/b.png", &png(2));
	s.put("img/sub/a.png", &png(1));
	s.put("img/.hidden.png", &png(3));
	s.put("img/notes.txt", b"hello");
	let (b, a) = (lqip_of(&png(2)), lqip_of(&png(1)));

	let o = s.run(&["-f", "tsv", "img"]);
	assert_eq!(code(&o), 0, "{}", err(&o));
	assert_eq!(out(&o), format!("img/b.png\t{b}\nimg/sub/a.png\t{a}\n"));

	let o = s.run(&["-f", "json", "img"]);
	assert_eq!(out(&o), format!("{{\n  \"img/b.png\": {b},\n  \"img/sub/a.png\": {a}\n}}\n"));

	let o = s.run(&["-f", "yaml", "img"]);
	assert_eq!(out(&o), format!("---\nimg/b.png: {b}\nimg/sub/a.png: {a}\n"));
}

#[test]
fn a_dot_file_named_explicitly_is_processed() {
	let s = Site::new();
	s.put(".hidden.png", &png(1));
	let o = s.run(&["-f", "tsv", ".hidden.png"]);
	assert_eq!(out(&o), format!(".hidden.png\t{}\n", lqip_of(&png(1))));
}

// ---- keys ----

#[test]
fn strip_removes_leading_segments_from_keys() {
	let s = Site::new();
	s.put("public/img/a.png", &png(1));
	s.put("public/fonts/b.png", &png(2));
	let o = s.run(&["--strip", "1", "-f", "tsv", "public/img", "public/fonts"]);
	assert_eq!(code(&o), 0, "{}", err(&o));
	let lines: Vec<_> =
		out(&o).lines().map(|l| l.split('\t').next().unwrap().to_string()).collect();
	assert_eq!(lines, ["fonts/b.png", "img/a.png"]);

	// absolute paths: the root isn't a segment
	let abs = s.path().join("public/img");
	// Strip every segment of the directory (counting neither the root nor a Windows drive).
	let n = abs.components().filter(|c| matches!(c, std::path::Component::Normal(_))).count();
	let o = s.run(&["--strip", &n.to_string(), "-f", "tsv", abs.to_str().unwrap()]);
	assert_eq!(code(&o), 0, "{}", err(&o));
	assert!(out(&o).starts_with("a.png\t"), "{}", out(&o));
}

#[test]
fn prefix_is_added_to_keys_after_strip() {
	let s = Site::new();
	s.put("public/img/a.png", &png(1));
	s.put("public/b.png", &png(2));
	let o = s.run(&["--strip", "1", "--prefix", "/", "-f", "tsv", "public/img", "public/b.png"]);
	assert_eq!(code(&o), 0, "{}", err(&o));
	let text = out(&o);
	let keys: Vec<_> = text.lines().map(|l| l.split('\t').next().unwrap()).collect();
	assert_eq!(keys, ["/b.png", "/img/a.png"]);

	// exactly as given: no separator is added
	let o = s.run(&["--prefix", "x-", "-f", "tsv", "public/b.png"]);
	assert!(out(&o).starts_with("x-public/b.png\t"), "{}", out(&o));
}

#[test]
fn key_problems_abort_with_exit_1_and_no_datafile() {
	let s = Site::new();
	s.put("a.png", &png(1));
	s.put("x/img.png", &png(2));
	s.put("y/img.png", &png(3));
	let cases: &[&[&str]] = &[
		&["--strip", "2", "a.png"],                  // too few segments
		&["--strip", "1", "a.png"],                  // nothing left of the key
		&["../elsewhere/a.png"],                     // a surviving ..
		&["--strip", "1", "x/img.png", "y/img.png"], // two files, one key
	];
	for args in cases {
		let mut full = vec!["-d", "data.json"];
		full.extend_from_slice(args);
		let o = s.run(&full);
		assert_eq!(code(&o), 1, "{args:?}");
		assert!(!s.exists("data.json"), "{args:?}");
	}
}

#[test]
fn the_same_file_given_twice_is_processed_once() {
	let s = Site::new();
	s.put("img/a.png", &png(1));
	// a ".." in the middle of a path is never resolved
	assert_eq!(code(&s.run(&["-f", "tsv", "img", "img/../img"])), 1);
	let o = s.run(&["-f", "tsv", "img", "./img/a.png", "img/a.png"]);
	assert_eq!(code(&o), 0, "{}", err(&o));
	assert_eq!(out(&o), format!("img/a.png\t{}\n", lqip_of(&png(1))));
}

#[test]
fn a_missing_input_is_an_error_that_names_it() {
	let s = Site::new();
	s.put("a.png", &png(1));
	for missing in ["nope.png", "nodir"] {
		let o = s.run(&["-d", "data.json", "a.png", missing]);
		assert_eq!(code(&o), 1);
		assert!(err(&o).contains(missing));
		assert!(!s.exists("data.json"));
	}
}

// ---- datafile ----

#[test]
fn a_datafile_is_created_and_stdout_stays_empty() {
	let s = Site::new();
	let (a, b) = (png(1), png(2));
	s.put("img/a.png", &a);
	s.put("img/b.png", &b);
	let o = s.run(&["-d", "lqip.json", "img"]);
	assert_eq!(code(&o), 0, "{}", err(&o));
	assert_eq!(out(&o), "");
	assert_eq!(
		s.read("lqip.json"),
		format!(
			"{{\n  \"img/a.png\": {{ \"lqip\": {}, \"hash\": \"{}\", \"version\": {} }},\n  \"img/b.png\": {{ \"lqip\": {}, \"hash\": \"{}\", \"version\": {} }}\n}}\n",
			lqip_of(&a),
			sha256(&a),
			lrlqip::ALGORITHM_VERSION,
			lqip_of(&b),
			sha256(&b),
			lrlqip::ALGORITHM_VERSION
		)
	);
}

#[test]
fn datafile_and_stdout_format_can_both_be_asked_for() {
	let s = Site::new();
	s.put("a.png", &png(1));
	let o = s.run(&["-d", "lqip.tsv", "-f", "json", "a.png"]);
	assert_eq!(code(&o), 0, "{}", err(&o));
	assert!(out(&o).contains("\"a.png\""));
	assert!(s.exists("lqip.tsv"));
}

#[test]
fn every_datafile_format_works_and_a_second_run_changes_nothing() {
	let s = Site::new();
	s.put("img/yes.png", &png(1));
	s.put("img/123.png", &png(2));
	s.put("img/a b.png", &png(3));
	for name in ["d.json", "d.yaml", "d.yml", "d.tsv"] {
		let o = s.run(&["-d", name, "img"]);
		assert_eq!(code(&o), 0, "{name}: {}", err(&o));
		let first = s.read(name);
		let o = s.run(&["-d", name, "-f", "tsv", "img"]);
		assert_eq!(code(&o), 0, "{name}: {}", err(&o));
		assert_eq!(s.read(name), first, "{name}");
		assert_eq!(out(&o).lines().count(), 3, "{name}");
	}
}

#[test]
fn the_datafile_format_can_be_given_explicitly() {
	let s = Site::new();
	s.put("a.png", &png(1));
	assert_eq!(code(&s.run(&["-d", "lqip.dat", "a.png"])), 1);
	assert!(!s.exists("lqip.dat"));
	assert_eq!(code(&s.run(&["-d", "lqip.dat", "--datafile-format", "tsv", "a.png"])), 0);
	assert!(s.read("lqip.dat").starts_with("a.png\t"));
	for bad in ["lqip.csv", "lqip.toml"] {
		assert_eq!(code(&s.run(&["-d", bad, "a.png"])), 1, "{bad}");
	}
}

// ---- freshness ----

/// Replace the lqip of the entry for `key` in a TSV datafile,
/// to tell later whether it was recomputed.
fn poison(s: &Site, file: &str, key: &str) {
	let text = s.read(file);
	let new: String = text
		.lines()
		.map(|l| {
			let mut c: Vec<&str> = l.split('\t').collect();
			if c[0] == key {
				c[1] = "999";
			}
			c.join("\t") + "\n"
		})
		.collect();
	fs::write(s.path().join(file), new).unwrap();
}

fn lqip_in(s: &Site, file: &str, key: &str) -> String {
	s.read(file)
		.lines()
		.find_map(|l| {
			let c: Vec<&str> = l.split('\t').collect();
			(c[0] == key).then(|| c[1].to_string())
		})
		.unwrap()
}

#[test]
fn fresh_entries_are_reused_and_changed_or_outdated_or_forced_ones_are_recomputed() {
	let s = Site::new();
	s.put("a.png", &png(1));
	s.put("b.png", &png(2));
	s.put("c.png", &png(3));
	s.put("d.png", &png(4));
	let real = |n| lqip_of(&png(n)).to_string();
	assert_eq!(code(&s.run(&["-d", "d.tsv", "."])), 0);
	for k in ["a.png", "b.png", "c.png", "d.png"] {
		poison(&s, "d.tsv", k);
	}

	// Outdate c by version, and change b's image.
	let text = s.read("d.tsv");
	let text: String = text
		.lines()
		.map(|l| {
			let mut c: Vec<String> = l.split('\t').map(String::from).collect();
			if c[0] == "c.png" {
				c[3] = "0".into();
			}
			c.join("\t") + "\n"
		})
		.collect();
	fs::write(s.path().join("d.tsv"), text).unwrap();
	s.put("b.png", &png(7));

	let o = s.run(&["-d", "d.tsv", "."]);
	assert_eq!(code(&o), 0, "{}", err(&o));
	assert_eq!(lqip_in(&s, "d.tsv", "a.png"), "999", "unchanged: reused");
	assert_eq!(
		lqip_in(&s, "d.tsv", "b.png"),
		lqip_of(&png(7)).to_string(),
		"changed image: recomputed"
	);
	assert_eq!(lqip_in(&s, "d.tsv", "c.png"), real(3), "old version: recomputed");
	assert_eq!(lqip_in(&s, "d.tsv", "d.png"), "999", "unchanged: reused");
	// and the version is now current
	assert!(
		s.read("d.tsv").lines().all(|l| l.ends_with(&format!("\t{}", lrlqip::ALGORITHM_VERSION)))
	);

	let o = s.run(&["-d", "d.tsv", "--force", "."]);
	assert_eq!(code(&o), 0);
	assert_eq!(lqip_in(&s, "d.tsv", "a.png"), real(1), "--force recomputes everything");
	assert_eq!(lqip_in(&s, "d.tsv", "d.png"), real(4));
}

#[test]
fn stdout_includes_reused_entries() {
	let s = Site::new();
	s.put("a.png", &png(1));
	assert_eq!(code(&s.run(&["-d", "d.tsv", "a.png"])), 0);
	poison(&s, "d.tsv", "a.png");
	let o = s.run(&["-d", "d.tsv", "-f", "tsv", "a.png"]);
	assert_eq!(out(&o), "a.png\t999\n");
}

#[test]
fn entries_outside_the_run_are_left_alone() {
	let s = Site::new();
	s.put("a.png", &png(1));
	s.put("b.png", &png(2));
	assert_eq!(code(&s.run(&["-d", "d.json", "a.png", "b.png"])), 0);
	let before = s.read("d.json");
	// a run on a subset, and an entry for a file that no longer exists
	fs::remove_file(s.path().join("b.png")).unwrap();
	assert_eq!(code(&s.run(&["-d", "d.json", "a.png"])), 0);
	assert_eq!(s.read("d.json"), before);
}

#[test]
fn an_unchanged_datafile_is_not_rewritten() {
	let s = Site::new();
	s.put("a.png", &png(1));
	assert_eq!(code(&s.run(&["-d", "d.yaml", "a.png"])), 0);
	// a hand edit that the tool would otherwise reformat away
	let hand = format!("# my notes\n{}", s.read("d.yaml"));
	fs::write(s.path().join("d.yaml"), &hand).unwrap();
	assert_eq!(code(&s.run(&["-d", "d.yaml", "a.png"])), 0);
	assert_eq!(s.read("d.yaml"), hand);
}

// ---- transparency and failures ----

#[test]
fn transparent_images_are_skipped_without_failing_the_run() {
	let s = Site::new();
	s.put("img/ok.png", &png(1));
	s.put("img/logo.png", &transparent_png());
	let o = s.run(&["-d", "d.tsv", "-f", "tsv", "img"]);
	assert_eq!(code(&o), 0, "{}", err(&o));
	assert_eq!(out(&o), format!("img/ok.png\t{}\n", lqip_of(&png(1))));
	assert!(s.read("d.tsv").starts_with("img/ok.png\t"));
	assert!(!s.read("d.tsv").contains("logo"));
}

#[test]
fn an_entry_for_an_image_that_became_transparent_is_removed_and_reported() {
	let s = Site::new();
	s.put("a.png", &png(1));
	s.put("b.png", &png(2));
	assert_eq!(code(&s.run(&["-d", "d.tsv", "."])), 0);
	s.put("b.png", &transparent_png());
	let o = s.run(&["-d", "d.tsv", "."]);
	assert_eq!(code(&o), 0, "{}", err(&o));
	assert!(!s.read("d.tsv").contains("b.png"));
	assert!(s.read("d.tsv").contains("a.png"));
	assert!(err(&o).contains("b.png") && err(&o).contains("removed"), "{}", err(&o));
}

#[test]
fn with_a_background_transparent_images_get_entries_that_record_it() {
	let s = Site::new();
	s.put("a.png", &png(1));
	s.put("b.png", &transparent_png());
	let o = s.run(&["-d", "d.tsv", "-b", "abc", "."]);
	assert_eq!(code(&o), 0, "{}", err(&o));
	assert_eq!(err(&o), "lrlqip: 2 computed, 0 skipped, 0 transparent, 0 failed\n");
	let d = s.read("d.tsv");
	let lines: Vec<&str> = d.lines().collect();
	assert_eq!(lines[0].split('\t').count(), 4, "an opaque image records no background");
	let tail = format!("\t{}\t#aabbcc", lrlqip::ALGORITHM_VERSION);
	assert!(lines[1].starts_with("b.png\t") && lines[1].ends_with(&tail), "{d}");

	// The same background again reuses both entries.
	let o = s.run(&["-d", "d.tsv", "-b", "#aabbcc", "."]);
	assert!(err(&o).contains("0 computed, 2 skipped"), "{}", err(&o));

	// Another background recomputes only the transparent image.
	let o = s.run(&["-d", "d.tsv", "-b", "000", "."]);
	assert!(err(&o).contains("1 computed, 1 skipped"), "{}", err(&o));
	let d2 = s.read("d.tsv");
	assert_eq!(d2.lines().next(), Some(lines[0]));
	assert!(d2.lines().nth(1).unwrap().ends_with("\t#000000"), "{d2}");
	assert_ne!(d2.lines().nth(1), Some(lines[1]));

	// No background: the transparent image's entry is removed as usual.
	let o = s.run(&["-d", "d.tsv", "."]);
	assert!(err(&o).contains("1 skipped, 1 transparent (1 entry removed)"), "{}", err(&o));
	assert_eq!(s.read("d.tsv"), format!("{}\n", lines[0]));
}

#[test]
fn a_failed_image_keeps_its_old_entry_and_the_rest_are_still_written() {
	let s = Site::new();
	s.put("a.png", &png(1));
	s.put("b.png", &png(2));
	assert_eq!(code(&s.run(&["-d", "d.tsv", "."])), 0);
	let old_b: String =
		s.read("d.tsv").lines().find(|l| l.starts_with("b.png")).unwrap().to_string();

	s.put("a.png", &png(5));
	s.put("b.png", b"this is not an image");
	s.put("c.png", &png(3));
	let o = s.run(&["-d", "d.tsv", "-f", "tsv", "."]);
	assert_eq!(code(&o), 1);
	assert!(err(&o).contains("b.png"), "{}", err(&o));
	let data = s.read("d.tsv");
	assert!(data.contains(&old_b), "old entry kept");
	assert!(data.contains(&format!("a.png\t{}\t", lqip_of(&png(5)))), "a updated");
	assert!(data.contains(&format!("c.png\t{}\t", lqip_of(&png(3)))), "c added");
	// a failed image isn't printed
	assert_eq!(out(&o), format!("a.png\t{}\nc.png\t{}\n", lqip_of(&png(5)), lqip_of(&png(3))));
}

#[test]
fn a_malformed_datafile_aborts_and_is_left_untouched() {
	let s = Site::new();
	s.put("a.png", &png(1));
	for (name, junk) in [("d.json", "{ nope"), ("d.yaml", "a: 1\n"), ("d.tsv", "a.png\tx\n")] {
		s.put(name, junk.as_bytes());
		let o = s.run(&["-d", name, "-f", "tsv", "a.png"]);
		assert_eq!(code(&o), 1, "{name}");
		assert_eq!(out(&o), "", "{name}");
		assert!(err(&o).contains(name), "{name}: {}", err(&o));
		assert_eq!(s.read(name), junk, "{name}");
	}
}

// Windows doesn't allow a tab in a file name.
#[cfg(unix)]
#[test]
fn tabs_and_newlines_in_keys_are_refused_for_tsv_only() {
	let s = Site::new();
	s.put("a\tb.png", &png(1));
	let o = s.run(&["-d", "d.tsv", "a\tb.png"]);
	assert_eq!(code(&o), 1);
	assert!(!s.exists("d.tsv"));
	let o = s.run(&["-f", "tsv", "a\tb.png"]);
	assert_eq!(code(&o), 1);
	let o = s.run(&["-d", "d.json", "a\tb.png"]);
	assert_eq!(code(&o), 0, "{}", err(&o));
}

// ---- parallelism ----

#[test]
fn output_does_not_depend_on_the_number_of_jobs() {
	let s = Site::new();
	for i in 0..14u32 {
		s.put(&format!("img/{}/p{i:02}.png", i % 3), &png(i));
	}
	s.put("img/bad.png", b"junk");
	s.put("img/clear.png", &transparent_png());
	let one = s.run(&["-j", "1", "-d", "one.json", "-f", "tsv", "img"]);
	let many = s.run(&["-j", "8", "-d", "many.json", "-f", "tsv", "img"]);
	assert_eq!(code(&one), 1);
	assert_eq!((code(&many), out(&many), err(&many)), (code(&one), out(&one), err(&one)));
	assert_eq!(s.read("one.json"), s.read("many.json"));
	assert_eq!(out(&one).lines().count(), 14);
	assert_eq!(code(&s.run(&["-j", "0", "-f", "tsv", "img"])), 1);
}

// ---- --clean ----

const FAKE_HASH: &str = "0000000000000000000000000000000000000000000000000000000000000000";

/// A TSV datafile whose entries are all for images that might not exist.
fn seed_datafile(s: &Site, keys: &[&str]) {
	let mut text = String::new();
	for k in keys {
		text.push_str(&format!("{k}\t5\t{FAKE_HASH}\t{}\n", lrlqip::ALGORITHM_VERSION));
	}
	s.put("lqip.tsv", text.as_bytes());
}

fn keys_in(s: &Site, file: &str) -> Vec<String> {
	s.read(file).lines().map(|l| l.split('\t').next().unwrap().to_string()).collect()
}

#[test]
fn clean_removes_missing_images_beneath_the_given_directories_only() {
	let s = Site::new();
	s.put("public/img/a.png", &png(1));
	seed_datafile(&s, &["img/old.png", "img/sub/older.png", "img2/other.png", "fonts/b.png"]);

	// without --clean nothing is removed
	assert_eq!(code(&s.run(&["--strip", "1", "-d", "lqip.tsv", "public/img"])), 0);
	assert_eq!(keys_in(&s, "lqip.tsv").len(), 5);

	let o = s.run(&["--strip", "1", "--clean", "-d", "lqip.tsv", "public/img"]);
	assert_eq!(code(&o), 0, "{}", err(&o));
	assert_eq!(keys_in(&s, "lqip.tsv"), ["fonts/b.png", "img/a.png", "img2/other.png"]);
	assert!(
		err(&o).contains("img/old.png") && err(&o).contains("img/sub/older.png"),
		"{}",
		err(&o)
	);
	assert!(!err(&o).contains("fonts/b.png"));
	assert!(err(&o).contains("2 entries cleaned"), "{}", err(&o));
}

#[test]
fn clean_with_an_empty_prefix_covers_the_whole_datafile() {
	let s = Site::new();
	s.put("img/a.png", &png(1));
	seed_datafile(&s, &["gone.png", "fonts/b.png"]);
	// --strip 1 consumes "img", so its keys have no prefix
	let o = s.run(&["--strip", "1", "--clean", "-d", "lqip.tsv", "img"]);
	assert_eq!(code(&o), 0, "{}", err(&o));
	assert_eq!(keys_in(&s, "lqip.tsv"), ["a.png"]);
}

#[test]
fn clean_with_a_prefix_covers_only_keys_with_it() {
	let s = Site::new();
	s.put("public/img/a.png", &png(1));
	let prefix = "https://cdn.example/";
	seed_datafile(
		&s,
		&["https://cdn.example/img/old.png", "img/old.png", "https://other/img/x.png"],
	);
	let o = s.run(&["--strip", "1", "--prefix", prefix, "--clean", "-d", "lqip.tsv", "public/img"]);
	assert_eq!(code(&o), 0, "{}", err(&o));
	let expected = ["https://cdn.example/img/a.png", "https://other/img/x.png", "img/old.png"];
	assert_eq!(keys_in(&s, "lqip.tsv"), expected);

	// Strip consuming the directory leaves just the prefix as its scope.
	s.put("img/b.png", &png(2));
	seed_datafile(&s, &["/gone.png", "gone.png"]);
	let o = s.run(&["--strip", "1", "--prefix", "/", "--clean", "-d", "lqip.tsv", "img"]);
	assert_eq!(code(&o), 0, "{}", err(&o));
	assert_eq!(keys_in(&s, "lqip.tsv"), ["/b.png", "gone.png"]);
}

#[test]
fn clean_given_only_a_file_removes_nothing_else() {
	let s = Site::new();
	s.put("a.png", &png(1));
	seed_datafile(&s, &["gone.png"]);
	assert_eq!(code(&s.run(&["--clean", "-d", "lqip.tsv", "a.png"])), 0);
	assert_eq!(keys_in(&s, "lqip.tsv"), ["a.png", "gone.png"]);
}

#[test]
fn clean_in_an_empty_directory_removes_its_entries() {
	let s = Site::new();
	fs::create_dir(s.path().join("img")).unwrap();
	seed_datafile(&s, &["img/old.png", "other/keep.png"]);
	assert_eq!(code(&s.run(&["--clean", "-d", "lqip.tsv", "img"])), 0);
	assert_eq!(keys_in(&s, "lqip.tsv"), ["other/keep.png"]);
}

#[test]
fn clean_never_removes_the_entry_of_an_image_that_failed() {
	let s = Site::new();
	s.put("img/bad.png", b"junk");
	seed_datafile(&s, &["img/bad.png"]);
	let o = s.run(&["--clean", "-d", "lqip.tsv", "img"]);
	assert_eq!(code(&o), 1);
	assert_eq!(keys_in(&s, "lqip.tsv"), ["img/bad.png"]);
}

#[test]
fn clean_with_a_missing_directory_aborts_and_leaves_the_datafile_alone() {
	let s = Site::new();
	seed_datafile(&s, &["img/old.png"]);
	let before = s.read("lqip.tsv");
	let o = s.run(&["--clean", "-d", "lqip.tsv", "img"]);
	assert_eq!(code(&o), 1);
	assert_eq!(s.read("lqip.tsv"), before);
}

#[test]
fn clean_needs_a_datafile() {
	let s = Site::new();
	s.put("a.png", &png(1));
	let o = s.run(&["--clean", "-f", "tsv", "a.png"]);
	assert_eq!(code(&o), 1);
	assert_eq!(out(&o), "");
}

// ---- stats, --quiet and --verbose ----

#[test]
fn the_stats_line_counts_what_happened() {
	let s = Site::new();
	s.put("img/a.png", &png(1));
	s.put("img/b.png", &png(2));
	s.put("img/clear.png", &transparent_png());
	s.put("img/bad.png", b"junk");

	let o = s.run(&["-d", "lqip.tsv", "img"]);
	assert_eq!(code(&o), 1);
	let lines: Vec<String> = err(&o).lines().map(String::from).collect();
	assert_eq!(lines.last().unwrap(), "lrlqip: 2 computed, 0 skipped, 1 transparent, 1 failed");

	s.put("img/b.png", &png(9));
	let o = s.run(&["-d", "lqip.tsv", "img"]);
	assert_eq!(
		err(&o).lines().last().unwrap(),
		"lrlqip: 1 computed, 1 skipped, 1 transparent, 1 failed"
	);
}

#[test]
fn the_stats_line_mentions_removed_and_cleaned_entries() {
	let s = Site::new();
	s.put("img/a.png", &png(1));
	s.put("img/b.png", &png(2));
	assert_eq!(code(&s.run(&["-d", "lqip.tsv", "img"])), 0);
	s.put("img/b.png", &transparent_png());
	fs::remove_file(s.path().join("img/a.png")).unwrap();
	s.put("img/c.png", &png(3));
	let o = s.run(&["-d", "lqip.tsv", "--clean", "img"]);
	assert_eq!(code(&o), 0);
	assert_eq!(
		err(&o).lines().last().unwrap(),
		"lrlqip: 1 computed, 0 skipped, 1 transparent (1 entry removed), 0 failed, 1 entry cleaned"
	);
}

#[test]
fn stats_go_to_stderr_and_never_to_stdout() {
	let s = Site::new();
	s.put("a.png", &png(1));
	let o = s.run(&["-f", "tsv", "a.png"]);
	assert_eq!(out(&o), format!("a.png\t{}\n", lqip_of(&png(1))));
	assert!(err(&o).contains("1 computed"));
}

#[test]
fn the_single_image_mode_prints_no_stats() {
	let s = Site::new();
	s.put("a.png", &png(1));
	assert_eq!(err(&s.run(&["a.png"])), "");
}

#[test]
fn quiet_silences_everything_but_failures() {
	let s = Site::new();
	s.put("img/a.png", &png(1));
	s.put("img/b.png", &png(2));
	assert_eq!(code(&s.run(&["-d", "lqip.tsv", "img"])), 0);
	s.put("img/b.png", &transparent_png());
	seed_datafile_extra(&s);
	let o = s.run(&["-q", "--clean", "-d", "lqip.tsv", "img"]);
	assert_eq!(code(&o), 0);
	assert_eq!(err(&o), "");
	// the work was still done
	assert_eq!(keys_in(&s, "lqip.tsv"), ["img/a.png"]);

	s.put("img/bad.png", b"junk");
	let o = s.run(&["-q", "-d", "lqip.tsv", "img"]);
	assert_eq!(code(&o), 1);
	assert!(err(&o).contains("bad.png"));
	assert_eq!(err(&o).lines().count(), 1, "{}", err(&o));
}

/// Add an entry for an image that doesn't exist, for --clean to find.
fn seed_datafile_extra(s: &Site) {
	let mut text = s.read("lqip.tsv");
	text.push_str(&format!("img/gone.png\t5\t{FAKE_HASH}\t1\n"));
	fs::write(s.path().join("lqip.tsv"), text).unwrap();
}

#[test]
fn verbose_names_every_image_and_what_happened() {
	let s = Site::new();
	s.put("img/a.png", &png(1));
	s.put("img/clear.png", &transparent_png());
	let o = s.run(&["-v", "-d", "lqip.tsv", "img"]);
	assert_eq!(code(&o), 0);
	assert!(err(&o).contains("img/a.png: computed"), "{}", err(&o));
	assert!(err(&o).contains("img/clear.png: transparent"), "{}", err(&o));
	let o = s.run(&["-v", "-d", "lqip.tsv", "img"]);
	assert!(err(&o).contains("img/a.png: up to date"), "{}", err(&o));
}

#[test]
fn transparent_images_are_only_named_when_verbose() {
	let s = Site::new();
	s.put("img/clear.png", &transparent_png());
	let o = s.run(&["-d", "lqip.tsv", "img"]);
	assert!(!err(&o).contains("clear.png"), "{}", err(&o));
	assert!(err(&o).contains("1 transparent"));
}

#[test]
fn quiet_and_verbose_conflict() {
	let s = Site::new();
	s.put("a.png", &png(1));
	let o = s.run(&["-q", "-v", "-f", "tsv", "a.png"]);
	assert_eq!(code(&o), 1);
	assert_eq!(out(&o), "");
}

#[test]
fn without_clean_the_summary_counts_the_entries_clean_would_remove() {
	let s = Site::new();
	s.put("public/img/a.png", &png(1));
	seed_datafile(&s, &["img/old.png", "img/older.png", "img2/other.png", "fonts/b.png"]);
	let before = s.read("lqip.tsv");

	let args = ["--strip", "1", "-d", "lqip.tsv", "public/img"];
	let o = s.run(&args);
	assert_eq!(code(&o), 0, "{}", err(&o));
	// only the two beneath img/ count; the others are outside this run's inputs
	assert_eq!(
		err(&o).lines().last().unwrap(),
		"lrlqip: 1 computed, 0 skipped, 0 transparent, 0 failed, 2 entries would be cleaned with --clean"
	);
	// nothing was removed
	assert!(s.read("lqip.tsv").contains("img/old.png"));
	assert!(before.lines().all(|l| s.read("lqip.tsv").contains(l)));
	// not named unless verbose
	assert!(!err(&o).contains("older.png"));

	let o = s.run(&[&["-v"][..], &args].concat());
	assert!(err(&o).contains("img/older.png: image not found"), "{}", err(&o));

	let o = s.run(&[&["-q"][..], &args].concat());
	assert_eq!(err(&o), "");
}

#[test]
fn nothing_stale_means_nothing_extra_in_the_summary() {
	let s = Site::new();
	s.put("a.png", &png(1));
	let o = s.run(&["-d", "lqip.tsv", "."]);
	assert!(!err(&o).contains("clean"), "{}", err(&o));
}
