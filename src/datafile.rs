//! The datafile: a map from key to `{ lqip, hash, version, background? }`, in Json, Yaml or TSV.
//!
//! * `lqip` is the integer for the `--lqip` property.
//! * `hash` is the SHA-256 of the image file's bytes, as 64 hex digits (what `sha256sum` prints).
//! * `version` is `lrlqip::ALGORITHM_VERSION` at the time the entry was computed.
//! * `background`, as `#rrggbb`, is only there if the image had transparency
//!   and was composited onto that colour.
//!
//! An entry is up to date only if the hash and the version match,
//! and so does the background if it has one.
//!
//! Json and Yaml files are a flat map sorted by key. TSV is headerless, with the columns
//! `key`, `lqip`, `hash`, `version` and optionally `background`, one row per entry, sorted by key.
//! Rewriting a hand-edited Yaml file loses its comments.

use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::ffi::{OsStr, OsString};
use std::fmt;
use std::fs;
use std::io::{self, Write};
use std::path::Path;
use yaml_rust2::{Yaml, YamlEmitter, YamlLoader, yaml::Hash};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
	pub lqip: i32,
	pub hash: String,
	pub version: u32,
	pub background: Option<[u8; 3]>,
}

/// Entries by key, in key order.
pub type Data = BTreeMap<String, Entry>;

#[derive(Debug, Clone, Copy, PartialEq, Eq, clap::ValueEnum)]
pub enum Format {
	Json,
	#[value(alias = "yml")]
	Yaml,
	Tsv,
}

#[derive(Debug, PartialEq, Eq)]
pub struct DataError(pub String);

impl fmt::Display for DataError {
	fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
		f.write_str(&self.0)
	}
}

impl std::error::Error for DataError {}

fn fail<T>(msg: impl Into<String>) -> Result<T, DataError> {
	Err(DataError(msg.into()))
}

/// SHA-256 of some bytes, as 64 lowercase hex digits.
pub fn sha256_hex(bytes: &[u8]) -> String {
	Sha256::digest(bytes).iter().map(|b| format!("{b:02x}")).collect()
}

/// The datafile format for a path, going by its extension.
pub fn format_for(path: &Path) -> Result<Format, DataError> {
	let ext = path.extension().and_then(OsStr::to_str).map(str::to_ascii_lowercase);
	match ext.as_deref() {
		Some("json") => Ok(Format::Json),
		Some("yaml" | "yml") => Ok(Format::Yaml),
		Some("tsv") => Ok(Format::Tsv),
		Some("csv") => fail(format!(
			"{}: CSV isn't supported because commas in file names need quoting; use .tsv, .json or .yaml",
			path.display()
		)),
		_ => fail(format!(
			"{}: can't tell the datafile format from the extension; use .json, .yaml or .tsv, or give --datafile-format",
			path.display()
		)),
	}
}

/// Keys go in a TSV file as they are, so they mustn't hold a tab or a line break.
pub fn check_tsv_key(key: &str) -> Result<(), DataError> {
	if key.contains(['\t', '\n', '\r']) {
		return fail(format!("{key:?}: a TSV file can't hold a key with a tab or a line break"));
	}
	Ok(())
}

// ---- reading ----

/// Parse the text of a datafile. Empty (or all-whitespace) text is an empty datafile.
pub fn parse(format: Format, text: &str) -> Result<Data, DataError> {
	let text = text.trim_start_matches('\u{feff}');
	if text.trim().is_empty() {
		return Ok(Data::new());
	}
	match format {
		Format::Json => parse_json(text),
		Format::Yaml => parse_yaml(text),
		Format::Tsv => parse_tsv(text),
	}
}

const FIELDS: [&str; 4] = ["lqip", "hash", "version", "background"];

