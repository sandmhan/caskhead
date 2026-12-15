//! F17 (#17): exercise the documented CLI against private synthetic collections.
use std::process::Command;

#[path = "cli_matrix/exits.rs"]
mod exits;
#[path = "cli_matrix/inventory.rs"]
mod inventory;
#[path = "cli_matrix/transfer.rs"]
mod transfer;

#[test]
fn documented_commands_offer_help_without_opening_storage() {
    let root = tempfile::tempdir().unwrap();
    let live = root.path().join("private-store");
    for command in [
        "",
        "serve",
        "collection",
        "collection list",
        "collection search",
        "collection add",
        "collection stats",
        "tasting",
        "tasting generate",
        "wishlist",
        "wishlist list",
        "export",
        "import",
        "backup",
        "restore",
    ] {
        let output = Command::new(env!("CARGO_BIN_EXE_caskhead"))
            .arg("--data-dir")
            .arg(&live)
            .args(command.split_whitespace())
            .arg("--help")
            .output()
            .unwrap();
        assert_eq!(output.status.code(), Some(0), "{command}: {output:?}");
        assert!(output.stderr.is_empty(), "{command}: {output:?}");
        let help = String::from_utf8(output.stdout).unwrap();
        assert!(help.contains("Usage:") && !help.contains("private-store"));
        if !matches!(
            command,
            "" | "serve" | "collection" | "tasting" | "wishlist"
        ) {
            assert!(help.contains("--json"), "missing --json in {command} help");
        }
        assert!(!live.exists());
    }
}
