#![windows_subsystem = "windows"]

use hummingbird::{cli, ui};
use std::io::Write;
use std::process::ExitCode;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args_os()
        .skip(1)
        .map(|a| a.to_string_lossy().into_owned())
        .collect();
    let result = if args.is_empty() {
        ui::run().inspect_err(|e| ui::show_error(e))
    } else {
        cli::use_console();
        // The work is done even if nobody listens to the answer.
        cli::run(&args).map(|answer| drop(writeln!(std::io::stdout(), "{answer}")))
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            let _ = writeln!(std::io::stderr(), "{e}");
            ExitCode::FAILURE
        }
    }
}
