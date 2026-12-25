//! Command-line adapter.

use std::{
    io::{self, Write},
    path::PathBuf,
    process::ExitCode,
};

#[cfg(feature = "ocr")]
use clap::builder::{PathBufValueParser, TypedValueParser};
use clap::{
    ArgMatches, CommandFactory, FromArgMatches, Parser, Subcommand, ValueEnum, error::ErrorKind,
};

use crate::web::lan_address::LanAddress;

mod add;
mod browse;
mod collection;
mod export;
mod flight;
mod import;
mod import_output;
mod preview_input;
mod preview_report;
mod stats;
mod wishlist;
pub use add::Add;
pub use browse::Browse;
pub use collection::{add_bottle, browse_collection, collection_stats};
pub use export::{export_collection_csv, export_collection_json};
pub use flight::generate_flight;
pub use import::{confirm_import_csv, confirm_import_json, preview_import_csv};
pub use wishlist::list_wishes;

/// Report a live collection open failure without exposing paths or database details.
/// Use a fixed diagnostic for errors other than directory lock contention.
pub fn report_collection_open_error(
    error: &crate::storage::Error,
    fallback: &'static str,
) -> ExitCode {
    let mut stderr = io::stderr().lock();
    let _ = match error {
        crate::storage::Error::Busy => writeln!(stderr, "caskhead: {error}"),
        _ => writeln!(stderr, "caskhead: {fallback}"),
    };
    ExitCode::FAILURE
}

// Accept only the lowercase hyphenated form printed by the CLI.
fn parse_uuid(value: &str) -> Option<[u8; 16]> {
    const HYPHENS: [usize; 4] = [8, 13, 18, 23];
    let bytes = value.as_bytes();
    if bytes.len() != 36 || HYPHENS.iter().any(|&i| bytes[i] != b'-') {
        return None;
    }
    let mut id = [0; 16];
    let digits = bytes
        .iter()
        .copied()
        .enumerate()
        .filter_map(|(i, byte)| (!HYPHENS.contains(&i)).then_some(byte));
    for (i, byte) in digits.enumerate() {
        let digit = match byte {
            b'0'..=b'9' => byte - b'0',
            b'a'..=b'f' => byte - b'a' + 10,
            _ => return None,
        };
        id[i / 2] |= digit << if i.is_multiple_of(2) { 4 } else { 0 };
    }
    Some(id)
}

/// Local, private host operations. Never show the output to participants.
#[derive(Clone, Subcommand)]
pub enum Tasting {
    /// Draw a private, unsaved pouring order from opened bottles. Host only.
    Generate {
        /// Number of distinct bottles to draw (2–24).
        #[arg(long, value_name = "N", value_parser = clap::value_parser!(u8).range(2..=24))]
        count: u8,
        /// Match a literal substring of a release name or brand.
        #[arg(long, value_name = "TERM", value_parser = browse::BrowseText::<512>)]
        search: Option<String>,
        /// Match a whiskey type exactly, ignoring ASCII case.
        #[arg(long = "type", value_name = "TYPE", value_parser = browse::BrowseText::<512>)]
        kind: Option<String>,
        /// Match a storage location exactly, ignoring ASCII case.
        #[arg(long, value_parser = browse::BrowseText::<512>)]
        location: Option<String>,
        /// Match a current tag, ignoring surrounding whitespace and ASCII case.
        #[arg(long, value_parser = browse::BrowseText::<64>)]
        tag: Option<String>,
        /// Print the private slot-to-bottle mapping as one JSON object.
        #[arg(long)]
        json: bool,
    },
}

/// Read-only wishlist operations.
#[derive(Clone, Subcommand)]
pub enum Wishlist {
    /// List up to ten wishes, newest first, including converted wishes.
    List {
        /// Continue after the last wish ID on the previous page.
        #[arg(long, value_name = "UUID")]
        before: Option<String>,
        /// Print one JSON page with an optional continuation cursor.
        #[arg(long)]
        json: bool,
    },
}

/// Collection operations on an existing current database.
#[derive(Clone, Subcommand)]
pub enum Collection {
    /// Read a single page.
    #[command(flatten)]
    Browse(Browse),
    /// Add a full, sealed bottle to a new or reviewed release.
    Add(Add),
    /// Summarize the collection and tastings, excluding archived bottles.
    Stats {
        /// Print private aggregates as one JSON object.
        #[arg(long)]
        json: bool,
    },
}

/// Local Caskhead commands.
pub struct Cli {
    /// Override CASKHEAD_DATA_DIR and the OS local data directory.
    pub data_dir: Option<PathBuf>,
    /// Operation to perform.
    pub command: Command,
}

/// Local Caskhead commands.
#[derive(Parser)]
#[command(version)]
struct CliArgs {
    /// Override CASKHEAD_DATA_DIR and the OS local data directory.
    #[arg(long, global = true, value_name = "PATH")]
    data_dir: Option<PathBuf>,
    #[command(subcommand)]
    command: Command,
}

impl CommandFactory for Cli {
    fn command() -> clap::Command {
        CliArgs::command()
    }

    fn command_for_update() -> clap::Command {
        CliArgs::command_for_update()
    }
}

impl FromArgMatches for Cli {
    fn from_arg_matches(matches: &ArgMatches) -> Result<Self, clap::Error> {
        Self::from_arg_matches_mut(&mut matches.clone())
    }

    fn from_arg_matches_mut(matches: &mut ArgMatches) -> Result<Self, clap::Error> {
        CliArgs::from_arg_matches_mut(matches)?.try_into()
    }

    fn update_from_arg_matches(&mut self, matches: &ArgMatches) -> Result<(), clap::Error> {
        self.update_from_arg_matches_mut(&mut matches.clone())
    }

    fn update_from_arg_matches_mut(&mut self, matches: &mut ArgMatches) -> Result<(), clap::Error> {
        let mut args = CliArgs {
            data_dir: self.data_dir.clone(),
            command: self.command.clone(),
        };
        args.update_from_arg_matches_mut(matches)?;
        *self = args.try_into()?;
        Ok(())
    }
}

impl Parser for Cli {}

impl TryFrom<CliArgs> for Cli {
    type Error = clap::Error;

