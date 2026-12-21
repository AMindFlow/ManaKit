use std::env;
use std::process::ExitCode;

fn main() -> ExitCode {
    let mut argv = env::args();
    let program = argv.next().unwrap_or_else(|| "manakit".to_string());
    let args: Vec<String> = argv.collect();
    match manakit::cli::run(&program, &args) {
        Ok(0) => ExitCode::SUCCESS,
        Ok(code) => ExitCode::from(code as u8),
        Err(message) => {
            eprintln!("error: {message}");
            ExitCode::FAILURE
        }
    }
}
