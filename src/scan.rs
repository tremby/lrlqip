//! Finding images in a directory tree.
//!
//! The scan is recursive and sorted, follows symlinks,
//! and skips names that start with a dot.
//! Only files with the extensions in `EXTENSIONS` are picked up.

use std::collections::BTreeSet;
use std::ffi::OsStr;
use std::io;
use std::path::{Path, PathBuf};

/// Extensions of the supported image formats.
pub const EXTENSIONS: [&str; 6] = ["jpg", "jpeg", "png", "webp", "gif", "jxl"];

/// Whether a path has an extension of a supported image format (case-insensitive).
pub fn is_supported_image(path: &Path) -> bool {
	path.extension()
		.and_then(OsStr::to_str)
		.is_some_and(|e| EXTENSIONS.iter().any(|s| e.eq_ignore_ascii_case(s)))
}

fn is_hidden(name: &OsStr) -> bool {
	name.as_encoded_bytes().first() == Some(&b'.')
}

#[derive(Debug, Default)]
pub struct Scan {
	/// Images found, as `dir` joined with their path beneath it, in sorted order.
	pub files: Vec<PathBuf>,
	/// Things skipped that the user may want to hear about.
	pub warnings: Vec<String>,
}

/// Scan a directory for images. Failing to read a directory is an error.
/// A symlink that points back at one of its own parents is skipped with a warning,
/// as is a symlink to nowhere.
pub fn scan_dir(dir: &Path) -> io::Result<Scan> {
	let mut scan = Scan::default();
	let mut ancestors = Vec::new();
	walk(dir, &mut ancestors, &mut scan)?;
	Ok(scan)
}

/// `ancestors` holds the canonical paths of the directories being walked,
/// outermost first.
/// Only a directory that is its own ancestor is a cycle.
/// The same directory reached by two different routes is walked twice,
/// so each route gets its own keys.
fn walk(dir: &Path, ancestors: &mut Vec<PathBuf>, scan: &mut Scan) -> io::Result<()> {
	let canonical = dir.canonicalize()?;
	if ancestors.contains(&canonical) {
		scan.warnings.push(format!("{}: symlink loop, skipped", dir.display()));
		return Ok(());
	}
	ancestors.push(canonical);

	let names: BTreeSet<_> =
		std::fs::read_dir(dir)?.map(|e| e.map(|e| e.file_name())).collect::<io::Result<_>>()?;
	for name in names {
		if is_hidden(&name) {
			continue;
		}
		let path = dir.join(&name);
		// `metadata` follows symlinks
		let meta = match std::fs::metadata(&path) {
			Ok(m) => m,
			Err(e) if e.kind() == io::ErrorKind::NotFound => {
				scan.warnings.push(format!("{}: broken symlink, skipped", path.display()));
				continue;
			}
			Err(e) => return Err(e),
		};
		if meta.is_dir() {
			walk(&path, ancestors, scan)?;
		} else if meta.is_file() && is_supported_image(&path) {
			scan.files.push(path);
		}
	}

	ancestors.pop();
	Ok(())
}

#[cfg(test)]
mod tests {
	use super::*;
	use std::fs;

	fn touch(root: &Path, rel: &str) {
		let p = root.join(rel);
		fs::create_dir_all(p.parent().unwrap()).unwrap();
		fs::write(p, b"x").unwrap();
	}

	fn rels(root: &Path, scan: &Scan) -> Vec<String> {
		scan.files
			.iter()
			.map(|p| p.strip_prefix(root).unwrap().to_str().unwrap().replace('\\', "/"))
			.collect()
	}

	#[test]
	fn extensions_are_case_insensitive() {
		for ok in [
			"a.jpg",
			"a.JPG",
			"a.jpeg",
			"a.JpEg",
			"a.png",
			"a.PNG",
			"x/y.z.png",
			"a.webp",
			"a.GIF",
			"a.jxl",
		] {
			assert!(is_supported_image(Path::new(ok)), "{ok}");
		}
		for no in ["a", "a.bmp", "a.avif", "a.png.txt", "png", ".png", "a.jpg~"] {
			assert!(!is_supported_image(Path::new(no)), "{no}");
		}
	}