    fn try_from(args: CliArgs) -> Result<Self, Self::Error> {
        // Check the effective mode after parsing or merging an update. Clap's
        // per-invocation validation cannot see fields retained by an update.
        if let Command::Import {
            ref format,
            preview,
            yes,
            ref duplicates,
            ..
        } = args.command
        {
            use ErrorKind::{ArgumentConflict, MissingRequiredArgument};
            use ImportFormat::{Csv, Json};

            let error = match (format, preview, yes, duplicates) {
                (Csv, true, false, None)
                | (Csv, false, true, Some(_))
                | (Json, false, true, None) => None,
                (Json, true, _, _) => Some((ArgumentConflict, "--preview is CSV only")),
                (Json, _, _, Some(_)) => Some((ArgumentConflict, "--duplicates is CSV only")),
                (Json, _, false, None) => {
                    Some((MissingRequiredArgument, "JSON import requires --yes"))
                }
                (Csv, false, true, None) => Some((
                    MissingRequiredArgument,
                    "CSV confirmation requires --duplicates",
                )),
                (Csv, _, _, _) => Some((
                    ArgumentConflict,
                    "choose --preview or --yes with --duplicates for CSV",
                )),
            };
            if let Some((kind, message)) = error {
                return Err(clap::Error::raw(kind, message));
            }
        }
        if let Command::Restore {
            ref file,
            preview,
            ref to_new,
            ref replace,
            ref keep_original,
            yes,
            ..
        } = args.command
        {
            use ErrorKind::{ArgumentConflict, InvalidValue, MissingRequiredArgument};

            if [
                Some(file),
                to_new.as_ref(),
                replace.as_ref(),
                keep_original.as_ref(),
            ]
            .into_iter()
            .flatten()
            .any(|path| path.as_os_str().is_empty())
            {
                return Err(clap::Error::raw(
                    InvalidValue,
                    "restore paths must not be empty",
                ));
            }

            let error = match (preview, to_new, replace, keep_original, yes) {
                (true, None, None, None, false)
                | (false, Some(_), None, None, true)
                | (false, None, Some(_), Some(_), true) => None,
                (true, ..) => Some((
                    ArgumentConflict,
                    "--preview cannot be combined with --to-new, --replace, --keep-original or --yes",
                )),
                (false, Some(_), Some(_), _, _) | (false, Some(_), _, Some(_), _) => Some((
                    ArgumentConflict,
                    "--to-new cannot be combined with --replace or --keep-original",
                )),
                (false, Some(_), None, None, false) => Some((
                    MissingRequiredArgument,
                    "recovery with --to-new requires --yes",
                )),
                (false, None, Some(_), _, _) => Some((
                    MissingRequiredArgument,
                    "replacement requires --keep-original PREVIOUS and --yes",
                )),
                (false, None, None, Some(_), _) => Some((
                    MissingRequiredArgument,
                    "--keep-original requires --replace LIVE",
                )),
                (false, None, None, None, _) => Some((
                    MissingRequiredArgument,
                    "choose --preview, --to-new DIR --yes, or --replace LIVE --keep-original PREVIOUS --yes",
                )),
            };
            if let Some((kind, message)) = error {
                return Err(clap::Error::raw(kind, message));
            }
        }
        Ok(Self {
            data_dir: args.data_dir,
            command: args.command,
        })
    }
}

