//! One image, no datafile: print the bare integer.
//! This is the original interface, and its output and exit statuses are a contract.

use std::io::{Read, Write};
use std::path::Path;
use std::process::ExitCode;

/// Exit status 0 on success, 1 on any error, 2 if the image is transparent.
pub fn run(path: &Path, background: Option<[u8; 3]>) -> ExitCode {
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

	match lrlqip::encode_bytes(&bytes, background) {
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
