use std::process::ExitCode;
use vesper::cli::{self, Command};

fn main() -> ExitCode {
    match cli::parse(std::env::args().skip(1)) {
        Ok(Command::Help) => {
            print!("{}", cli::USAGE);
            ExitCode::SUCCESS
        }
        Ok(Command::Version) => {
            println!("vesper {}", env!("CARGO_PKG_VERSION"));
            ExitCode::SUCCESS
        }
        Ok(Command::Run(config)) => {
            eprintln!("vesper: {config:?}");
            ExitCode::SUCCESS
        }
        Err(message) => {
            eprintln!("vesper: {message}\n\n{}", cli::USAGE);
            ExitCode::from(2)
        }
    }
}