/// `background` is `None` if the field is absent, and `Some(None)` if it isn't a string.
fn make_entry(
	key: &str,
	lqip: Option<i64>,
	hash: Option<&str>,
	version: Option<i64>,
	background: Option<Option<&str>>,
) -> Result<Entry, DataError> {
	let lqip = lqip.and_then(|n| i32::try_from(n).ok());
	let version = version.and_then(|n| u32::try_from(n).ok());
	let background = match background {
		None => None,
		Some(s) => match s.and_then(lrlqip::parse_colour) {
			Some(colour) => Some(colour),
			None => return fail(format!("{key:?}: expected a hex colour for background")),
		},
	};
	match (lqip, hash, version) {
		(Some(lqip), Some(hash), Some(version)) if !hash.is_empty() => {
			Ok(Entry { lqip, hash: hash.to_string(), version, background })
		}
		_ => fail(format!(
			"{key:?}: expected an integer lqip, a string hash and a non-negative integer version"
		)),
	}
}

fn parse_json(text: &str) -> Result<Data, DataError> {
	let value: serde_json::Value =
		serde_json::from_str(text).map_err(|e| DataError(format!("invalid Json: {e}")))?;
	let Some(map) = value.as_object() else {
		return fail("expected a Json object mapping keys to entries");
	};
	let mut data = Data::new();
	for (key, v) in map {
		let Some(fields) = v.as_object() else {
			return fail(format!("{key:?}: expected an object"));
		};
		if let Some(extra) = fields.keys().find(|k| !FIELDS.contains(&k.as_str())) {
			return fail(format!("{key:?}: unknown field {extra:?}"));
		}
		let entry = make_entry(
			key,
			fields.get("lqip").and_then(|v| v.as_i64()),
			fields.get("hash").and_then(|v| v.as_str()),
			fields.get("version").and_then(|v| v.as_i64()),
			fields.get("background").map(|v| v.as_str()),
		)?;
		data.insert(key.clone(), entry);
	}
	Ok(data)
}

fn parse_yaml(text: &str) -> Result<Data, DataError> {
	let docs =
		YamlLoader::load_from_str(text).map_err(|e| DataError(format!("invalid Yaml: {e}")))?;
	let doc = match docs.as_slice() {
		[] | [Yaml::Null] => return Ok(Data::new()),
		[doc] => doc,
		_ => return fail("expected a single Yaml document"),
	};
	let Some(map) = doc.as_hash() else {
		return fail("expected a Yaml mapping of keys to entries");
	};
	let mut data = Data::new();
	for (k, v) in map {
		let Some(key) = k.as_str() else {
			return fail(format!("{k:?}: keys must be strings (quote it)"));
		};
		let Some(fields) = v.as_hash() else {
			return fail(format!("{key:?}: expected a mapping"));
		};
		for name in fields.keys() {
			if !name.as_str().is_some_and(|n| FIELDS.contains(&n)) {
				return fail(format!("{key:?}: unknown field {name:?}"));
			}
		}
		let background = fields
			.contains_key(&Yaml::String("background".into()))
			.then(|| v["background"].as_str());
		let entry = make_entry(
			key,
			v["lqip"].as_i64(),
			v["hash"].as_str(),
			v["version"].as_i64(),
			background,
		)?;
		data.insert(key.to_string(), entry);
	}
	Ok(data)
}

fn parse_tsv(text: &str) -> Result<Data, DataError> {
	let mut data = Data::new();
	for (i, line) in text.lines().enumerate() {
		if line.is_empty() {
			continue;
		}
		let n = i + 1;
		let cols: Vec<&str> = line.split('\t').collect();
		let (key, lqip, hash, version, background) = match cols[..] {
			[key, lqip, hash, version] => (key, lqip, hash, version, None),
			[key, lqip, hash, version, background] => (key, lqip, hash, version, Some(background)),
			_ => {
				return fail(format!(
					"line {n}: expected 4 or 5 tab-separated columns \
					(key, lqip, hash, version, optionally background)"
				));
			}
		};
		if key.is_empty() {
			return fail(format!("line {n}: empty key"));
		}
		let background = background.map(Some);
		let entry =
			make_entry(key, lqip.parse().ok(), Some(hash), version.parse().ok(), background)
				.map_err(|e| DataError(format!("line {n}: {e}")))?;
		if data.insert(key.to_string(), entry).is_some() {
			return fail(format!("line {n}: duplicate key {key:?}"));
		}
	}
	Ok(data)
}

