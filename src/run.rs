//! A run over several images, keyed by path, optionally backed by a datafile.

use crate::cli::{Cli, OutFormat};
use crate::datafile::{self, Data, Entry, Format};
use crate::{keys, scan, single};
use lrlqip::ALGORITHM_VERSION;
use std::collections::HashSet;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::atomic::{AtomicUsize, Ordering};

pub fn run(cli: &Cli) -> ExitCode {
	match try_run(cli) {
		Ok(code) => code,
		Err(msg) => {
			eprintln!("lrlqip: {msg}");
			ExitCode::from(1)
		}
	}
}

/// An image to process and the key it goes under.
struct Item {
	path: PathBuf,
	key: String,
}

/// What the inputs add up to.
struct Resolved {
	/// Images, sorted by key, without repeats.
	items: Vec<Item>,
	/// The key prefix of each directory input, for --clean.
	dir_prefixes: Vec<String>,
	warnings: Vec<String>,
}

#[derive(Default)]
struct Stats {
	computed: usize,
	up_to_date: usize,
	transparent: usize,
	/// Entries removed because their image became transparent
	removed: usize,
	failed: usize,
	/// Entries removed by --clean
	cleaned: usize,
	/// Entries --clean would have removed, when it wasn't given
	stale: usize,
}

fn entries(n: usize) -> String {
	if n == 1 { "1 entry".to_string() } else { format!("{n} entries") }
}

impl Stats {
	fn line(&self) -> String {
		let mut line = format!(
			"{} computed, {} skipped, {} transparent",
			self.computed, self.up_to_date, self.transparent
		);
		if self.removed > 0 {
			line.push_str(&format!(" ({} removed)", entries(self.removed)));
		}
		line.push_str(&format!(", {} failed", self.failed));
		if self.cleaned > 0 {
			line.push_str(&format!(", {} cleaned", entries(self.cleaned)));
		}
		if self.stale > 0 {
			line.push_str(&format!(", {} would be cleaned with --clean", entries(self.stale)));
		}
		line
	}
}

enum Outcome {
	/// Encoded just now.
	Computed(Entry),
	/// The datafile already had an up to date entry, holding this integer.
	Fresh(i32),
	Transparent,
	Failed(String),
}

