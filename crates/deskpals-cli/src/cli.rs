//! Command-line argument parser for `deskpals.exe`.

use clap::{Parser, Subcommand};

/// DeskPals interactive CLI and virtual desktop companion launcher.
#[derive(Debug, Clone, PartialEq, Eq, Parser)]
#[command(
    name = "deskpals",
    version,
    about = "DeskPals interactive TUI and desktop pet launcher"
)]
pub struct Cli {
    #[command(subcommand)]
    pub command: Option<Command>,
}

/// Supported `deskpals` subcommands.
#[derive(Debug, Clone, PartialEq, Eq, Subcommand)]
pub enum Command {
    /// Release the active pet from the terminal onto the desktop.
    Roam,
    /// Open the 6-pet Squad Showcase in the TUI, or roam immediately with `--roam`.
    Squad {
        /// Immediately launch all 6 pets without opening the showcase TUI.
        #[arg(long)]
        roam: bool,
    },
    /// Open the hidden Duo Showcase (`tepig` & `oshawott`), or roam immediately with `--roam`.
    Duo {
        /// Immediately launch the Duo pair without opening the showcase TUI.
        #[arg(long)]
        roam: bool,
    },
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_bare_deskpals_as_interactive_tui() {
        let cli = Cli::try_parse_from(["deskpals"]).expect("bare invocation should parse");
        assert_eq!(cli.command, None);
    }

    #[test]
    fn parses_roam_subcommand() {
        let cli = Cli::try_parse_from(["deskpals", "roam"]).expect("roam should parse");
        assert_eq!(cli.command, Some(Command::Roam));
    }

    #[test]
    fn parses_squad_with_and_without_roam_flag() {
        let showcase = Cli::try_parse_from(["deskpals", "squad"]).expect("squad should parse");
        assert_eq!(showcase.command, Some(Command::Squad { roam: false }));

        let roam = Cli::try_parse_from(["deskpals", "squad", "--roam"])
            .expect("squad --roam should parse");
        assert_eq!(roam.command, Some(Command::Squad { roam: true }));
    }

    #[test]
    fn parses_duo_with_and_without_roam_flag() {
        let showcase = Cli::try_parse_from(["deskpals", "duo"]).expect("duo should parse");
        assert_eq!(showcase.command, Some(Command::Duo { roam: false }));

        let roam =
            Cli::try_parse_from(["deskpals", "duo", "--roam"]).expect("duo --roam should parse");
        assert_eq!(roam.command, Some(Command::Duo { roam: true }));
    }
}