/// Supported operations.
#[derive(Clone, Subcommand)]
pub enum Command {
    /// Open the local collection in the installed private desktop app window.
    Desktop {
        /// Absolute path to the trusted local Tesseract binary (not a wrapper).
        #[cfg(feature = "ocr")]
        #[arg(long, value_name = "PATH", requires = "tessdata", value_parser = absolute_path_parser())]
        tesseract: Option<PathBuf>,
        /// Absolute path to the local directory containing eng.traineddata.
        #[cfg(feature = "ocr")]
        #[arg(long, value_name = "PATH", requires = "tesseract", value_parser = absolute_path_parser())]
        tessdata: Option<PathBuf>,
    },
    /// Serve on 127.0.0.1 with optional LAN phone access.
    Serve {
        /// Loopback port (0 selects an available port).
        #[arg(long, default_value_t = 8080)]
        port: u16,
        /// Enable owner sign-in with a private, one-time file in the data directory.
        #[arg(long)]
        owner: bool,
        /// Phone listener on a private IPv4 address. Requires --owner and --accept-plaintext.
        #[arg(
            long,
            value_name = "IP:PORT",
            requires_all = ["owner", "accept_plaintext"],
            value_parser = parse_lan_address
        )]
        lan: Option<LanAddress>,
        /// Accept unencrypted HTTP for LAN access (trusted private Wi-Fi only).
        #[arg(long, requires = "lan")]
        accept_plaintext: bool,
        /// Absolute path to the trusted Tesseract binary (not a wrapper). Requires --tessdata and --lan.
        #[cfg(feature = "ocr")]
        #[arg(
            long,
            value_name = "PATH",
            requires_all = ["tessdata", "lan"],
            value_parser = absolute_path_parser()
        )]
        tesseract: Option<PathBuf>,
        /// Absolute path to the trusted directory with the installed English model (eng.traineddata).
        /// Requires --tesseract and --lan.
        #[cfg(feature = "ocr")]
        #[arg(
            long,
            value_name = "PATH",
            requires_all = ["tesseract", "lan"],
            value_parser = absolute_path_parser()
        )]
        tessdata: Option<PathBuf>,
    },
    /// List, search or add bottles, or summarize an existing collection.
    Collection {
        /// Select the collection operation.
        #[command(subcommand)]
        command: Collection,
    },
    /// Draw a private flight for the host, not a participant score sheet.
    Tasting {
        /// Select the tasting operation.
        #[command(subcommand)]
        command: Tasting,
    },
    /// Browse saved wishes in an existing collection.
    Wishlist {
        /// Select the wishlist operation.
        #[command(subcommand)]
        command: Wishlist,
    },
    /// Back up an existing, current collection without initializing or upgrading it.
    Backup {
        /// New, unencrypted ZIP outside the data directory; never overwrites a file.
        #[arg(long, value_name = "FILE")]
        output: PathBuf,
        /// Print a JSON confirmation instead of text (does not change the ZIP).
        #[arg(long)]
        json: bool,
    },
    /// Export an existing, current collection as spreadsheet-safe CSV or private JSON.
    Export {
        /// Export format.
        #[arg(long, value_enum, value_name = "FORMAT")]
        format: ExportFormat,
        /// New, unencrypted file in a trusted folder outside the data directory (up to 64 MiB).
        #[arg(long, value_name = "FILE")]
        output: PathBuf,
        /// CSV only: match one current tag exactly (trimmed, ASCII case-insensitive, up to 64 UTF-8 bytes).
        #[arg(long, value_name = "TAG")]
        tag: Option<String>,
        /// CSV only: include archived bottles as well as active bottles.
        #[arg(long)]
        include_archived: bool,
        /// Print a JSON confirmation instead of text (does not select the export format).
        #[arg(long)]
        json: bool,
    },
    /// Preview raw Caskhead CSV or import raw CSV or private JSON into an existing, current collection.
    #[command(group(clap::ArgGroup::new("import_mode").required(true).args(["preview", "yes"])))]
    Import {
        /// Regular local file (up to 64 MiB); no final symlink.
        #[arg(value_name = "FILE")]
        file: PathBuf,
        /// Input format; use --format json for a logical JSON snapshot.
        #[arg(long, value_enum, value_name = "FORMAT", default_value = "csv")]
        format: ImportFormat,
        /// CSV only: report problems without saving changes; cannot be combined with confirmation.
        #[arg(long, conflicts_with = "duplicates")]
        preview: bool,
        /// Confirm the import. Requires --duplicates for CSV and an empty collection for JSON.
        #[arg(long)]
        yes: bool,
        /// CSV only: how to handle duplicate bottle IDs. Requires --yes.
        #[arg(long, value_enum, value_name = "POLICY", requires = "yes")]
        duplicates: Option<ImportDuplicates>,
        /// Print a JSON report instead of text (does not select the input format).
        #[arg(long)]
        json: bool,
    },
    /// Verify a backup, recover to a new directory, or replace a stopped collection.
    #[command(
        group(clap::ArgGroup::new("restore_mode").required(true).args(["preview", "to_new", "replace"])),
        after_help = "Forms:\n  caskhead restore FILE --preview [--json]\n  caskhead restore FILE --to-new DIR --yes [--json]\n  caskhead restore FILE --replace LIVE --keep-original PREVIOUS --yes [--json]\n\nIgnores --data-dir and CASKHEAD_DATA_DIR.\nStop all instances before replacing a collection."
    )]
    Restore {
        /// Backup archive to verify or recover.
        #[arg(value_name = "FILE")]
        file: PathBuf,
        /// Verify only, in temporary storage.
        #[arg(long, conflicts_with = "yes")]
        preview: bool,
        /// Recover into a new directory that does not exist. Requires --yes.
        #[arg(long, value_name = "DIR", requires = "yes")]
        to_new: Option<PathBuf>,
        /// Replace this existing collection only after verification. Requires --keep-original and --yes.
        #[arg(long, value_name = "LIVE", requires_all = ["keep_original", "yes"])]
        replace: Option<PathBuf>,
        /// Keep the original collection at this new path. Requires --replace.
        #[arg(
            long,
            value_name = "PREVIOUS",
            requires = "replace",
            conflicts_with_all = ["preview", "to_new"]
        )]
        keep_original: Option<PathBuf>,
        /// Confirm recovery with --to-new or --replace.
        #[arg(long)]
        yes: bool,
        /// Print a JSON verification or recovery report instead of text.
        #[arg(long)]
        json: bool,
    },
    /// Isolated container bridge only: listen on container port 8080; publish only to host 127.0.0.1:8080.
    #[cfg(feature = "container")]
    ContainerServe {
        /// Enable owner sign-in with a private, one-time file in the data directory (default: health only).
        #[arg(long)]
        owner: bool,
    },
}

/// Formats supported by the local export command.
#[derive(Clone, ValueEnum)]
pub enum ExportFormat {
    /// Spreadsheet-safe CSV; no raw mode.
    Csv,
    /// Versioned full logical export for the local owner, including archived records and private flight data but no photos.
    Json,
}

/// Formats supported by the local import command.
#[derive(Clone, ValueEnum)]
pub enum ImportFormat {
    /// Raw Caskhead CSV.
    Csv,
    /// Private, versioned logical JSON snapshot (no photos).
    Json,
}

/// Duplicate policy for a confirmed local CSV import.
#[derive(Clone, ValueEnum)]
pub enum ImportDuplicates {
    /// Reject duplicates.
    Reject,
    /// Skip duplicates.
    Skip,
}

fn parse_lan_address(value: &str) -> Result<LanAddress, String> {
    let (ip, port) = value.split_once(':').ok_or("expected IP:PORT")?;
    let port = port
        .parse::<u16>()
        .ok()
        .filter(|number| number.to_string() == port)
        .ok_or("expected a canonical decimal port between 1 and 65535")?;
    LanAddress::parse(ip, port).map_err(|error| error.to_string())
}

