mod list;

use std::process::ExitCode;

use clap::{Parser, Subcommand};

/// Stops apps from using voice chat audio, so they can't force Bluetooth headphones into
/// hands-free mode.
#[derive(Parser)]
#[command(name = "mic-router", version, arg_required_else_help = true)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Show audio devices, the apps using them, and recent microphone users
    List,
}

fn main() -> ExitCode {
    let result = match Cli::parse().command {
        Command::List => list::run(),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("error: {error}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use clap::CommandFactory;

    #[test]
    fn arguments_are_valid() {
        Cli::command().debug_assert();
    }
}
