//! Atomic publication of a staged collection in place of a stopped one.

use rustix::fs::{RenameFlags, renameat_with};
use std::{ffi::OsStr, fmt, fs::File, io, path::Path};

/// Exchange two validated, distinct canonical sibling directory paths while
/// the caller holds both exclusive leases. The caller must have synced the
/// staged contents and must not leave a cleanup guard armed on either name.
///
/// On success `incoming` names the original collection. On a post-exchange
/// sync failure, restore the original names and sync the parent again. If
/// either rollback step fails, return an error containing [`RollbackUncertain`].
/// Never delete either directory or fall back to a sequence of renames.
pub(super) fn switch(live: &Path, incoming: &Path) -> io::Result<()> {
    switch_with(live, incoming, File::sync_all, exchange)
}

fn switch_with(
    live: &Path,
    incoming: &Path,
    mut sync_parent: impl FnMut(&File) -> io::Result<()>,
    mut exchange: impl FnMut(&File, &OsStr, &OsStr) -> io::Result<()>,
) -> io::Result<()> {
    let invalid = || io::Error::from(io::ErrorKind::InvalidInput);
    let parent = live
        .parent()
        .filter(|parent| Some(*parent) == incoming.parent())
        .ok_or_else(invalid)?;
    let live = live.file_name().ok_or_else(invalid)?;
    let incoming = incoming.file_name().ok_or_else(invalid)?;
    if live == incoming {
        return Err(invalid());
    }

    // Use the same parent handle for both rename operands and all syncs.
    let parent = File::open(parent)?;
    sync_parent(&parent)?;
    exchange(&parent, live, incoming)?;
    if let Err(error) = sync_parent(&parent) {
        // Do not skip this sync if the reverse exchange fails: make a
        // best-effort attempt to persist whichever names remain.
        let reverse = exchange(&parent, live, incoming);
        let resync = sync_parent(&parent);
        if reverse.is_err() || resync.is_err() {
            return Err(io::Error::other(RollbackUncertain));
        }
        return Err(error);
    }
    Ok(())
}

fn exchange(parent: &File, live: &OsStr, incoming: &OsStr) -> io::Result<()> {
    renameat_with(parent, live, parent, incoming, RenameFlags::EXCHANGE).map_err(io::Error::from)
}

/// Rollback could not be confirmed. Preserve both directories for inspection.
#[derive(Debug)]
pub(super) struct RollbackUncertain;

impl fmt::Display for RollbackUncertain {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("directory exchange rollback is uncertain; keep both directories and inspect before retrying")
    }
}

impl std::error::Error for RollbackUncertain {}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{fs, path::PathBuf};

    const ORIGINAL: &[u8] = b"original collection";
    const RESTORED: &[u8] = b"restored collection";

    struct Directories {
        _parent: tempfile::TempDir,
        live: PathBuf,
        incoming: PathBuf,
    }

    impl Directories {
        fn new() -> Self {
            let parent = tempfile::tempdir().unwrap();
            let root = parent.path().canonicalize().unwrap();
            let live = root.join("live");
            let incoming = root.join("incoming");
            for (dir, bytes) in [(&live, ORIGINAL), (&incoming, RESTORED)] {
                fs::create_dir(dir).unwrap();
                fs::write(dir.join("collection"), bytes).unwrap();
            }
            Self {
                _parent: parent,
                live,
                incoming,
            }
        }

        fn assert_contents(&self, live: &[u8], incoming: &[u8]) {
            assert_eq!(fs::read(self.live.join("collection")).unwrap(), live);
            assert_eq!(
                fs::read(self.incoming.join("collection")).unwrap(),
                incoming
            );
            assert_eq!(self.live.parent().unwrap().read_dir().unwrap().count(), 2);
        }
    }

    fn assert_uncertain(error: io::Error) {
        assert!(
            error
                .get_ref()
                .is_some_and(|err| err.is::<RollbackUncertain>())
        );
        assert_eq!(
            error.to_string(),
            "directory exchange rollback is uncertain; keep both directories and inspect before retrying"
        );
    }

    #[test]
    fn swaps_two_populated_directories_and_retains_original() {
        let dirs = Directories::new();
        switch(&dirs.live, &dirs.incoming).unwrap();
        dirs.assert_contents(RESTORED, ORIGINAL);
    }

    #[test]
    fn failed_exchange_does_not_move_either_copy() {
        let dirs = Directories::new();
        // Simulate an entry disappearing after validation; exercise the real syscall.
        let missing = dirs.incoming.with_file_name("missing");
        let mut syncs = 0;
        let error = switch_with(
            &dirs.live,
            &missing,
            |parent| {
                syncs += 1;
                parent.sync_all()
            },
            exchange,
        )
        .unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::NotFound);
        assert_eq!(syncs, 1);
        dirs.assert_contents(ORIGINAL, RESTORED);
    }

    #[test]
    fn pre_exchange_sync_failure_prevents_switch() {
        let dirs = Directories::new();
        let error = switch_with(
            &dirs.live,
            &dirs.incoming,
            |_| Err(io::ErrorKind::PermissionDenied.into()),
            |_, _, _| panic!("must not exchange after pre-sync failure"),
        )
        .unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::PermissionDenied);
        dirs.assert_contents(ORIGINAL, RESTORED);
    }

    #[test]
    fn post_exchange_sync_failure_restores_original_and_resyncs() {
        let dirs = Directories::new();
        let mut syncs = 0;
        let error = switch_with(
            &dirs.live,
            &dirs.incoming,
            |parent| {
                syncs += 1;
                if syncs == 2 {
                    dirs.assert_contents(RESTORED, ORIGINAL);
                    return Err(io::ErrorKind::StorageFull.into());
                }
                dirs.assert_contents(ORIGINAL, RESTORED);
                parent.sync_all()
            },
            exchange,
        )
        .unwrap_err();
        assert_eq!(syncs, 3);
        assert_eq!(error.kind(), io::ErrorKind::StorageFull);
        dirs.assert_contents(ORIGINAL, RESTORED);
    }

    #[test]
    fn failed_reverse_exchange_reports_uncertainty_and_preserves_both_copies() {
        let dirs = Directories::new();
        let mut syncs = 0;
        let mut exchanges = 0;
        let error = switch_with(
            &dirs.live,
            &dirs.incoming,
            |parent| {
                syncs += 1;
                if syncs == 2 {
                    return Err(io::Error::other("private sync failure"));
                }
                parent.sync_all()
            },
            |parent, live, incoming| {
                exchanges += 1;
                if exchanges == 2 {
                    return Err(io::Error::other("private reverse exchange failure"));
                }
                exchange(parent, live, incoming)
            },
        )
        .unwrap_err();
        assert_eq!(exchanges, 2);
        assert_eq!(syncs, 3);
        assert_uncertain(error);
        dirs.assert_contents(RESTORED, ORIGINAL);
    }

    #[test]
    fn failed_rollback_resync_reports_uncertainty_even_if_names_are_restored() {
        let dirs = Directories::new();
        let mut syncs = 0;
        let error = switch_with(
            &dirs.live,
            &dirs.incoming,
            |parent| {
                syncs += 1;
                if syncs > 1 {
                    return Err(io::Error::other("private sync failure"));
                }
                parent.sync_all()
            },
            exchange,
        )
        .unwrap_err();
        assert_eq!(syncs, 3);
        assert_uncertain(error);
        dirs.assert_contents(ORIGINAL, RESTORED);
    }
}
