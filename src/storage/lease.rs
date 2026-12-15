//! Advisory leases on the data directory itself, without a lock file.

use rustix::fs::{Mode, OFlags, open};
use std::{
    fs::{self, File},
    io,
    os::unix::fs::MetadataExt,
    path::{Path, PathBuf},
};

/// Keeps a lock on the opened inode until dropped, including across renames.
#[must_use = "dropping the lease releases the directory lock"]
pub(super) struct Lease {
    dir: PathBuf,
    file: File,
}

impl Lease {
    /// Lock an existing canonical directory, returning `WouldBlock` if held
    /// exclusively. Callers resolve aliases before acquisition; this method
    /// must not follow a symlink replacing the final component.
    pub(super) fn shared(dir: &Path) -> io::Result<Self> {
        Self::acquire(dir, File::try_lock_shared)
    }

    /// Exclude both pool users and other replacements without waiting.
    pub(super) fn exclusive(dir: &Path) -> io::Result<Self> {
        Self::acquire(dir, File::try_lock)
    }

    fn acquire(dir: &Path, lock: fn(&File) -> Result<(), fs::TryLockError>) -> io::Result<Self> {
        if !dir.is_absolute() {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        // Strip trailing separators and `/.` so NOFOLLOW applies to the actual
        // final name, even if the supplied path contains redundant syntax.
        let dir: PathBuf = dir.components().collect();
        let flags = OFlags::RDONLY | OFlags::DIRECTORY | OFlags::CLOEXEC | OFlags::NOFOLLOW;
        let file = File::from(open(&dir, flags, Mode::empty())?);
        lock(&file)?;
        let lease = Self { dir, file };
        lease.check()?;
        Ok(lease)
    }

    /// Confirm that the path still names the locked directory. This is a
    /// point-in-time check, not protection against non-cooperating renames.
    pub(super) fn check(&self) -> io::Result<()> {
        self.check_at(&self.dir)
    }

    /// Recheck the locked inode under its new name after a deliberate rename.
    pub(super) fn check_at(&self, path: &Path) -> io::Result<()> {
        let locked = self.file.metadata()?;
        let named = fs::symlink_metadata(path)?;
        if !named.is_dir() || (named.dev(), named.ino()) != (locked.dev(), locked.ino()) {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::Lease;
    use std::{
        fs::{self, File, TryLockError},
        io,
        os::unix::fs::symlink,
    };

    #[test]
    fn checks_the_directory_identity_after_rename_and_replacement() {
        let temporary = tempfile::tempdir().unwrap();
        let parent = temporary.path().canonicalize().unwrap();
        let live = parent.join("live");
        let moved = parent.join("moved");
        fs::create_dir(&live).unwrap();
        let lease = Lease::shared(&live).unwrap();
        lease.check().unwrap();

        fs::rename(&live, &moved).unwrap();
        assert_eq!(lease.check().unwrap_err().kind(), io::ErrorKind::NotFound);
        fs::create_dir(&live).unwrap();
        assert!(lease.check().is_err());
        assert!(matches!(
            File::open(&moved).unwrap().try_lock(),
            Err(TryLockError::WouldBlock)
        ));
    }

    #[test]
    fn fails_without_waiting_when_an_exclusive_lock_is_held() {
        let temporary = tempfile::tempdir().unwrap();
        let live = temporary.path().canonicalize().unwrap();
        let exclusive = File::open(&live).unwrap();
        exclusive.try_lock().unwrap();
        let Err(error) = Lease::shared(&live) else {
            panic!("a shared lease must not coexist with an exclusive lock");
        };
        assert_eq!(error.kind(), io::ErrorKind::WouldBlock);
        drop(exclusive);
        Lease::shared(&live).unwrap().check().unwrap();
    }

    #[test]
    fn canonicalized_aliases_share_the_lock_until_the_last_lease_drops() {
        let temporary = tempfile::tempdir().unwrap();
        let parent = temporary.path().canonicalize().unwrap();
        let live = parent.join("live");
        let alias = parent.join("alias");
        fs::create_dir(&live).unwrap();
        symlink(&live, &alias).unwrap();
        let first = Lease::shared(&live).unwrap();
        let second = Lease::shared(&alias.canonicalize().unwrap()).unwrap();
        first.check().unwrap();
        second.check().unwrap();
        assert!(fs::read_dir(&live).unwrap().next().is_none());

        let contender = File::open(&alias).unwrap();
        assert!(matches!(
            contender.try_lock(),
            Err(TryLockError::WouldBlock)
        ));
        drop(first);
        assert!(matches!(
            contender.try_lock(),
            Err(TryLockError::WouldBlock)
        ));
        drop(second);
        contender.try_lock().unwrap();
    }

    #[test]
    fn refuses_a_final_symlink_even_to_the_locked_directory() {
        let temporary = tempfile::tempdir().unwrap();
        let parent = temporary.path().canonicalize().unwrap();
        let live = parent.join("live");
        let moved = parent.join("moved");
        fs::create_dir(&live).unwrap();
        let lease = Lease::shared(&live).unwrap();

        fs::rename(&live, &moved).unwrap();
        symlink(&moved, &live).unwrap();
        assert!(lease.check().is_err());
        assert!(Lease::shared(&live).is_err());
        assert!(Lease::shared(&live.join("")).is_err());
    }

    #[test]
    fn exclusive_lease_fences_both_names_during_publication() {
        let temporary = tempfile::tempdir().unwrap();
        let parent = temporary.path().canonicalize().unwrap();
        let stage = parent.join("stage");
        let published = parent.join("published");
        fs::create_dir(&stage).unwrap();
        let reader = Lease::shared(&stage).unwrap();
        assert!(Lease::exclusive(&stage).is_err());
        drop(reader);

        let writer = Lease::exclusive(&stage).unwrap();
        assert!(Lease::shared(&stage).is_err());
        fs::rename(&stage, &published).unwrap();
        writer.check_at(&published).unwrap();
        assert!(writer.check().is_err());
        assert!(Lease::shared(&published).is_err());
        assert!(Lease::exclusive(&published).is_err());
        drop(writer);
        Lease::shared(&published).unwrap().check().unwrap();
    }

    #[test]
    fn requires_an_existing_directory() {
        let temporary = tempfile::tempdir().unwrap();
        let parent = temporary.path().canonicalize().unwrap();
        let missing = parent.join("missing");
        assert!(Lease::shared(&missing).is_err());
        assert!(!missing.exists());

        let file = parent.join("regular");
        fs::write(&file, b"unchanged").unwrap();
        assert!(Lease::shared(&file).is_err());
        assert_eq!(fs::read(&file).unwrap(), b"unchanged");
    }
}
