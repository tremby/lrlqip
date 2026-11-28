//! Datafile keys: the path of an image as the web application will know it.
//!
//! A key is made from the path given on the command line (plus, for a directory,
//! whatever is found beneath it) by normalising it, dropping the root or drive,
//! removing `--strip N` leading segments and joining the rest with `/`.
//! Keys are always relative, and never contain `.` or `..` segments.
//! Only the key is rewritten; reading files and checking their state uses the real path.

use std::fmt;
use std::path::Path;

#[derive(Debug, PartialEq, Eq)]
pub enum KeyError {
	NotUtf8,
	/// The path has fewer segments than the strip count.
	TooFewSegments {
		have: usize,
		strip: usize,
	},
	/// A `..` that can't be resolved away.
  /// `..` is only tolerated at the very start of a path,
  /// and only if the strip count removes it.
	ParentDir,
	/// Everything was stripped, so a file would have no key.
	EmptyKey,
}

impl fmt::Display for KeyError {
	fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
		match self {
			KeyError::NotUtf8 => write!(f, "path is not valid UTF-8"),
			KeyError::TooFewSegments { have, strip } => {
				write!(f, "path has {have} segment(s) but --strip {strip} was given")
			}
			KeyError::ParentDir => {
				write!(f, "path has a \"..\" segment that --strip does not remove")
			}
			KeyError::EmptyKey => write!(f, "--strip removes the whole path"),
		}
	}
}

impl std::error::Error for KeyError {}

/// Split a path into normal segments:
/// root or drive dropped, `.` and empty segments (doubled separators) dropped.
/// `..` is kept. `windows` also accepts `\` as a separator
/// and understands drive letters and the `\\?\` prefix;
/// it's a parameter so that Windows paths can be tested everywhere.
pub fn split_segments(path: &str, windows: bool) -> Vec<&str> {
	let mut rest = path;
	if windows {
		for verbatim in [r"\\?\", "//?/", r"\\.\", "//./"] {
			if let Some(r) = rest.strip_prefix(verbatim) {
				rest = r;
				break;
			}
		}
		let b = rest.as_bytes();
		if b.len() >= 2 && b[0].is_ascii_alphabetic() && b[1] == b':' {
			rest = &rest[2..];
		}
	}
	rest.split(|c| c == '/' || (windows && c == '\\'))
		.filter(|s| !s.is_empty() && *s != ".")
		.collect()
}

/// The segments of a path, as owned strings.
pub fn path_segments(path: &Path) -> Result<Vec<String>, KeyError> {
	let s = path.to_str().ok_or(KeyError::NotUtf8)?;
	Ok(split_segments(s, cfg!(windows)).into_iter().map(String::from).collect())
}

/// Remove `strip` leading segments and check what is left.
fn stripped<S: AsRef<str>>(segments: &[S], strip: usize) -> Result<&[S], KeyError> {
	if segments.len() < strip {
		return Err(KeyError::TooFewSegments { have: segments.len(), strip });
	}
	// A `..` after a real segment can't be resolved without touching the file system,
	// and we don't try. Leading `..`s are fine as long as the strip removes them.
	let mut seen_normal = false;
	for s in segments {
		if s.as_ref() == ".." {
			if seen_normal {
				return Err(KeyError::ParentDir);
			}
		} else {
			seen_normal = true;
		}
	}
	let rest = &segments[strip..];
	if rest.iter().any(|s| s.as_ref() == "..") {
		return Err(KeyError::ParentDir);
	}
	Ok(rest)
}

/// The key of a file.
pub fn file_key<S: AsRef<str>>(segments: &[S], strip: usize) -> Result<String, KeyError> {
	let rest = stripped(segments, strip)?;
	if rest.is_empty() {
		return Err(KeyError::EmptyKey);
	}
	Ok(join(rest))
}

/// The key prefix that a directory input produces.
/// It's empty when `--strip` consumes the whole path,
/// and then every key in a datafile is in the directory's scope.
pub fn dir_prefix<S: AsRef<str>>(segments: &[S], strip: usize) -> Result<String, KeyError> {
	Ok(join(stripped(segments, strip)?))
}

/// Whether a key is beneath a directory's key prefix.
/// An empty prefix covers every key.
pub fn in_prefix(key: &str, prefix: &str) -> bool {
	prefix.is_empty() || key.strip_prefix(prefix).is_some_and(|rest| rest.starts_with('/'))
}

fn join<S: AsRef<str>>(segments: &[S]) -> String {
	segments.iter().map(|s| s.as_ref()).collect::<Vec<_>>().join("/")
}

#[cfg(test)]
mod tests {
	use super::*;

	fn file(path: &str, strip: usize) -> Result<String, KeyError> {
		file_key(&split_segments(path, false), strip)
	}

