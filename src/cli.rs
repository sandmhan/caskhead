//! Command-line adapter.

use std::path::PathBuf;

use clap::{Parser, Subcommand};

/// Local Caskhead commands.
#[derive(Parser)]
#[command(version)]
pub struct Cli {
    /// Override CASKHEAD_DATA_DIR and the OS local data directory.
    #[arg(long, global = true, value_name = "PATH")]
    pub data_dir: Option<PathBuf>,

    /// Operation to perform.
    #[command(subcommand)]
    pub command: Command,
}

/// Supported operations.
#[derive(Subcommand)]
pub enum Command {
    /// Serve the local health check on 127.0.0.1:8080.
    Serve,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn global_directory_before_or_after_serve() {
        for args in [
            ["caskhead", "--data-dir", "chosen", "serve"],
            ["caskhead", "serve", "--data-dir", "chosen"],
        ] {
            let cli = Cli::try_parse_from(args).unwrap();
            assert_eq!(cli.data_dir, Some("chosen".into()));
        }
    }
}