/// Everything that can be wrong with the request is found here, before any image is
/// processed and before any file is written.
fn try_run(cli: &Cli) -> Result<ExitCode, String> {
	// One image file, no datafile, plain output: the original interface.
	let plain_ok = matches!(cli.format, None | Some(OutFormat::Plain));
	if cli.datafile.is_none() && plain_ok && cli.inputs.len() == 1 && !cli.inputs[0].is_dir() {
		return Ok(single::run(&cli.inputs[0], cli.background));
	}

	if cli.inputs.iter().any(|p| p == Path::new("-")) {
		return Err("\"-\" reads an image from stdin, which can only be used on its own \
			to print a bare integer"
			.into());
	}
	if cli.format == Some(OutFormat::Plain) {
		return Err("--format plain prints a bare integer, so it needs exactly one image \
			file and no --datafile"
			.into());
	}
	if cli.clean && cli.datafile.is_none() {
		return Err("--clean needs a --datafile to clean".into());
	}
	if cli.datafile.is_none() && cli.format.is_none() {
		return Err("more than one input, or a directory, needs --format tsv, json or yaml, \
			or a --datafile"
			.into());
	}
	let stdout_format = cli.format.and_then(OutFormat::keyed);

	let datafile = match &cli.datafile {
		None => None,
		Some(path) => {
			let format = match cli.datafile_format {
				Some(f) => f,
				None => datafile::format_for(path).map_err(|e| e.to_string())?,
			};
			Some((path.as_path(), format))
		}
	};

	let Resolved { items, dir_prefixes, warnings } = resolve(&cli.inputs, cli.strip, &cli.prefix)?;
	if !cli.quiet {
		for warning in &warnings {
			eprintln!("lrlqip: warning: {warning}");
		}
	}
	if datafile.is_some_and(|(_, f)| f == Format::Tsv) || stdout_format == Some(Format::Tsv) {
		for item in &items {
			datafile::check_tsv_key(&item.key).map_err(|e| e.to_string())?;
		}
	}

	let old = match datafile {
		Some((path, format)) => datafile::read(path, format).map_err(|e| e.to_string())?,
		None => None,
	};
	let existed = old.is_some();
	let old = old.unwrap_or_default();

	let jobs = cli
		.jobs
		.map(|n| n.get())
		.unwrap_or_else(|| std::thread::available_parallelism().map(|n| n.get()).unwrap_or(1));
	let outcomes = process(&items, &old, cli.force, cli.background, jobs);

	// From here on nothing is fatal: report what went wrong and carry on.
	let mut new = old.clone();
	let mut stats = Stats::default();
	for (item, outcome) in items.iter().zip(&outcomes) {
		match outcome {
			Outcome::Computed(entry) => {
				stats.computed += 1;
				new.insert(item.key.clone(), entry.clone());
				if cli.verbose {
					eprintln!("lrlqip: {}: computed", item.key);
				}
			}
			Outcome::Fresh(_) => {
				stats.up_to_date += 1;
				if cli.verbose {
					eprintln!("lrlqip: {}: up to date", item.key);
				}
			}
			Outcome::Transparent => {
				stats.transparent += 1;
				if new.remove(&item.key).is_some() {
					stats.removed += 1;
					if !cli.quiet {
						eprintln!(
							"lrlqip: {}: transparent; entry removed from the datafile",
							item.key
						);
					}
				} else if cli.verbose {
					eprintln!("lrlqip: {}: transparent; skipped", item.key);
				}
			}
			Outcome::Failed(msg) => {
				stats.failed += 1;
				eprintln!("lrlqip: {}: {msg}", item.path.display());
			}
		}
	}

	// Only entries beneath the directories given this time are candidates, and only if
	// their image wasn't found. Everything else in the datafile is none of this run's business.
	let found: HashSet<&str> = items.iter().map(|i| i.key.as_str()).collect();
	let stale: Vec<String> = new
		.keys()
		.filter(|key| !found.contains(key.as_str()))
		.filter(|key| {
			key.strip_prefix(&cli.prefix)
				.is_some_and(|key| dir_prefixes.iter().any(|prefix| keys::in_prefix(key, prefix)))
		})
		.cloned()
		.collect();
	if cli.clean {
		for key in stale {
			new.remove(&key);
			stats.cleaned += 1;
			if !cli.quiet {
				eprintln!("lrlqip: {key}: image not found; entry removed from the datafile");
			}
		}
	} else {
		stats.stale = stale.len();
		if cli.verbose {
			for key in &stale {
				eprintln!("lrlqip: {key}: image not found; --clean would remove the entry");
			}
		}
	}

	let mut write_failed = false;
	if let Some((path, format)) = datafile
		&& (!existed || new != old)
	{
		let result = datafile::render(format, &new)
			.map_err(|e| e.to_string())
			.and_then(|text| datafile::write_atomic(path, &text).map_err(|e| e.to_string()));
		if let Err(e) = result {
			eprintln!("lrlqip: {}: {e}", path.display());
			write_failed = true;
		}
	}

	if let Some(format) = stdout_format {
		let pairs: Vec<(&str, i32)> = items
			.iter()
			.zip(&outcomes)
			.filter_map(|(item, outcome)| match outcome {
				Outcome::Computed(entry) => Some((item.key.as_str(), entry.lqip)),
				Outcome::Fresh(lqip) => Some((item.key.as_str(), *lqip)),
				Outcome::Transparent | Outcome::Failed(_) => None,
			})
			.collect();
		let text = datafile::render_lqips(format, &pairs).map_err(|e| e.to_string())?;
		let _ = std::io::stdout().write_all(text.as_bytes());
	}

	if !cli.quiet {
		eprintln!("lrlqip: {}", stats.line());
	}
	Ok(if stats.failed > 0 || write_failed { ExitCode::from(1) } else { ExitCode::SUCCESS })
}