/// Read a datafile. `None` means it doesn't exist, which isn't an error.
pub fn read(path: &Path, format: Format) -> Result<Option<Data>, DataError> {
	match fs::read_to_string(path) {
		Ok(text) => parse(format, &text)
			.map(Some)
			.map_err(|e| DataError(format!("{}: {e}", path.display()))),
		Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
		Err(e) => fail(format!("{}: {e}", path.display())),
	}
}

// ---- writing ----

/// The text of a datafile.
pub fn render(format: Format, data: &Data) -> Result<String, DataError> {
	match format {
		Format::Json => {
			let rows = data.iter().map(|(key, e)| {
				let background = match e.background {
					Some(bg) => format!(", \"background\": \"{}\"", lrlqip::colour_hex(bg)),
					None => String::new(),
				};
				format!(
					"{}: {{ \"lqip\": {}, \"hash\": {}, \"version\": {}{background} }}",
					json_string(key),
					e.lqip,
					json_string(&e.hash),
					e.version
				)
			});
			Ok(json_object(rows))
		}
		Format::Yaml => {
			let mut top = Hash::new();
			for (key, e) in data {
				let mut fields = Hash::new();
				fields.insert(Yaml::String("lqip".into()), Yaml::Integer(e.lqip.into()));
				fields.insert(Yaml::String("hash".into()), Yaml::String(e.hash.clone()));
				fields.insert(Yaml::String("version".into()), Yaml::Integer(e.version.into()));
				if let Some(bg) = e.background {
					let bg = Yaml::String(lrlqip::colour_hex(bg));
					fields.insert(Yaml::String("background".into()), bg);
				}
				top.insert(Yaml::String(key.clone()), Yaml::Hash(fields));
			}
			emit_yaml(top)
		}
		Format::Tsv => {
			let mut out = String::new();
			for (key, e) in data {
				check_tsv_key(key)?;
				out.push_str(&format!("{key}\t{}\t{}\t{}", e.lqip, e.hash, e.version));
				if let Some(bg) = e.background {
					out.push_str(&format!("\t{}", lrlqip::colour_hex(bg)));
				}
				out.push('\n');
			}
			Ok(out)
		}
	}
}

/// The text of a map from key to integer, for printing to stdout. The keys are in the given order.
pub fn render_lqips(format: Format, pairs: &[(&str, i32)]) -> Result<String, DataError> {
	match format {
		Format::Json => {
			Ok(json_object(pairs.iter().map(|(key, lqip)| format!("{}: {lqip}", json_string(key)))))
		}
		Format::Yaml => {
			let mut top = Hash::new();
			for (key, lqip) in pairs {
				top.insert(Yaml::String(key.to_string()), Yaml::Integer((*lqip).into()));
			}
			emit_yaml(top)
		}
		Format::Tsv => {
			let mut out = String::new();
			for (key, lqip) in pairs {
				check_tsv_key(key)?;
				out.push_str(&format!("{key}\t{lqip}\n"));
			}
			Ok(out)
		}
	}
}

fn json_string(s: &str) -> String {
	serde_json::to_string(s).expect("a string is always valid Json")
}

/// One member per line, so that changes show up cleanly in diffs.
fn json_object(members: impl Iterator<Item = String>) -> String {
	let members: Vec<String> = members.map(|m| format!("  {m}")).collect();
	if members.is_empty() {
		"{}\n".to_string()
	} else {
		format!("{{\n{}\n}}\n", members.join(",\n"))
	}
}

fn emit_yaml(top: Hash) -> Result<String, DataError> {
	let mut out = String::new();
	YamlEmitter::new(&mut out)
		.dump(&Yaml::Hash(top))
		.map_err(|e| DataError(format!("can't write Yaml: {e:?}")))?;
	out.push('\n');
	Ok(out)
}

