use std::io::{Read, Write};
use std::process::ExitCode;

const USAGE: &str = "\
usage: lrlqip [-v] <image.jpg|image.png|->

Prints the --lqip integer for the image. Use '-' to read from stdin.
  -v   also print intermediate values to stderr

exit status: 0 ok, 1 error, 2 image has transparent pixels (nothing printed)";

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
