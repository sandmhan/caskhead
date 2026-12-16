//! Read bounded local CSV or JSON; interpretation belongs to the parser.

use std::{
    fs::{self, File},
    io::{self, Read},
    path::Path,
};

use rustix::fs::{Mode, OFlags, open};

// Both local import formats accept at most 64 MiB.
use crate::application::MAX_CSV_INPUT_BYTES as LIMIT;

/// Read up to 64 MiB from a regular file in a trusted local directory.
/// Do not follow a final symlink. The owner should keep the file stable while
/// it is read; this does not take a snapshot. Call from a blocking context.
pub(super) fn read(path: &Path) -> io::Result<Vec<u8>> {
    // Reject a visible device before opening it. The path check is not
    // authoritative: check the type and size on the same file we will read.
    if !fs::symlink_metadata(path)?.is_file() {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    // The entry may have changed; never follow a final link or wait for a FIFO.
    let flags =
        OFlags::RDONLY | OFlags::CLOEXEC | OFlags::NOFOLLOW | OFlags::NONBLOCK | OFlags::NOCTTY;
    let file = File::from(open(path, flags, Mode::empty()).map_err(io::Error::from)?);
    let metadata = file.metadata()?;
    if !metadata.is_file() {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    if metadata.len() > LIMIT as u64 {
        return Err(io::ErrorKind::FileTooLarge.into());
    }

    read_bounded(file, LIMIT)
}

fn read_bounded(mut input: impl Read, limit: usize) -> io::Result<Vec<u8>> {
    let mut bytes = Vec::new();
    let mut chunk = [0; 8192];
    loop {
        // Read at most one sentinel byte beyond the limit, even if the file
        // has grown after the metadata check. Never put that byte in the Vec.
        let left = limit - bytes.len();
        let cap = left.saturating_add(1).min(chunk.len());
        let n = match input.read(&mut chunk[..cap]) {
            Ok(0) => return Ok(bytes),
            Ok(n) => n,
            Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
            Err(error) => return Err(error),
        };
        if n > left {
            return Err(io::ErrorKind::FileTooLarge.into());
        }
        let end = bytes.len() + n;
        if end > bytes.capacity() {
            // Vec's implicit growth could reserve more than the input budget.
            let capacity = bytes.capacity().saturating_mul(2).max(end).min(limit);
            bytes
                .try_reserve_exact(capacity - bytes.len())
                .map_err(|_| io::ErrorKind::OutOfMemory)?;
        }
        bytes.extend_from_slice(&chunk[..n]);
    }
}

#[cfg(test)]
mod tests {
    use std::{
        fs::{self, File, Permissions},
        io::{self, Write},
        os::unix::fs::{PermissionsExt, symlink},
        process::Command,
        sync::mpsc,
        thread,
        time::Duration,
    };

    use super::{LIMIT, read, read_bounded};

    fn private_dir() -> tempfile::TempDir {
        tempfile::Builder::new()
            .permissions(Permissions::from_mode(0o700))
            .tempdir()
            .unwrap()
    }

    #[test]
    fn preserves_empty_and_arbitrary_bytes() {
        let dir = private_dir();
        let file = dir.path().join("input.csv");
        for contents in [&b""[..], &b"\xef\xbb\xbfbrand,notes\r\n\0\xff\r\n"[..]] {
            fs::write(&file, contents).unwrap();
            assert_eq!(read(&file).unwrap(), contents);
        }
    }

    #[test]
    fn reports_missing_file() {
        let dir = private_dir();
        let error = read(&dir.path().join("missing.csv")).unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::NotFound);
    }

    #[test]
    fn rejects_final_symlinks_including_dangling_links() {
        let dir = private_dir();
        let file = dir.path().join("input.csv");
        let link = dir.path().join("link.csv");
        fs::write(&file, b"not through the symlink").unwrap();
        symlink(&file, &link).unwrap();
        assert_eq!(read(&link).unwrap_err().kind(), io::ErrorKind::InvalidInput);
        fs::remove_file(file).unwrap();
        assert_eq!(read(&link).unwrap_err().kind(), io::ErrorKind::InvalidInput);
    }

    #[test]
    fn rejects_directory_and_device() {
        let dir = private_dir();
        for path in [dir.path(), std::path::Path::new("/dev/null")] {
            assert_eq!(read(path).unwrap_err().kind(), io::ErrorKind::InvalidInput);
        }
    }

    #[test]
    fn rejects_fifo_without_waiting_for_a_writer() {
        let dir = private_dir();
        let fifo = dir.path().join("fifo.csv");
        // The locked rustix version does not expose mkfifoat on macOS.
        let guard = crate::PROCESS_FIXTURE_LOCK.blocking_lock();
        assert!(
            Command::new("mkfifo")
                .args(["-m", "600"])
                .arg(&fifo)
                .status()
                .unwrap()
                .success()
        );
        drop(guard);
        let (send, receive) = mpsc::channel();
        let reader = thread::spawn(move || send.send(read(&fifo)).unwrap());
        let result = receive
            .recv_timeout(Duration::from_secs(5))
            .expect("reading a FIFO waited for a writer");
        reader.join().unwrap();
        assert_eq!(result.unwrap_err().kind(), io::ErrorKind::InvalidInput);
    }

    #[test]
    fn rejects_sparse_oversize_file() {
        let dir = private_dir();
        let file = dir.path().join("input.csv");
        File::create(&file)
            .unwrap()
            .set_len(LIMIT as u64 + 1)
            .unwrap();
        assert_eq!(read(&file).unwrap_err().kind(), io::ErrorKind::FileTooLarge);
    }

    #[test]
    fn accepts_exact_limit_but_rejects_growth_after_metadata_check() {
        // Small budget to exercise both boundaries without a 64 MiB fixture.
        const BUDGET: usize = 10_000;
        let dir = private_dir();
        let path = dir.path().join("input.csv");
        let bytes = vec![b'x'; BUDGET];
        fs::write(&path, &bytes).unwrap();
        let read_bytes = read_bounded(File::open(&path).unwrap(), BUDGET).unwrap();
        assert_eq!(read_bytes, bytes);
        assert!(read_bytes.capacity() <= BUDGET);

        let file = File::open(&path).unwrap();
        assert_eq!(file.metadata().unwrap().len(), BUDGET as u64);
        File::options()
            .append(true)
            .open(&path)
            .unwrap()
            .write_all(b"!")
            .unwrap();
        assert_eq!(
            read_bounded(file, BUDGET).unwrap_err().kind(),
            io::ErrorKind::FileTooLarge
        );
    }
}