/// Turn the inputs into images with keys: directories are scanned, keys are made,
/// repeats are dropped and the result is sorted by key.
/// The directory prefixes don't include `prefix`.
fn resolve(inputs: &[PathBuf], strip: usize, prefix: &str) -> Result<Resolved, String> {
	let key_error = |path: &Path, e: keys::KeyError| format!("{}: {e}", path.display());
	let mut items = Vec::new();
	let mut dir_prefixes = Vec::new();
	let mut warnings = Vec::new();
	for input in inputs {
		let meta = std::fs::metadata(input).map_err(|e| format!("{}: {e}", input.display()))?;
		let segments = keys::path_segments(input).map_err(|e| key_error(input, e))?;
		if meta.is_dir() {
			dir_prefixes.push(keys::dir_prefix(&segments, strip).map_err(|e| key_error(input, e))?);
			let scanned = scan::scan_dir(input).map_err(|e| format!("{}: {e}", input.display()))?;
			warnings.extend(scanned.warnings);
			for path in scanned.files {
				let segments = keys::path_segments(&path).map_err(|e| key_error(&path, e))?;
				let key = keys::file_key(&segments, strip).map_err(|e| key_error(&path, e))?;
				items.push(Item { path, key: format!("{prefix}{key}") });
			}
		} else {
			let key = keys::file_key(&segments, strip).map_err(|e| key_error(input, e))?;
			items.push(Item { path: input.clone(), key: format!("{prefix}{key}") });
		}
	}

	items.sort_by(|a, b| a.key.cmp(&b.key).then_with(|| a.path.cmp(&b.path)));
	let mut unique: Vec<Item> = Vec::with_capacity(items.len());
	for item in items {
		if let Some(last) = unique.last()
			&& last.key == item.key
		{
			// The same file given twice, perhaps once through a directory, is fine.
			// Two different files with one key would overwrite each other.
			let same =
				std::fs::canonicalize(&last.path).ok() == std::fs::canonicalize(&item.path).ok();
			if same {
				continue;
			}
			return Err(format!(
				"{} and {} both have the key {:?}",
				last.path.display(),
				item.path.display(),
				item.key
			));
		}
		unique.push(item);
	}
	Ok(Resolved { items: unique, dir_prefixes, warnings })
}

/// Process every item on up to `jobs` threads.
/// The result has one outcome per item, in item order,
/// whatever order the threads finished in.
fn process(
	items: &[Item],
	old: &Data,
	force: bool,
	background: Option<[u8; 3]>,
	jobs: usize,
) -> Vec<Outcome> {
	let next = AtomicUsize::new(0);
	let workers = jobs.min(items.len()).max(1);
	let mut slots: Vec<Option<Outcome>> = items.iter().map(|_| None).collect();
	std::thread::scope(|scope| {
		let handles: Vec<_> = (0..workers)
			.map(|_| {
				scope.spawn(|| {
					let mut done = Vec::new();
					loop {
						let i = next.fetch_add(1, Ordering::Relaxed);
						let Some(item) = items.get(i) else { break };
						done.push((i, process_one(item, old, force, background)));
					}
					done
				})
			})
			.collect();
		for handle in handles {
			let done = handle.join().unwrap_or_else(|panic| std::panic::resume_unwind(panic));
			for (i, outcome) in done {
				slots[i] = Some(outcome);
			}
		}
	});
	slots.into_iter().map(|o| o.expect("every item is processed exactly once")).collect()
}

fn process_one(item: &Item, old: &Data, force: bool, background: Option<[u8; 3]>) -> Outcome {
	let bytes = match std::fs::read(&item.path) {
		Ok(bytes) => bytes,
		Err(e) => return Outcome::Failed(e.to_string()),
	};
	let hash = datafile::sha256_hex(&bytes);
	if !force
		&& let Some(entry) = old.get(&item.key)
		&& entry.hash == hash
		&& entry.version == ALGORITHM_VERSION
		// An entry without a background is for an opaque image, which no background affects.
		&& entry.background.is_none_or(|bg| Some(bg) == background)
	{
		return Outcome::Fresh(entry.lqip);
	}
	match lrlqip::encode_bytes(&bytes, background) {
		Ok(enc) => Outcome::Computed(Entry {
			lqip: enc.value,
			hash,
			version: ALGORITHM_VERSION,
			background: background.filter(|_| enc.composited),
		}),
		Err(lrlqip::Error::Transparent) => Outcome::Transparent,
		Err(e) => Outcome::Failed(e.to_string()),
	}
}