/// Write a file by writing a temporary file next to it and renaming it into place, so a
/// failure part way through (a full disk, say) leaves the old file as it was.
pub fn write_atomic(path: &Path, contents: &str) -> io::Result<()> {
	let dir = path.parent().filter(|p| !p.as_os_str().is_empty()).unwrap_or(Path::new("."));
	let name = path
		.file_name()
		.ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "path has no file name"))?;
	let mut tmp_name = OsString::from(".");
	tmp_name.push(name);
	tmp_name.push(format!(".{}.tmp", std::process::id()));
	let tmp = dir.join(tmp_name);

	let result = (|| {
		let mut file = fs::File::create(&tmp)?;
		file.write_all(contents.as_bytes())?;
		file.sync_all()?;
		drop(file);
		if let Ok(meta) = fs::metadata(path) {
			fs::set_permissions(&tmp, meta.permissions())?;
		}
		fs::rename(&tmp, path)
	})();
	if result.is_err() {
		let _ = fs::remove_file(&tmp);
	}
	result
}

#[cfg(test)]
mod tests {
	use super::*;

	const H1: &str = "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855";
	// Strings that a Yaml reader could take for numbers if they weren't quoted.
	const H_DIGITS: &str = "0123456789012345678901234567890123456789012345678901234567890123";
	const H_EXPONENT: &str = "0e12345678901234567890123456789012345678901234567890123456789012";

	fn entry(lqip: i32, hash: &str) -> Entry {
		Entry { lqip, hash: hash.to_string(), version: 1, background: None }
	}

	fn awkward() -> Data {
		let keys = [
			"img/a.jpg",
			"yes.jpg",
			"123",
			"a: b.png",
			"#x.png",
			"null",
			"true",
			"y",
			"~",
			"-x.png",
			"é/日本.png",
			"with \"quotes\".png",
			"it's.png",
			" leading.png",
			"1e3",
			"0x1F",
			"back\\slash.png",
			"[brackets]{braces}.png",
			"2024-01-01",
		];
		let hashes = [H1, H_DIGITS, H_EXPONENT];
		keys.iter()
			.enumerate()
			.map(|(i, k)| {
				let mut e = entry(i as i32 * 1000 - 9000, hashes[i % 3]);
				if i % 4 == 1 {
					e.background = Some([i as u8, 0xab, 0]);
				}
				(k.to_string(), e)
			})
			.collect()
	}

	#[test]
	fn every_format_round_trips_awkward_keys() {
		let data = awkward();
		for format in [Format::Json, Format::Yaml, Format::Tsv] {
			let text = render(format, &data).unwrap();
			assert_eq!(parse(format, &text).unwrap(), data, "{format:?}:\n{text}");
		}
	}

	#[test]
	fn empty_data_round_trips() {
		for format in [Format::Json, Format::Yaml, Format::Tsv] {
			let text = render(format, &Data::new()).unwrap();
			assert_eq!(parse(format, &text).unwrap(), Data::new(), "{format:?}: {text:?}");
		}
	}

	#[test]
	fn empty_files_are_empty_datafiles() {
		for format in [Format::Json, Format::Yaml, Format::Tsv] {
			assert_eq!(parse(format, "").unwrap(), Data::new());
			assert_eq!(parse(format, " \n\n").unwrap(), Data::new());
		}
		assert_eq!(parse(Format::Yaml, "# nothing yet\n").unwrap(), Data::new());
	}

	#[test]
	fn output_is_sorted_by_key() {
		let mut data = Data::new();
		data.insert("b.png".into(), entry(2, H1));
		data.insert("a.png".into(), entry(1, H1));
		let text = render(Format::Tsv, &data).unwrap();
		assert_eq!(text, format!("a.png\t1\t{H1}\t1\nb.png\t2\t{H1}\t1\n"));
	}

	#[test]
	fn json_layout() {
		let mut data = Data::new();
		data.insert("img/a.png".into(), entry(-5, H1));
		data.insert("b.png".into(), entry(7, H1));
		assert_eq!(
			render(Format::Json, &data).unwrap(),
			format!(
				"{{\n  \"b.png\": {{ \"lqip\": 7, \"hash\": \"{H1}\", \"version\": 1 }},\n  \"img/a.png\": {{ \"lqip\": -5, \"hash\": \"{H1}\", \"version\": 1 }}\n}}\n"
			)
		);
	}

