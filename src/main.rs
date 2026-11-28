// The key, scan and datafile modules are used by the multi-image runner, which comes later.
#[allow(dead_code)]
mod datafile;
#[allow(dead_code)]
mod keys;
#[allow(dead_code)]
mod scan;

use clap::Parser;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

/// Print the --lqip integer for an image.
#[derive(Parser)]
#[command(
	name = "lrlqip",
	version,
	after_help = "\
Images with alpha channels are accepted as long as every pixel is at full
opacity. If an image with transparent pixels is given no integer will be
output and lrlqip will exit with code 2."
)]
struct Cli {
	/// Path to an image file, or "-" to read from stdin. Jpeg and PNG images are supported.
	#[arg(value_name = "FILE")]
	file: PathBuf,
}

fn main() -> ExitCode {
	let cli = match Cli::try_parse() {
		Ok(cli) => cli,
		Err(e) => {
			let _ = e.print();
			// Exit status 2 is reserved for transparent images, so usage errors are 1.
			return if e.use_stderr() { ExitCode::from(1) } else { ExitCode::SUCCESS };
		}
	};
	let path = cli.file.as_path();

	let bytes = if path == Path::new("-") {
		let mut b = Vec::new();
		std::io::stdin().read_to_end(&mut b).map(|_| b)
	} else {
		std::fs::read(path)
	};
	let bytes = match bytes {
		Ok(b) => b,
		Err(e) => {
			eprintln!("lrlqip: {}: {e}", path.display());
			return ExitCode::from(1);
		}
	};

	match lrlqip::encode_bytes(&bytes) {
		Ok(enc) => {
			let _ = writeln!(std::io::stdout(), "{}", enc.value);
			ExitCode::SUCCESS
		}
		Err(lrlqip::Error::Transparent) => {
			eprintln!("lrlqip: {}: {}", path.display(), lrlqip::Error::Transparent);
			ExitCode::from(2)
		}
		Err(e) => {
			eprintln!("lrlqip: {}: {e}", path.display());
			ExitCode::from(1)
		}
	}
}
