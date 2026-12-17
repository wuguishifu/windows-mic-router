use clap::Parser;

/// Stops apps from using voice chat audio, so they can't force Bluetooth headphones into
/// hands-free mode.
#[derive(Parser)]
#[command(name = "mic-router", version, arg_required_else_help = true)]
struct Cli {}

fn main() {
    Cli::parse();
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