	#[test]
	fn normalises_dots_and_doubled_separators() {
		assert_eq!(file("./img//a.jpg", 0).unwrap(), "img/a.jpg");
		assert_eq!(file("img/./sub/a.jpg", 0).unwrap(), "img/sub/a.jpg");
		assert_eq!(file("img/a.jpg/", 0).unwrap(), "img/a.jpg");
	}

	#[test]
	fn strips_leading_segments() {
		assert_eq!(file("public/img/a.jpg", 1).unwrap(), "img/a.jpg");
		assert_eq!(file("public/img/a.jpg", 2).unwrap(), "a.jpg");
		// `.` doesn't count as a segment
		assert_eq!(file("./public/img/a.jpg", 1).unwrap(), "img/a.jpg");
	}

	#[test]
	fn the_root_is_dropped_and_not_counted() {
		assert_eq!(file("/home/me/site/img/a.jpg", 3).unwrap(), "img/a.jpg");
		assert_eq!(file("/a.jpg", 0).unwrap(), "a.jpg");
	}

	#[test]
	fn absolute_and_relative_inputs_can_give_the_same_key() {
		assert_eq!(file("/srv/site/img/a.jpg", 2).unwrap(), file("site/img/a.jpg", 1).unwrap());
	}

	#[test]
	fn too_few_segments_is_an_error() {
		assert_eq!(file("a.jpg", 2), Err(KeyError::TooFewSegments { have: 1, strip: 2 }));
		assert_eq!(file("img/a.jpg", 3), Err(KeyError::TooFewSegments { have: 2, strip: 3 }));
	}

	#[test]
	fn stripping_the_whole_file_path_leaves_no_key() {
		assert_eq!(file("img/a.jpg", 2), Err(KeyError::EmptyKey));
	}

	#[test]
	fn leading_parent_dirs_are_fine_if_stripped() {
		assert_eq!(file("../img/a.jpg", 1).unwrap(), "img/a.jpg");
		assert_eq!(file("../../img/a.jpg", 2).unwrap(), "img/a.jpg");
	}

	#[test]
	fn surviving_parent_dirs_are_errors() {
		assert_eq!(file("../img/a.jpg", 0), Err(KeyError::ParentDir));
		assert_eq!(file("../../img/a.jpg", 1), Err(KeyError::ParentDir));
	}

	#[test]
	fn parent_dirs_in_the_middle_are_always_errors() {
		assert_eq!(file("a/../b/c.jpg", 0), Err(KeyError::ParentDir));
		// even when the strip would remove them
		assert_eq!(file("a/../b/c.jpg", 2), Err(KeyError::ParentDir));
	}

	#[test]
	fn windows_paths() {
		let k = |p: &str, n| file_key(&split_segments(p, true), n);
		assert_eq!(k(r"C:\site\img\a.jpg", 1).unwrap(), "img/a.jpg");
		assert_eq!(k(r"c:/site/img/a.jpg", 1).unwrap(), "img/a.jpg");
		assert_eq!(k(r"\\?\C:\site\img\a.jpg", 1).unwrap(), "img/a.jpg");
		assert_eq!(k(r"img\sub\a.jpg", 0).unwrap(), "img/sub/a.jpg");
		assert_eq!(k(r".\img\\a.jpg", 0).unwrap(), "img/a.jpg");
		assert_eq!(k(r"..\img\a.jpg", 1).unwrap(), "img/a.jpg");
	}

	#[test]
	fn backslash_is_an_ordinary_character_off_windows() {
		assert_eq!(file(r"img/a\b.jpg", 0).unwrap(), r"img/a\b.jpg");
	}

	#[test]
	fn directory_prefixes() {
		let p = |path: &str, n| dir_prefix(&split_segments(path, false), n);
		assert_eq!(p("public/img/", 1).unwrap(), "img");
		assert_eq!(p("public/img", 2).unwrap(), "");
		assert_eq!(p(".", 0).unwrap(), "");
		assert_eq!(p("img", 2), Err(KeyError::TooFewSegments { have: 1, strip: 2 }));
		assert_eq!(p("../img", 0), Err(KeyError::ParentDir));
	}

	#[test]
	fn prefix_membership_respects_segment_boundaries() {
		assert!(in_prefix("img/a.png", "img"));
		assert!(in_prefix("img/sub/a.png", "img"));
		assert!(!in_prefix("img2/a.png", "img"));
		assert!(!in_prefix("img", "img"));
		assert!(!in_prefix("fonts/b.png", "img"));
		assert!(in_prefix("anything/at/all.png", ""));
		assert!(in_prefix("a.png", ""));
	}

	#[cfg(unix)]
	#[test]
	fn non_utf8_paths_are_errors() {
		use std::ffi::OsStr;
		use std::os::unix::ffi::OsStrExt;
		let p = Path::new(OsStr::from_bytes(b"img/\xff.jpg"));
		assert_eq!(path_segments(p), Err(KeyError::NotUtf8));
	}
}