	#[test]
	fn finds_images_recursively_in_sorted_order() {
		let d = tempfile::tempdir().unwrap();
		for f in
			["b.png", "a.jpg", "sub/z.jpeg", "sub/deep/c.PNG", "notes.txt", "sub/a.bmp", "A.png"]
		{
			touch(d.path(), f);
		}
		let scan = scan_dir(d.path()).unwrap();
		assert_eq!(
			rels(d.path(), &scan),
			["A.png", "a.jpg", "b.png", "sub/deep/c.PNG", "sub/z.jpeg"]
		);
		assert!(scan.warnings.is_empty());
	}

	#[test]
	fn skips_hidden_files_and_directories() {
		let d = tempfile::tempdir().unwrap();
		for f in [".hidden.png", ".git/x.png", "a/.cache/y.png", "a/ok.png", "a/.z.jpg"] {
			touch(d.path(), f);
		}
		let scan = scan_dir(d.path()).unwrap();
		assert_eq!(rels(d.path(), &scan), ["a/ok.png"]);
	}

	#[test]
	fn the_root_itself_may_be_hidden_or_dot() {
		let d = tempfile::tempdir().unwrap();
		touch(d.path(), ".site/a.png");
		let scan = scan_dir(&d.path().join(".site")).unwrap();
		assert_eq!(scan.files.len(), 1);
	}

	#[test]
	fn an_empty_directory_is_an_empty_scan() {
		let d = tempfile::tempdir().unwrap();
		assert!(scan_dir(d.path()).unwrap().files.is_empty());
	}

	#[test]
	fn a_missing_directory_is_an_error() {
		let d = tempfile::tempdir().unwrap();
		assert!(scan_dir(&d.path().join("nope")).is_err());
	}

	#[cfg(unix)]
	mod symlinks {
		use super::*;
		use std::os::unix::fs::symlink;

		#[test]
		fn follows_symlinks_to_files_and_directories() {
			let d = tempfile::tempdir().unwrap();
			touch(d.path(), "real/a.png");
			touch(d.path(), "elsewhere/b.png");
			symlink(d.path().join("elsewhere"), d.path().join("real/link")).unwrap();
			symlink(d.path().join("elsewhere/b.png"), d.path().join("real/c.png")).unwrap();
			let scan = scan_dir(&d.path().join("real")).unwrap();
			assert_eq!(rels(&d.path().join("real"), &scan), ["a.png", "c.png", "link/b.png"]);
		}

		#[test]
		fn a_loop_is_skipped_with_a_warning() {
			let d = tempfile::tempdir().unwrap();
			touch(d.path(), "a/x.png");
			symlink(d.path().join("a"), d.path().join("a/loop")).unwrap();
			let scan = scan_dir(d.path()).unwrap();
			assert_eq!(rels(d.path(), &scan), ["a/x.png"]);
			assert_eq!(scan.warnings.len(), 1);
			assert!(scan.warnings[0].contains("loop"));
		}

		#[test]
		fn the_same_directory_by_two_routes_is_walked_twice() {
			let d = tempfile::tempdir().unwrap();
			touch(d.path(), "shared/x.png");
			fs::create_dir(d.path().join("site")).unwrap();
			symlink(d.path().join("shared"), d.path().join("site/one")).unwrap();
			symlink(d.path().join("shared"), d.path().join("site/two")).unwrap();
			let scan = scan_dir(&d.path().join("site")).unwrap();
			assert_eq!(rels(&d.path().join("site"), &scan), ["one/x.png", "two/x.png"]);
			assert!(scan.warnings.is_empty());
		}

		#[test]
		fn a_broken_symlink_is_skipped_with_a_warning() {
			let d = tempfile::tempdir().unwrap();
			touch(d.path(), "a.png");
			symlink(d.path().join("gone.png"), d.path().join("b.png")).unwrap();
			let scan = scan_dir(d.path()).unwrap();
			assert_eq!(rels(d.path(), &scan), ["a.png"]);
			assert_eq!(scan.warnings.len(), 1);
		}
	}
}
