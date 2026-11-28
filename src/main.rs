mod cli;
mod datafile;
mod keys;
mod run;
mod scan;
mod single;

use clap::Parser;
use std::process::ExitCode;

fn main() -> ExitCode {
	match cli::Cli::try_parse() {
		Ok(cli) => run::run(&cli),
		Err(e) => {
			let _ = e.print();
			// Exit status 2 is reserved for transparent images, so usage errors are 1.
			if e.use_stderr() { ExitCode::from(1) } else { ExitCode::SUCCESS }
		}
	}
}
