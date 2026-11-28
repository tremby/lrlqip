use std::io::{Read, Write};
use std::process::ExitCode;

const USAGE: &str = "\
Usage: lrlqip [-v] <FILE>
Print the --lqip integer for the image.

  FILE      Path to an image file, or \"-\" to read from stdin.
            Jpeg and PNG images are supported.

Options:
  -v        Print intermediate values to stderr; for debugging.

Images with alpha channels are accepted as long as every pixel is at full
opacity. If an image with transparent pixels is givel no integer will be
output and lrlqip will exit with code 2.
";

fn main() -> ExitCode {
	let mut verbose = false;
	let mut path = None;
	for arg in std::env::args().skip(1) {
		match arg.as_str() {
			"-h" | "--help" => {
				println!("{USAGE}");
				return ExitCode::SUCCESS;
			}
			"-v" | "--verbose" => verbose = true,
			_ if path.is_none() => path = Some(arg),
			_ => {
				eprintln!("{USAGE}");
				return ExitCode::from(1);
			}
		}
	}
	let Some(path) = path else {
		eprintln!("{USAGE}");
		return ExitCode::from(1);
	};

	let bytes = if path == "-" {
		let mut b = Vec::new();
		std::io::stdin().read_to_end(&mut b).map(|_| b)
	} else {
		std::fs::read(&path)
	};
	let bytes = match bytes {
		Ok(b) => b,
		Err(e) => {
			eprintln!("lrlqip: {path}: {e}");
			return ExitCode::from(1);
		}
	};

	match lrlqip::encode_bytes(&bytes) {
		Ok(enc) => {
			if verbose {
				eprintln!("{:#?}", enc.details);
			}
			let _ = writeln!(std::io::stdout(), "{}", enc.value);
			ExitCode::SUCCESS
		}
		Err(lrlqip::Error::Transparent) => {
			eprintln!("lrlqip: {path}: {}", lrlqip::Error::Transparent);
			ExitCode::from(2)
		}
		Err(e) => {
			eprintln!("lrlqip: {path}: {e}");
			ExitCode::from(1)
		}
	}
}
