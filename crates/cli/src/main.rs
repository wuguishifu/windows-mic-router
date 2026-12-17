mod block;
mod list;

use std::error::Error;
use std::process::ExitCode;

use clap::{Parser, Subcommand, ValueEnum};
use mic_router_audio::Flow;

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
    /// Send an app's voice chat to silent devices. The app has to be running and using audio
    Block {
        /// The app's exe name or full path, e.g. Discord.exe
        app: String,
        /// Block just one side, and leave the other as it was
        #[arg(long, value_enum)]
        only: Option<Side>,
    },
    /// Put an app's voice chat back where it was. The app has to be running and using audio
    Unblock {
        /// The app's exe name or full path, e.g. Discord.exe
        app: String,
    },
    /// Show blocked apps, and whether their blocks are in place
    Status,
}

#[derive(Clone, Copy, ValueEnum)]
enum Side {
    /// What the app plays, i.e. other people's voices
    Playback,
    /// What the app records, i.e. your voice
    Mic,
}

impl Side {
    fn flow(self) -> Flow {
        match self {
            Side::Playback => Flow::Playback,
            Side::Mic => Flow::Recording,
        }
    }
}

fn main() -> ExitCode {
    let result: Result<(), Box<dyn Error>> = match Cli::parse().command {
        Command::List => list::run().map_err(Into::into),
        Command::Block { app, only } => block::block(&app, only.map(Side::flow)),
        Command::Unblock { app } => block::unblock(&app),
        Command::Status => block::status(),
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