	#[test]
	fn background_layout() {
		let mut data = Data::new();
		data.insert("a.png".into(), Entry { background: Some([255, 0, 0x10]), ..entry(-5, H1) });
		let json = render(Format::Json, &data).unwrap();
		assert_eq!(
			json,
			format!(
				"{{\n  \"a.png\": {{ \"lqip\": -5, \"hash\": \"{H1}\", \"version\": 1, \"background\": \"#ff0010\" }}\n}}\n"
			)
		);
		let yaml = render(Format::Yaml, &data).unwrap();
		assert!(yaml.ends_with("version: 1\n  background: \"#ff0010\"\n"), "{yaml}");
		let tsv = render(Format::Tsv, &data).unwrap();
		assert_eq!(tsv, format!("a.png\t-5\t{H1}\t1\t#ff0010\n"));
	}

	#[test]
	fn yaml_layout() {
		let mut data = Data::new();
		data.insert("img/a.png".into(), entry(-5, H1));
		assert_eq!(
			render(Format::Yaml, &data).unwrap(),
			format!("---\nimg/a.png:\n  lqip: -5\n  hash: {H1}\n  version: 1\n")
		);
	}

	#[test]
	fn tsv_rejects_tabs_and_line_breaks_in_keys() {
		for key in ["a\tb.png", "a\nb.png", "a\rb.png"] {
			let mut data = Data::new();
			data.insert(key.into(), entry(1, H1));
			assert!(render(Format::Tsv, &data).is_err(), "{key:?}");
			assert!(render_lqips(Format::Tsv, &[(key, 1)]).is_err(), "{key:?}");
			// the other formats are fine with them
			for format in [Format::Json, Format::Yaml] {
				let text = render(format, &data).unwrap();
				assert_eq!(parse(format, &text).unwrap(), data, "{format:?} {key:?}");
			}
		}
	}

	#[test]
	fn tsv_tolerates_crlf_blank_lines_and_a_bom() {
		let text = format!("\u{feff}a.png\t1\t{H1}\t1\r\n\r\nb.png\t-2\t{H1}\t3\r\n");
		let data = parse(Format::Tsv, &text).unwrap();
		assert_eq!(data.len(), 2);
		assert_eq!(
			data["b.png"],
			Entry { lqip: -2, hash: H1.into(), version: 3, background: None }
		);
	}

	#[test]
	fn malformed_input_is_an_error() {
		let bad: &[(Format, &str)] = &[
			(Format::Json, "{"),
			(Format::Json, "[]"),
			(Format::Json, "{\"a\": 1}"),
			(Format::Json, "{\"a\": {\"lqip\": 1, \"hash\": \"h\"}}"),
			(Format::Json, "{\"a\": {\"lqip\": 1, \"hash\": \"h\", \"version\": -1}}"),
			(Format::Json, "{\"a\": {\"lqip\": 1.5, \"hash\": \"h\", \"version\": 1}}"),
			(Format::Json, "{\"a\": {\"lqip\": 1, \"hash\": \"h\", \"version\": 1, \"extra\": 2}}"),
			(Format::Yaml, "- a\n- b\n"),
			(Format::Yaml, "a: 1\n"),
			(Format::Yaml, "a: [\n"),
			(Format::Yaml, "123:\n  lqip: 1\n  hash: h\n  version: 1\n"),
			(Format::Yaml, "a:\n  lqip: 1\n  hash: h\n  version: 1\n  extra: 1\n"),
			(Format::Yaml, "a:\n  lqip: 1\n  hash: h\n  version: 1\n---\nb: 1\n"),
			(Format::Tsv, "a.png\t1\th\n"),
			(
				Format::Json,
				"{\"a\": {\"lqip\": 1, \"hash\": \"h\", \"version\": 1, \"background\": 1}}",
			),
			(
				Format::Json,
				"{\"a\": {\"lqip\": 1, \"hash\": \"h\", \"version\": 1, \"background\": \"red\"}}",
			),
			(Format::Yaml, "a:\n  lqip: 1\n  hash: h\n  version: 1\n  background:\n"),
			(Format::Tsv, "a.png\t1\th\t1\textra\n"),
			(Format::Tsv, "a.png\t1\th\t1\t\n"),
			(Format::Tsv, "a.png\t1\th\t1\t#fff\textra\n"),
			(Format::Tsv, "a.png\tx\th\t1\n"),
			(Format::Tsv, "\t1\th\t1\n"),
			(Format::Tsv, "a.png\t1\th\t1\na.png\t2\th\t1\n"),
		];
		for (format, text) in bad {
			assert!(parse(*format, text).is_err(), "{format:?}: {text:?}");
		}
	}

