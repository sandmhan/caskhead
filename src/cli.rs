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
    /// Serve the local health check on 127.0.0.1.
    Serve {
        /// Loopback port (0 selects an available port).
        #[arg(long, default_value_t = 8080)]
        port: u16,
        /// Enable owner sign-in with a private, one-time file in the data directory.
        #[arg(long)]
        owner: bool,
    },
    /// Verify a backup in temporary storage without replacing live data.
    Restore {
        /// Backup archive to verify.
        file: PathBuf,
        /// Required: verify only; no data is replaced.
        #[arg(long, required = true)]
        preview: bool,
    },
    /// Compose only: listen on all container IPv4 interfaces, port 8080.
    #[cfg(feature = "container")]
    ContainerServe,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn serve_port_defaults_to_8080_and_can_be_overridden() {
        let default = Cli::try_parse_from(["caskhead", "serve"]).unwrap();
        assert!(matches!(
            default.command,
            Command::Serve {
                port: 8080,
                owner: false
            }
        ));
        let custom = Cli::try_parse_from(["caskhead", "serve", "--port", "18080"]).unwrap();
        assert!(matches!(
            custom.command,
            Command::Serve {
                port: 18080,
                owner: false
            }
        ));
        assert!(Cli::try_parse_from(["caskhead", "serve", "--port", "65536"]).is_err());
    }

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
