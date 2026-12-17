mod block;
mod list;

use std::error::Error;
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
    /// Send the voice chat an app plays to a silent device
    Block {
        /// The app's exe name or full path, e.g. Discord.exe
        app: String,
        /// Block the app's voice chat microphone too, so other people can't hear you
        #[arg(long)]
        mic: bool,
    },
    /// Put an app's voice chat back where it was
    Unblock {
        /// The app's exe name or full path, e.g. Discord.exe
        app: String,
    },
    /// Show blocked apps, and whether their blocks are in place
    Status,
    /// Keep running, and block apps as they start using audio
    Watch,
}

fn main() -> ExitCode {
    let result: Result<(), Box<dyn Error>> = match Cli::parse().command {
        Command::List => list::run().map_err(Into::into),
        Command::Block { app, mic } => block::block(&app, mic),
        Command::Unblock { app } => block::unblock(&app),
        Command::Status => block::status(),
        Command::Watch => block::watch(),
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