	#[test]
	fn lqip_maps_for_stdout() {
		let pairs = [("a.png", -1), ("sub/b.png", 20)];
		assert_eq!(render_lqips(Format::Tsv, &pairs).unwrap(), "a.png\t-1\nsub/b.png\t20\n");
		assert_eq!(
			render_lqips(Format::Json, &pairs).unwrap(),
			"{\n  \"a.png\": -1,\n  \"sub/b.png\": 20\n}\n"
		);
		assert_eq!(render_lqips(Format::Yaml, &pairs).unwrap(), "---\na.png: -1\nsub/b.png: 20\n");
		assert_eq!(render_lqips(Format::Json, &[]).unwrap(), "{}\n");
	}

	#[test]
	fn format_comes_from_the_extension() {
		for (p, f) in [
			("a.json", Format::Json),
			("a.JSON", Format::Json),
			("dir.d/a.yaml", Format::Yaml),
			("a.yml", Format::Yaml),
			("a.tsv", Format::Tsv),
		] {
			assert_eq!(format_for(Path::new(p)).unwrap(), f, "{p}");
		}
		for p in ["a.csv", "a.toml", "a.txt", "a", "json"] {
			assert!(format_for(Path::new(p)).is_err(), "{p}");
		}
		assert!(format_for(Path::new("a.csv")).unwrap_err().0.contains("CSV"));
	}

	#[test]
	fn sha256_matches_sha256sum() {
		assert_eq!(sha256_hex(b""), H1);
		assert_eq!(
			sha256_hex(b"abc"),
			"ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
		);
	}

	#[test]
	fn read_of_a_missing_file_is_none_and_of_a_bad_one_names_it() {
		let d = tempfile::tempdir().unwrap();
		assert_eq!(read(&d.path().join("no.json"), Format::Json).unwrap(), None);
		let bad = d.path().join("bad.json");
		fs::write(&bad, "{").unwrap();
		let err = read(&bad, Format::Json).unwrap_err();
		assert!(err.0.contains("bad.json"), "{err}");
	}

	#[test]
	fn atomic_write_creates_and_replaces_and_leaves_no_temp_file() {
		let d = tempfile::tempdir().unwrap();
		let path = d.path().join("lqip.json");
		write_atomic(&path, "one\n").unwrap();
		assert_eq!(fs::read_to_string(&path).unwrap(), "one\n");
		write_atomic(&path, "two\n").unwrap();
		assert_eq!(fs::read_to_string(&path).unwrap(), "two\n");
		let names: Vec<_> =
			fs::read_dir(d.path()).unwrap().map(|e| e.unwrap().file_name()).collect();
		assert_eq!(names, ["lqip.json"]);
	}

	#[test]
	fn atomic_write_into_a_missing_directory_fails_cleanly() {
		let d = tempfile::tempdir().unwrap();
		assert!(write_atomic(&d.path().join("no/such/dir/x.json"), "x").is_err());
		assert_eq!(fs::read_dir(d.path()).unwrap().count(), 0);
	}

	#[cfg(unix)]
	#[test]
	fn atomic_write_keeps_the_permissions_of_the_file_it_replaces() {
		use std::os::unix::fs::PermissionsExt;
		let d = tempfile::tempdir().unwrap();
		let path = d.path().join("lqip.json");
		fs::write(&path, "old").unwrap();
		fs::set_permissions(&path, fs::Permissions::from_mode(0o640)).unwrap();
		write_atomic(&path, "new").unwrap();
		assert_eq!(fs::metadata(&path).unwrap().permissions().mode() & 0o777, 0o640);
	}
}