#[cfg(feature = "ocr")]
fn absolute_path_parser() -> impl TypedValueParser<Value = PathBuf> {
    PathBufValueParser::new().try_map(|path| {
        if path.is_absolute() {
            Ok(path)
        } else {
            Err("expected an absolute path")
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn desktop_launch_uses_the_collection_directory_without_service_flags() {
        let cli = Cli::try_parse_from(["caskhead", "desktop", "--data-dir", "/synthetic"]).unwrap();
        assert!(matches!(cli.command, Command::Desktop { .. }));
        assert_eq!(cli.data_dir, Some(PathBuf::from("/synthetic")));
        for flag in ["--owner", "--port", "--lan"] {
            assert!(Cli::try_parse_from(["caskhead", "desktop", flag]).is_err());
        }
    }

    #[test]
    fn serve_port_defaults_to_8080_and_can_be_overridden() {
        let default = Cli::try_parse_from(["caskhead", "serve"]).unwrap();
        assert!(matches!(
            default.command,
            Command::Serve {
                port: 8080,
                owner: false,
                lan: None,
                accept_plaintext: false,
                ..
            }
        ));
        let custom = Cli::try_parse_from(["caskhead", "serve", "--port", "18080"]).unwrap();
        assert!(matches!(
            custom.command,
            Command::Serve {
                port: 18080,
                owner: false,
                lan: None,
                accept_plaintext: false,
                ..
            }
        ));
        assert!(Cli::try_parse_from(["caskhead", "serve", "--port", "65536"]).is_err());
    }

    #[test]
    fn serve_owner_keeps_ephemeral_loopback_port() {
        let cli = Cli::try_parse_from(["caskhead", "serve", "--owner", "--port", "0"]).unwrap();
        assert!(matches!(
            cli.command,
            Command::Serve {
                port: 0,
                owner: true,
                lan: None,
                accept_plaintext: false,
                ..
            }
        ));
    }

    #[test]
    fn serve_accepts_explicit_lan_opt_in_with_separate_loopback_port() {
        let cli = Cli::try_parse_from([
            "caskhead",
            "serve",
            "--owner",
            "--lan",
            "192.168.1.2:8080",
            "--accept-plaintext",
            "--port",
            "0",
        ])
        .unwrap();
        let Command::Serve {
            port: 0,
            owner: true,
            lan: Some(address),
            accept_plaintext: true,
            #[cfg(feature = "ocr")]
                tesseract: None,
            #[cfg(feature = "ocr")]
                tessdata: None,
        } = cli.command
        else {
            panic!("expected an explicit LAN address and an ephemeral loopback port");
        };
        assert_eq!(address.socket_addr().to_string(), "192.168.1.2:8080");
    }

    #[test]
    fn serve_rejects_incomplete_lan_opt_in() {
        for flags in [
            &["--lan", "192.168.1.2:8080"][..],
            &["--owner", "--lan", "192.168.1.2:8080"],
            &["--lan", "192.168.1.2:8080", "--accept-plaintext"],
            &["--accept-plaintext"],
            &["--owner", "--accept-plaintext"],
            &["--owner", "--accept-plaintext", "--lan"],
        ] {
            assert!(
                Cli::try_parse_from(
                    ["caskhead", "serve"]
                        .into_iter()
                        .chain(flags.iter().copied())
                )
                .is_err(),
                "accepted {flags:?}"
            );
        }
    }

    #[test]
    fn serve_rejects_duplicate_lan_opt_in_flags() {
        for duplicate in [
            &["--lan", "192.168.1.2:8080"][..],
            &["--lan=192.168.1.3:8081"],
            &["--accept-plaintext"],
            &["--owner"],
        ] {
            let args = [
                "caskhead",
                "serve",
                "--owner",
                "--lan",
                "192.168.1.2:8080",
                "--accept-plaintext",
            ];
            let error = Cli::try_parse_from(args.into_iter().chain(duplicate.iter().copied()))
                .err()
                .expect("duplicate flag must be rejected");
            assert_eq!(error.kind(), clap::error::ErrorKind::ArgumentConflict);
        }
    }

    #[test]
    fn serve_rejects_invalid_lan_endpoints() {
        for endpoint in [
            "192.168.1.2",
            "192.168.1.2:",
            "192.168.1.2:0",
            "192.168.1.2:08080",
            "192.168.1.2:+8080",
            "192.168.1.2:-1",
            "192.168.1.2:65536",
            "192.168.1.2:8080 ",
            "192.168.1.02:8080",
            "192.168.258:8080",
            "192.168.1.2:8080:80",
            "0.0.0.0:8080",
            "*:8080",
            "127.0.0.1:8080",
            "8.8.8.8:8080",
            "100.64.0.1:8080",
            "localhost:8080",
            "[::1]:8080",
        ] {
            let error = Cli::try_parse_from([
                "caskhead",
                "serve",
                "--owner",
                "--lan",
                endpoint,
                "--accept-plaintext",
            ])
            .err()
            .expect("invalid endpoint must be rejected");
            assert_eq!(
                error.kind(),
                clap::error::ErrorKind::ValueValidation,
                "{endpoint:?}"
            );
        }
    }

    #[test]
    fn serve_help_warns_about_plaintext_lan_access() {
        let error = Cli::try_parse_from(["caskhead", "serve", "--help"])
            .err()
            .expect("help must be displayed");
        assert_eq!(error.kind(), clap::error::ErrorKind::DisplayHelp);
        let help = error.to_string();
        for text in [
            "--lan <IP:PORT>",
            "--accept-plaintext",
            "trusted private Wi-Fi only",
            "unencrypted HTTP",
        ] {
            assert!(help.contains(text), "missing {text:?}");
        }
    }

    #[cfg(feature = "ocr")]
    const LAN_FLAGS: [&str; 4] = ["--owner", "--lan", "192.168.1.2:8080", "--accept-plaintext"];
    #[cfg(feature = "ocr")]
    const OCR_FLAGS: [&str; 4] = [
        "--tesseract",
        "/nonexistent/caskhead test/bin/tesseract",
        "--tessdata",
        "/nonexistent/caskhead test/tessdata",
    ];

    #[cfg(feature = "ocr")]
    #[test]
    fn serve_accepts_explicit_ocr_paths_with_lan_without_probing() {
        let cli = Cli::try_parse_from(
            ["caskhead", "serve"]
                .into_iter()
                .chain(OCR_FLAGS)
                .chain(LAN_FLAGS),
        )
        .unwrap();
        let Command::Serve {
            tesseract: Some(tesseract),
            tessdata: Some(tessdata),
            ..
        } = cli.command
        else {
            panic!("expected both explicit OCR paths");
        };
        assert_eq!(tesseract, PathBuf::from(OCR_FLAGS[1]));
        assert_eq!(tessdata, PathBuf::from(OCR_FLAGS[3]));
    }

    #[cfg(feature = "ocr")]
    #[test]
    fn serve_ocr_requires_both_paths_and_every_lan_opt_in() {
        for (ocr, lan) in [
            (&OCR_FLAGS[..2], &LAN_FLAGS[..]),
            (&OCR_FLAGS[2..], &LAN_FLAGS[..]),
            (&OCR_FLAGS[..], &[][..]),
            (&OCR_FLAGS[..], &LAN_FLAGS[..1]),
            (&OCR_FLAGS[..], &LAN_FLAGS[1..]),
            (&OCR_FLAGS[..], &LAN_FLAGS[..3]),
        ] {
            let error = Cli::try_parse_from(
                ["caskhead", "serve"]
                    .into_iter()
                    .chain(lan.iter().copied())
                    .chain(ocr.iter().copied()),
            )
            .err()
            .expect("incomplete OCR opt-in must be rejected");
            assert_eq!(
                error.kind(),
                clap::error::ErrorKind::MissingRequiredArgument,
                "{ocr:?}, {lan:?}"
            );
        }
    }

    #[cfg(feature = "ocr")]
    #[test]
    fn serve_ocr_rejects_relative_missing_and_duplicate_path_values() {
        use clap::error::ErrorKind;

        for index in [0, 2] {
            let mut relative = OCR_FLAGS;
            relative[index + 1] = "relative/path";
            let flag = OCR_FLAGS[index];
            let other = if index == 0 { 2 } else { 0 };
            let missing = [OCR_FLAGS[other], OCR_FLAGS[other + 1], flag];
            let duplicate = [flag, "/nonexistent/another/path"];
            let repeated = [OCR_FLAGS.as_slice(), duplicate.as_slice()].concat();
            for (ocr, kind) in [
                (relative.as_slice(), ErrorKind::ValueValidation),
                (missing.as_slice(), ErrorKind::InvalidValue),
                (repeated.as_slice(), ErrorKind::ArgumentConflict),
            ] {
                let error = Cli::try_parse_from(
                    ["caskhead", "serve"]
                        .into_iter()
                        .chain(LAN_FLAGS)
                        .chain(ocr.iter().copied()),
                )
                .err()
                .expect("invalid OCR paths must be rejected");
                assert_eq!(error.kind(), kind, "{ocr:?}");
            }
        }
    }

    #[cfg(feature = "ocr")]
    #[test]
    fn serve_ocr_help_describes_local_installation_and_explicit_opt_in() {
        let error = Cli::try_parse_from(["caskhead", "serve", "--help"])
            .err()
            .expect("help must be displayed");
        assert_eq!(error.kind(), clap::error::ErrorKind::DisplayHelp);
        let help = error.to_string();
        for text in [
            "--tesseract <PATH>",
            "--tessdata <PATH>",
            "trusted Tesseract binary",
            "installed English model (eng.traineddata)",
            "Requires --tessdata and --lan",
            "Requires --tesseract and --lan",
        ] {
            assert!(help.contains(text), "missing {text:?}: {help}");
        }
    }

    #[cfg(not(feature = "ocr"))]
    #[test]
    fn serve_ocr_flags_and_help_are_absent_without_feature() {
        for flag in ["--tesseract", "--tessdata"] {
            let error = Cli::try_parse_from([
                "caskhead",
                "serve",
                "--owner",
                "--lan",
                "192.168.1.2:8080",
                "--accept-plaintext",
                flag,
                "/nonexistent/caskhead-ocr",
            ])
            .err()
            .expect("OCR flag must not be registered");
            assert_eq!(error.kind(), clap::error::ErrorKind::UnknownArgument);

            let help = Cli::try_parse_from(["caskhead", "serve", "--help"])
                .err()
                .expect("help must be displayed");
            assert!(!help.to_string().contains(flag));
        }
    }

    #[cfg(feature = "container")]
    #[test]
    fn container_serve_remains_separate_from_lan_opt_in() {
        for owner in [false, true] {
            let cli = Cli::try_parse_from(
                ["caskhead", "container-serve"]
                    .into_iter()
                    .chain(owner.then_some("--owner")),
            )
            .unwrap();
            assert!(
                matches!(cli.command, Command::ContainerServe { owner: enabled } if enabled == owner)
            );
        }
        for flags in [
            &["--lan", "192.168.1.2:8080"][..],
            &["--accept-plaintext"],
            &["--port", "18080"],
            &["--owner"],
            &["--tesseract", "/nonexistent/caskhead-ocr"],
            &["--tessdata", "/nonexistent/caskhead-ocr"],
        ] {
            assert!(
                Cli::try_parse_from(
                    ["caskhead", "container-serve", "--owner"]
                        .into_iter()
                        .chain(flags.iter().copied())
                )
                .is_err(),
                "accepted {flags:?}"
            );
        }
    }

    #[test]
    fn backup_and_export_json_flags_select_reports_not_payload_formats() {
        for report in [false, true] {
            let backup = Cli::try_parse_from(
                ["caskhead", "backup", "--output=archive.zip"]
                    .into_iter()
                    .chain(report.then_some("--json")),
            )
            .unwrap();
            assert!(matches!(backup.command, Command::Backup { json, .. } if json == report));
            for format in ["csv", "json"] {
                let export = Cli::try_parse_from(
                    ["caskhead", "export", "--format", format, "--output=file"]
                        .into_iter()
                        .chain(report.then_some("--json")),
                )
                .unwrap();
                assert!(
                    matches!(export.command, Command::Export { format: ExportFormat::Csv, json, .. } if format == "csv" && json == report)
                        || matches!(export.command, Command::Export { format: ExportFormat::Json, json, .. } if format == "json" && json == report)
                );
            }
        }
        for args in [
            &["backup", "--output=file", "--json", "--json"][..],
            &[
                "export",
                "--format=csv",
                "--output=file",
                "--json",
                "--json",
            ],
        ] {
            assert_eq!(
                Cli::try_parse_from(["caskhead"].into_iter().chain(args.iter().copied()))
                    .err()
                    .unwrap()
                    .kind(),
                ErrorKind::ArgumentConflict
            );
        }
    }

    #[test]
    fn backup_help_describes_json_as_confirmation() {
        let help = Cli::try_parse_from(["caskhead", "backup", "--help"])
            .err()
            .unwrap()
            .to_string()
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ");
        assert!(help.contains("--json Print a JSON confirmation"), "{help}");
        assert!(help.contains("does not change the ZIP"), "{help}");
    }

    #[test]
    fn export_accepts_json_with_an_output_file() {
        let cli = Cli::try_parse_from([
            "caskhead",
            "export",
            "--format",
            "json",
            "--output",
            "collection export.json",
        ])
        .unwrap();
        let Command::Export {
            format: ExportFormat::Json,
            output,
            tag: None,
            include_archived: false,
            json: false,
        } = cli.command
        else {
            panic!("expected an unfiltered JSON export");
        };
        assert_eq!(output, PathBuf::from("collection export.json"));
    }

    #[test]
    fn export_keeps_csv_format_and_filter_arguments() {
        let cli = Cli::try_parse_from([
            "caskhead",
            "export",
            "--format=csv",
            "--output=collection.csv",
            "--tag",
            "  Sample Tag  ",
            "--include-archived",
        ])
        .unwrap();
        assert!(matches!(
            cli.command,
            Command::Export {
                format: ExportFormat::Csv,
                output,
                tag: Some(tag),
                include_archived: true,
                json: false,
            } if output == std::path::Path::new("collection.csv") && tag == "  Sample Tag  "
        ));
    }

    #[test]
    fn export_requires_format_and_output_and_rejects_unknown_formats() {
        use clap::error::ErrorKind;

        for (flags, kind) in [
            (
                &["--output=collection.json"][..],
                ErrorKind::MissingRequiredArgument,
            ),
            (&["--format=json"], ErrorKind::MissingRequiredArgument),
            (
                &["--format=xml", "--output=collection.xml"],
                ErrorKind::InvalidValue,
            ),
        ] {
            let error = Cli::try_parse_from(
                ["caskhead", "export"]
                    .into_iter()
                    .chain(flags.iter().copied()),
            )
            .err()
            .expect("invalid export arguments must be rejected");
            assert_eq!(error.kind(), kind, "{flags:?}");
        }
    }

    #[test]
    fn export_help_describes_private_json_and_csv_only_filters() {
        let error = Cli::try_parse_from(["caskhead", "export", "--help"])
            .err()
            .expect("help must be displayed");
        assert_eq!(error.kind(), clap::error::ErrorKind::DisplayHelp);
        let help = error.to_string();
        let help = help.split_whitespace().collect::<Vec<_>>().join(" ");
        for text in [
            "spreadsheet-safe CSV",
            "private JSON",
            "archived records and private flight data but no photos",
            "unencrypted file",
            "64 MiB",
            "--tag <TAG> CSV only:",
            "--include-archived CSV only:",
            "--json Print a JSON confirmation",
            "does not select the export format",
        ] {
            assert!(help.contains(text), "missing {text:?}: {help}");
        }
    }

    #[test]
    fn import_accepts_preview_and_explicit_confirmation_with_optional_json() {
        // Neither the extension nor --json selects the input format.
        let input = std::path::Path::new("input.json");
        for (format, json) in [
            (None, false),
            (None, true),
            (Some("--format=csv"), false),
            (Some("--format=csv"), true),
        ] {
            let parse = |flags: &[&str]| {
                Cli::try_parse_from(
                    ["caskhead", "import", "input.json"]
                        .into_iter()
                        .chain(format)
                        .chain(flags.iter().copied())
                        .chain(json.then_some("--json")),
                )
                .unwrap()
                .command
            };
            assert!(matches!(
                parse(&["--preview"]),
                Command::Import { file, format: ImportFormat::Csv, preview: true, yes: false, duplicates: None, json: report_json }
                    if file == input && report_json == json
            ));
            assert!(matches!(
                parse(&["--yes", "--duplicates", "reject"]),
                Command::Import { file, format: ImportFormat::Csv, preview: false, yes: true, duplicates: Some(ImportDuplicates::Reject), json: report_json }
                    if file == input && report_json == json
            ));
            assert!(matches!(
                parse(&["--duplicates", "skip", "--yes"]),
                Command::Import { file, format: ImportFormat::Csv, preview: false, yes: true, duplicates: Some(ImportDuplicates::Skip), json: report_json }
                    if file == input && report_json == json
            ));
        }
    }

    #[test]
    fn import_rejects_incomplete_or_conflicting_modes_and_invalid_policy() {
        for flags in [
            &[][..],
            &["--json"],
            &["--yes"],
            &["--yes", "--json"],
            &["--format=csv", "--yes"],
            &["--format=xml", "--preview"],
            &["--duplicates", "reject"],
            &["--preview", "--yes"],
            &["--preview", "--duplicates", "skip"],
            &["--preview", "--yes", "--duplicates", "reject"],
            &["--yes", "--duplicates"],
            &["--yes", "--duplicates", "update"],
            &["--yes", "--duplicates=Reject"],
            &["--preview=false"],
            &["--yes=false", "--duplicates", "skip"],
        ] {
            assert!(
                Cli::try_parse_from(
                    ["caskhead", "import", "input.csv"]
                        .into_iter()
                        .chain(flags.iter().copied())
                )
                .is_err(),
                "accepted {flags:?}"
            );
        }
    }

    #[test]
    fn import_accepts_confirmed_json_with_optional_json_report() {
        for report_json in [false, true] {
            let cli = Cli::try_parse_from(
                [
                    "caskhead",
                    "import",
                    "snapshot.data",
                    "--format",
                    "json",
                    "--yes",
                ]
                .into_iter()
                .chain(report_json.then_some("--json")),
            )
            .unwrap();
            assert!(matches!(
                cli.command,
                Command::Import { file, format: ImportFormat::Json, preview: false, yes: true, duplicates: None, json }
                    if file == std::path::Path::new("snapshot.data") && json == report_json
            ));
        }
    }

    #[test]
    fn import_rejects_json_with_csv_modes_or_without_confirmation() {
        use clap::error::ErrorKind;

        for (flags, kind) in [
            (&[][..], ErrorKind::MissingRequiredArgument),
            (&["--json"], ErrorKind::MissingRequiredArgument),
            (&["--preview"], ErrorKind::ArgumentConflict),
            (&["--preview", "--yes"], ErrorKind::ArgumentConflict),
            (
                &["--yes", "--duplicates", "reject"],
                ErrorKind::ArgumentConflict,
            ),
            (
                &["--yes", "--duplicates=skip", "--json"],
                ErrorKind::ArgumentConflict,
            ),
        ] {
            let error = Cli::try_parse_from(
                ["caskhead", "import", "snapshot.json", "--format=json"]
                    .into_iter()
                    .chain(flags.iter().copied()),
            )
            .err()
            .expect("invalid JSON import arguments must be rejected");
            assert_eq!(error.kind(), kind, "{flags:?}");
        }
    }

    #[test]
    fn import_help_distinguishes_input_formats_and_report_flag() {
        let error = Cli::try_parse_from(["caskhead", "import", "--help"])
            .err()
            .expect("help must be displayed");
        assert_eq!(error.kind(), clap::error::ErrorKind::DisplayHelp);
        let help = error.to_string();
        let help = help.split_whitespace().collect::<Vec<_>>().join(" ");
        for text in [
            "<FILE>",
            "--format <FORMAT>",
            "[default: csv]",
            "--preview",
            "--yes",
            "--duplicates <POLICY>",
            "Requires --duplicates for CSV",
            "Requires --yes",
            "reject",
            "skip",
            "--json Print a JSON report",
        ] {
            assert!(help.contains(text), "missing {text:?}: {help}");
        }
    }

    #[test]
    fn import_rejects_duplicate_flags() {
        for flags in [
            &["--preview", "--preview"][..],
            &["--preview", "--json", "--json"],
            &["--preview", "--format=csv", "--format=json"],
            &["--yes", "--duplicates", "reject", "--yes"],
            &["--yes", "--duplicates=reject", "--duplicates=reject"],
            &["--yes", "--duplicates=reject", "--duplicates", "skip"],
            &["--yes", "--duplicates=skip", "--json", "--json"],
        ] {
            let error = Cli::try_parse_from(
                ["caskhead", "import", "input.csv"]
                    .into_iter()
                    .chain(flags.iter().copied()),
            )
            .err()
            .expect("duplicate import flag must be rejected");
            assert_eq!(
                error.kind(),
                clap::error::ErrorKind::ArgumentConflict,
                "{flags:?}"
            );
        }
    }

    #[test]
    fn restore_accepts_preview_and_confirmed_recovery_with_optional_json() {
        for report in [false, true] {
            let preview = Cli::try_parse_from(
                ["caskhead", "restore", "cellar backup.zip", "--preview"]
                    .into_iter()
                    .chain(report.then_some("--json")),
            )
            .unwrap();
            assert!(matches!(
                preview.command,
                Command::Restore { file, preview: true, to_new: None, replace: None, keep_original: None, yes: false, json }
                    if file == std::path::Path::new("cellar backup.zip") && json == report
            ));
        }

        for (flags, report_json) in [
            (&["--to-new", "chosen directory", "--yes"][..], false),
            (&["--yes", "--json", "--to-new=chosen directory"], true),
        ] {
            let recovery = Cli::try_parse_from(
                [
                    "caskhead",
                    "--data-dir",
                    "unused",
                    "restore",
                    "cellar backup.zip",
                ]
                .into_iter()
                .chain(flags.iter().copied()),
            )
            .unwrap();
            assert!(matches!(
                recovery.command,
                Command::Restore { file, preview: false, to_new: Some(dir), replace: None, keep_original: None, yes: true, json }
                    if file == std::path::Path::new("cellar backup.zip")
                        && dir == std::path::Path::new("chosen directory")
                        && json == report_json
            ));
        }
    }

    #[test]
    fn restore_accepts_confirmed_replacement_with_optional_json() {
        for report in [false, true] {
            let cli = Cli::try_parse_from(
                [
                    "caskhead",
                    "--data-dir=unused",
                    "restore",
                    "cellar backup.zip",
                    "--replace",
                    "live collection",
                    "--keep-original=previous collection",
                    "--yes",
                ]
                .into_iter()
                .chain(report.then_some("--json")),
            )
            .unwrap();
            assert!(matches!(
                cli.command,
                Command::Restore { file, preview: false, to_new: None, replace: Some(live), keep_original: Some(previous), yes: true, json }
                    if file == std::path::Path::new("cellar backup.zip")
                        && live == std::path::Path::new("live collection")
                        && previous == std::path::Path::new("previous collection")
                        && json == report
            ));
        }
    }

    #[test]
    fn restore_rejects_missing_conflicting_duplicate_and_empty_arguments() {
        use ErrorKind::{ArgumentConflict, InvalidValue, MissingRequiredArgument, UnknownArgument};

        for (args, kind) in [
            (&["--preview"][..], MissingRequiredArgument),
            (&["--to-new=out", "--yes"], MissingRequiredArgument),
            (&["input.zip"], MissingRequiredArgument),
            (&["input.zip", "--yes"], MissingRequiredArgument),
            (&["input.zip", "--json"], MissingRequiredArgument),
            (&["input.zip", "--yes", "--json"], MissingRequiredArgument),
            (&["input.zip", "--to-new", "out"], MissingRequiredArgument),
            (
                &["input.zip", "--to-new=out", "--json"],
                MissingRequiredArgument,
            ),
            (&["input.zip", "--to-new"], InvalidValue),
            (&["input.zip", "--preview", "--yes"], ArgumentConflict),
            (
                &["input.zip", "--preview", "--json", "--json"],
                ArgumentConflict,
            ),
            (
                &["input.zip", "--preview", "--to-new=out", "--yes"],
                ArgumentConflict,
            ),
            (
                &["input.zip", "--to-new=out", "--to-new=other", "--yes"],
                ArgumentConflict,
            ),
            (
                &["input.zip", "--to-new=out", "--yes", "--yes"],
                ArgumentConflict,
            ),
            (
                &["input.zip", "--to-new=out", "--yes", "--json", "--json"],
                ArgumentConflict,
            ),
            (&["input.zip", "--preview", "--preview"], ArgumentConflict),
            (&["input.zip", "--preview", "extra.zip"], UnknownArgument),
            (&["", "--preview"], InvalidValue),
            (&["", "--to-new=out", "--yes"], InvalidValue),
            (&["input.zip", "--to-new=", "--yes"], InvalidValue),
            (&["input.zip", "--to-new", "", "--yes"], InvalidValue),
        ] {
            let error = Cli::try_parse_from(
                ["caskhead", "restore"]
                    .into_iter()
                    .chain(args.iter().copied()),
            )
            .err()
            .expect("invalid restore arguments must be rejected");
            assert_eq!(error.kind(), kind, "{args:?}");
        }
    }

    #[test]
    fn restore_replace_rejects_missing_conflicting_duplicate_and_empty_arguments() {
        use ErrorKind::{ArgumentConflict, InvalidValue, MissingRequiredArgument};

        for (kind, flag_sets) in [
            (
                MissingRequiredArgument,
                &[
                    "--replace=live",
                    "--replace=live --keep-original=previous",
                    "--replace=live --yes",
                    "--data-dir=live --keep-original=previous --yes",
                ][..],
            ),
            (
                InvalidValue,
                &[
                    "--replace",
                    "--replace=live --yes --keep-original",
                    "--replace= --keep-original=previous --yes",
                    "--replace=live --keep-original= --yes",
                ],
            ),
            (
                ArgumentConflict,
                &[
                    "--preview --replace=live --keep-original=previous --yes",
                    "--to-new=out --replace=live --keep-original=previous --yes",
                    "--preview --keep-original=previous",
                    "--to-new=out --keep-original=previous --yes",
                    "--replace=live --replace=other --keep-original=previous --yes",
                    "--replace=live --keep-original=previous --keep-original=other --yes",
                ],
            ),
        ] {
            for flags in flag_sets {
                let error = Cli::try_parse_from(
                    ["caskhead", "restore", "input.zip"]
                        .into_iter()
                        .chain(flags.split_ascii_whitespace()),
                )
                .err()
                .expect("invalid replacement arguments must be rejected");
                assert_eq!(error.kind(), kind, "{flags}");
            }
        }
    }

    #[test]
    fn restore_update_rejects_conflicts_with_a_retained_destination() {
        let mut cli = Cli::try_parse_from([
            "caskhead",
            "restore",
            "first.zip",
            "--to-new=out",
            "--yes",
            "--json",
        ])
        .unwrap();
        for (args, kind) in [
            (
                &["changed.zip", "--preview"][..],
                ErrorKind::ArgumentConflict,
            ),
            (
                &["changed.zip", "--to-new=other"],
                ErrorKind::MissingRequiredArgument,
            ),
            (
                &["changed.zip", "--to-new=", "--yes"],
                ErrorKind::InvalidValue,
            ),
            (
                &[
                    "changed.zip",
                    "--replace=live",
                    "--keep-original=previous",
                    "--yes",
                ],
                ErrorKind::ArgumentConflict,
            ),
        ] {
            let error = cli
                .try_update_from(
                    ["caskhead", "restore"]
                        .into_iter()
                        .chain(args.iter().copied()),
                )
                .expect_err("invalid update must be rejected");
            assert_eq!(error.kind(), kind, "{args:?}");
            assert!(matches!(
                &cli.command,
                Command::Restore { file, preview: false, to_new: Some(dir), replace: None, keep_original: None, yes: true, json: true }
                    if file == std::path::Path::new("first.zip") && dir == std::path::Path::new("out")
            ));
        }
        cli.try_update_from([
            "caskhead",
            "restore",
            "second.zip",
            "--to-new=other",
            "--yes",
        ])
        .unwrap();
        assert!(matches!(
            cli.command,
            Command::Restore { file, preview: false, to_new: Some(dir), replace: None, keep_original: None, yes: true, json: false }
                if file == std::path::Path::new("second.zip") && dir == std::path::Path::new("other")
        ));
    }

    #[test]
    fn restore_update_of_replacement_rejects_mixed_or_incomplete_modes() {
        let mut cli = Cli::try_parse_from([
            "caskhead",
            "restore",
            "first.zip",
            "--replace=live",
            "--keep-original=previous",
            "--yes",
            "--json",
        ])
        .unwrap();
        for (flags, kind) in [
            ("--preview", ErrorKind::ArgumentConflict),
            ("--to-new=out --yes", ErrorKind::ArgumentConflict),
            (
                "--replace=other --keep-original=another",
                ErrorKind::MissingRequiredArgument,
            ),
            (
                "--replace=other --keep-original= --yes",
                ErrorKind::InvalidValue,
            ),
        ] {
            let error = cli
                .try_update_from(
                    ["caskhead", "restore", "changed.zip"]
                        .into_iter()
                        .chain(flags.split_ascii_whitespace()),
                )
                .expect_err("invalid update must be rejected");
            assert_eq!(error.kind(), kind, "{flags}");
            assert!(matches!(
                &cli.command,
                Command::Restore { file, preview: false, to_new: None, replace: Some(live), keep_original: Some(previous), yes: true, json: true }
                    if file.as_os_str() == "first.zip" && live.as_os_str() == "live" && previous.as_os_str() == "previous"
            ));
        }
        cli.try_update_from([
            "caskhead",
            "restore",
            "second.zip",
            "--replace=other",
            "--keep-original=another",
            "--yes",
        ])
        .unwrap();
        assert!(matches!(
            &cli.command,
            Command::Restore { file, preview: false, to_new: None, replace: Some(live), keep_original: Some(previous), yes: true, json: false }
                if file.as_os_str() == "second.zip" && live.as_os_str() == "other" && previous.as_os_str() == "another"
        ));
    }

    #[test]
    fn restore_effective_mode_rejects_empty_or_incomplete_replacement_paths() {
        for (file, replace, keep_original, kind) in [
            ("", Some("live"), Some("previous"), ErrorKind::InvalidValue),
            (
                "input.zip",
                Some(""),
                Some("previous"),
                ErrorKind::InvalidValue,
            ),
            ("input.zip", Some("live"), Some(""), ErrorKind::InvalidValue),
            (
                "input.zip",
                None,
                Some("previous"),
                ErrorKind::MissingRequiredArgument,
            ),
            (
                "input.zip",
                Some("live"),
                None,
                ErrorKind::MissingRequiredArgument,
            ),
        ] {
            let error = Cli::try_from(CliArgs {
                data_dir: Some("unused".into()),
                command: Command::Restore {
                    file: file.into(),
                    preview: false,
                    to_new: None,
                    replace: replace.map(PathBuf::from),
                    keep_original: keep_original.map(PathBuf::from),
                    yes: true,
                    json: false,
                },
            })
            .err()
            .expect("invalid effective paths must be rejected");
            assert_eq!(
                error.kind(),
                kind,
                "{file:?}, {replace:?}, {keep_original:?}"
            );
        }
    }

    #[test]
    fn restore_effective_mode_validation_accepts_json_preview_but_not_unconfirmed_recovery() {
        let args = |preview, to_new, yes| CliArgs {
            data_dir: None,
            command: Command::Restore {
                file: "input.zip".into(),
                preview,
                to_new,
                replace: None,
                keep_original: None,
                yes,
                json: true,
            },
        };
        assert!(Cli::try_from(args(true, None, false)).is_ok());
        for invalid in [
            args(false, None, false),
            args(false, Some("out".into()), false),
            args(true, Some("out".into()), true),
        ] {
            assert!(Cli::try_from(invalid).is_err());
        }
    }

    #[test]
    fn restore_help_describes_all_three_modes() {
        let error = Cli::try_parse_from(["caskhead", "restore", "--help"])
            .err()
            .expect("help must be displayed");
        assert_eq!(error.kind(), ErrorKind::DisplayHelp);
        let help = error.to_string();
        let help = help.split_whitespace().collect::<Vec<_>>().join(" ");
        for text in [
            "restore FILE --preview [--json]",
            "restore FILE --to-new DIR --yes [--json]",
            "JSON verification or recovery report",
            "new directory",
            "restore FILE --replace LIVE --keep-original PREVIOUS --yes [--json]",
            "--replace <LIVE>",
            "--keep-original <PREVIOUS>",
            "Ignores --data-dir and CASKHEAD_DATA_DIR",
            "Stop all instances before replacing a collection",
        ] {
            assert!(help.contains(text), "missing {text:?}: {help}");
        }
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
