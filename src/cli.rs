use crate::datafile::Format;
use clap::{Parser, ValueEnum};
use std::num::NonZeroUsize;
use std::path::PathBuf;

/// How to print results to stdout.
#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum OutFormat {
	/// Just the integer; for exactly one image file
	Plain,
	Tsv,
	Json,
	Yaml,
}

impl OutFormat {
	/// The keyed format to print, or `None` for plain.
	pub fn keyed(self) -> Option<Format> {
		match self {
			OutFormat::Plain => None,
			OutFormat::Tsv => Some(Format::Tsv),
			OutFormat::Json => Some(Format::Json),
			OutFormat::Yaml => Some(Format::Yaml),
		}
	}
}

/// Print the --lqip integer for images.
///
/// With one image file and no options, the output is just the integer.
/// With several images or a directory, results are keyed by path:
/// choose a stdout format with --format,
/// or keep them in a datafile with --datafile, or both.
#[derive(Parser)]
#[command(
	name = "lrlqip",
	version,
	after_help = "\
Images with alpha channels are accepted as long as every pixel is at full
opacity, unless --background is given. Without it, a transparent image has no
entry in the output or the datafile. With a single image it exits with code 2
and prints nothing; in a multi-image run it is skipped, and any entry it had in
the datafile is removed.

A datafile maps each key to { lqip, hash, version }, plus background for an
image that was composited onto one. An entry is reused if the SHA-256 of the
image, the encoder's algorithm version and any background are unchanged. Keys
are paths with --strip leading segments removed and forward slashes, with
--prefix added to the start. Entries for images that were not part of the run
are left alone, even with --clean, which only removes entries beneath the
directories given as inputs whose images are no longer there.

Progress and problems go to stderr, never stdout. Failures are always shown.

Exit status: 0 on success, 1 if anything failed (other than transparency)."
)]
pub struct Cli {
	/// Image files or directories (searched recursively for Jpeg, PNG, WebP, Gif and Jpeg XL files,
	/// skipping names that start with a dot), or "-" to read one image from stdin
	#[arg(value_name = "INPUT", required = true)]
	pub inputs: Vec<PathBuf>,

	/// Composite images with transparency onto this colour instead of refusing them.
	/// A hex colour such as fff or 1a2b3c (the # is optional), or black or white
	#[arg(short, long, value_name = "COLOUR", value_parser = parse_background)]
	pub background: Option<[u8; 3]>,

	/// Read this file if it exists and write it when done; Json, Yaml or TSV by extension
	#[arg(short, long, value_name = "PATH")]
	pub datafile: Option<PathBuf>,

	/// Datafile format, overriding the extension
	#[arg(long, value_name = "FORMAT", value_enum)]
	pub datafile_format: Option<Format>,

	/// Print results to stdout in this format. With --datafile nothing is printed without it
	#[arg(short, long, value_name = "FORMAT", value_enum)]
	pub format: Option<OutFormat>,

	/// Remove this many leading path segments from keys
	#[arg(long, value_name = "N", default_value_t = 0)]
	pub strip: usize,

	/// Add this to the start of every key, after --strip, exactly as given
	/// (so include any trailing slash)
	#[arg(long, value_name = "STRING", default_value = "", hide_default_value = true)]
	pub prefix: String,

	/// Recompute every image, ignoring what the datafile has
	#[arg(long)]
	pub force: bool,

	/// Remove datafile entries beneath the given directories whose images are gone
	#[arg(long)]
	pub clean: bool,

	/// Name every image and what happened to it
	#[arg(short, long, conflicts_with = "quiet")]
	pub verbose: bool,

	/// Print only failures: no summary, notices or warnings
	#[arg(short, long)]
	pub quiet: bool,

	/// Number of images to process at once; the default is the number of cores.
	/// Each image being processed needs up to twice its decoded size in memory
	/// (several times that for Jpeg XL),
	/// so lower this for very large images
	#[arg(short, long, value_name = "N")]
	pub jobs: Option<NonZeroUsize>,
}

fn parse_background(s: &str) -> Result<[u8; 3], String> {
	lrlqip::parse_colour(s)
		.ok_or_else(|| "expected black, white, or a hex colour such as fff or 1a2b3c".into())
}
