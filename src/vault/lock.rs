//! One Scrigno window per data directory.
//!
//! Two processes holding the same vault would each save their own copy over the other's, silently losing whatever the
//! other changed. The first one takes an exclusive lock on a file in the data directory and keeps it for as long as it
//! runs; a second one finds it held and says so instead of opening the vault. The operating system releases the lock if
//! the process dies, so a crash never leaves the vault locked out.

use std::fs::{File, TryLockError};
use std::path::Path;

/// Held while this process owns the data directory; dropping it (or exiting) releases it.
pub struct DataDirLock {
    _file: File,
}

#[derive(Debug)]
pub enum LockError {
    /// Another process has the data directory.
    Held,
    Io(std::io::Error),
}

/// Take the data directory's lock.
pub fn acquire(dir: &Path) -> Result<DataDirLock, LockError> {
    std::fs::create_dir_all(dir).map_err(LockError::Io)?;
    let mut options = std::fs::OpenOptions::new();
    options.create(true).truncate(false).write(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    let file = options.open(dir.join(".scrigno.lock")).map_err(LockError::Io)?;
    match file.try_lock() {
        Ok(()) => Ok(DataDirLock { _file: file }),
        Err(TryLockError::WouldBlock) => Err(LockError::Held),
        Err(TryLockError::Error(e)) => Err(LockError::Io(e)),
    }
}

/// `acquire`, waiting up to `patience` for a process that is quitting to let go: after an update the new program is
/// started while the old one is still closing.
pub fn acquire_waiting(dir: &Path, patience: std::time::Duration) -> Result<DataDirLock, LockError> {
    let deadline = std::time::Instant::now() + patience;
    loop {
        match acquire(dir) {
            Err(LockError::Held) if std::time::Instant::now() < deadline => {
                std::thread::sleep(std::time::Duration::from_millis(100));
            }
            other => return other,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_second_owner_is_turned_away_until_the_first_lets_go() {
        let dir = std::env::temp_dir().join(format!("scrigno-lock-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let first = acquire(&dir).unwrap();
        assert!(matches!(acquire(&dir), Err(LockError::Held)));
        assert!(matches!(acquire(&dir), Err(LockError::Held)), "and again");
        drop(first);
        let again = acquire(&dir).expect("free once released");
        drop(again);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_waiting_owner_gets_the_lock_once_the_first_quits() {
        let dir = std::env::temp_dir().join(format!("scrigno-lock-wait-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let first = acquire(&dir).unwrap();
        let short = std::time::Duration::from_millis(250);
        assert!(
            matches!(acquire_waiting(&dir, short), Err(LockError::Held)),
            "gives up after its patience"
        );
        let quitting = std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_millis(300));
            drop(first);
        });
        let got = acquire_waiting(&dir, std::time::Duration::from_secs(10));
        quitting.join().unwrap();
        assert!(got.is_ok());
        drop(got);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn different_directories_do_not_interfere() {
        let base = std::env::temp_dir().join(format!("scrigno-lock2-{}", std::process::id()));
        let (a, b) = (base.join("a"), base.join("b"));
        let _x = acquire(&a).unwrap();
        let _y = acquire(&b).unwrap();
        let _ = std::fs::remove_dir_all(&base);
    }
}
