//! Who is on the other end of a local connection: the process behind it, its program, its parents, and a hash of the
//! program file.
//!
//! `unix` reads them from the socket and `/proc` or libproc, `windows` from the named pipe and the process APIs. What is
//! the same everywhere lives here: walking up the process tree, and hashing a program file with a cache.

#[cfg(target_os = "macos")]
mod running;
#[cfg(unix)]
mod unix;
#[cfg(windows)]
mod windows;

#[cfg(unix)]
use unix as imp;
#[cfg(windows)]
use windows as imp;

pub use imp::{is_same_user, parent_of, peer_process, program_path, session_id};

/// The processes that led to `pid`, nearest first, as (pid, program path): its parent, that one's parent, and so on
/// up to `max` steps or the top of the tree.
pub fn ancestors(pid: i32, max: usize) -> Vec<(i32, String)> {
    let mut chain: Vec<(i32, String)> = Vec::new();
    let mut at = pid;
    while chain.len() < max {
        let Some(parent) = parent_of(at) else { break };
        if parent <= 1 || parent == at || chain.iter().any(|(p, _)| *p == parent) {
            break;
        }
        chain.push((parent, program_path(parent)));
        at = parent;
    }
    chain
}

/// A program's name as a person knows it, made safe to show. Usually the file name; but some tools install each version
/// as a file named after the version (`…/claude/versions/2.1.347`), and a bare number names nothing, so a file name
/// without a letter is shown after the nearest folder that does name something: `claude 2.1.347`.
pub fn display_name(path: &str) -> String {
    let path = std::path::Path::new(path);
    let text = |p: &std::path::Path| p.file_name().map(|n| n.to_string_lossy().into_owned());
    let Some(name) = text(path).filter(|n| !n.is_empty()) else {
        return t!("unknown", "sconosciuto").into();
    };
    let has_letter = |n: &str| n.chars().any(char::is_alphabetic);
    let shown = if has_letter(&name) {
        name
    } else {
        const GENERIC: [&str; 7] = ["versions", "version", "releases", "current", "bin", "libexec", "lib"];
        path.ancestors()
            .skip(1)
            .filter_map(text)
            .find(|d| has_letter(d) && !GENERIC.contains(&d.to_ascii_lowercase().as_str()))
            .map_or(name.clone(), |dir| format!("{dir} {name}"))
    };
    crate::textsafe::printable(&shown)
}

/// The largest program that is hashed. Anything bigger is not an ordinary executable, and goes unidentified.
const EXE_MAX_BYTES: u64 = 1024 * 1024 * 1024;

/// What identifies one state of a program file: where it is on the disk, its size, and the times it was written and
/// changed. The change time is the one a program cannot set back: a user can restore a modification time after
/// overwriting a file, but not the time the file's metadata last changed. The meaning of each slot is the platform's.
type ExeKey = [u64; 7];

/// SHA-256 of the program the peer is running, so an approval covers that program and not whatever is later
/// put at the same path. On Linux the running image itself is read (`/proc/<pid>/exe`), even if its file was
/// replaced or deleted; elsewhere the file at the path is read, and must still be what the process runs. `None` when that
/// is not so or it cannot be read, in which case no standing approval applies and the person is asked every time.
///
/// Hashing a large application takes a moment, so results are remembered per file (see `ExeKey`): a changed file is
/// hashed again, even if its modification time was put back.
pub fn exe_hash(pid: i32, path: &str) -> Option<[u8; 32]> {
    let target = imp::image_to_read(pid, path);
    if target.is_empty() {
        return None;
    }
    let mut file = std::fs::File::open(&target).ok()?;
    let meta = file.metadata().ok()?;
    if !meta.is_file() || meta.len() > EXE_MAX_BYTES {
        return None;
    }
    let key = imp::file_key(pid, &file, &meta)?;
    let hash = hash_of(&mut file, key)?;
    #[cfg(target_os = "macos")]
    if pid > 0 {
        // asked after reading, and the file must then be in the same state still
        let same = |f: std::fs::File| imp::file_key(pid, &f, &f.metadata().ok()?);
        if !running::is_file_at(pid, path, &meta) || std::fs::File::open(&target).ok().and_then(same) != Some(key) {
            return None;
        }
    }
    Some(hash)
}

/// The SHA-256 of a file in the state `key` stands for, remembered.
fn hash_of(file: &mut std::fs::File, key: ExeKey) -> Option<[u8; 32]> {
    use sha2::{Digest, Sha256};
    use std::collections::HashMap;
    use std::io::Read;
    use std::sync::{Mutex, OnceLock};
    static CACHE: OnceLock<Mutex<HashMap<ExeKey, [u8; 32]>>> = OnceLock::new();

    let cache = CACHE.get_or_init(Default::default);
    if let Some(h) = cache.lock().ok()?.get(&key) {
        return Some(*h);
    }
    let mut hasher = Sha256::new();
    let mut buf = vec![0u8; 64 * 1024];
    loop {
        let n = file.read(&mut buf).ok()?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    let hash: [u8; 32] = hasher.finalize().into();
    let mut cache = cache.lock().ok()?;
    if cache.len() >= 64 {
        cache.clear();
    }
    cache.insert(key, hash);
    Some(hash)
}

#[cfg(test)]
mod tests {
    use super::*;
    use sha2::{Digest, Sha256};

    fn scratch() -> std::path::PathBuf {
        let dir = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("target/exe-hash-test");
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn the_hash_is_the_programs_sha256_and_follows_changes() {
        let me = std::env::current_exe().unwrap();
        let path = me.to_string_lossy().into_owned();
        let expected: [u8; 32] = Sha256::digest(std::fs::read(&me).unwrap()).into();
        assert_eq!(exe_hash(std::process::id() as i32, &path), Some(expected));
        // a second look is served from the cache, with the same answer
        assert_eq!(exe_hash(std::process::id() as i32, &path), Some(expected));

        // a different program at another path hashes differently, and an edited file is hashed again
        let copy = scratch().join("program");
        std::fs::write(&copy, b"first").unwrap();
        let first = exe_hash(0, copy.to_str().unwrap()).unwrap();
        std::fs::write(&copy, b"second, longer").unwrap();
        let second = exe_hash(0, copy.to_str().unwrap()).unwrap();
        assert_ne!(first, second);
        assert_eq!(second, <[u8; 32]>::from(Sha256::digest(b"second, longer")));
    }

    #[test]
    fn a_file_overwritten_with_its_old_modification_time_restored_is_hashed_again() {
        let program = scratch().join("approved-program");
        let path = program.to_str().unwrap();
        let original = b"the approved program";
        let replacement = b"THE APPROVED PROGRAM";
        assert_eq!(original.len(), replacement.len());
        std::fs::write(&program, original).unwrap();
        let approved = exe_hash(0, path).unwrap();
        let mtime = std::fs::metadata(&program).unwrap().modified().unwrap();

        // someone with write access replaces it, later, with something of the same size and puts the modification time
        // back (a pause longer than the clocks of the file systems tick, so the change time can tell the two apart)
        std::thread::sleep(std::time::Duration::from_millis(100));
        std::fs::write(&program, replacement).unwrap();
        std::fs::File::options()
            .write(true)
            .open(&program)
            .unwrap()
            .set_modified(mtime)
            .unwrap();
        assert_eq!(
            std::fs::metadata(&program).unwrap().modified().unwrap(),
            mtime,
            "the mtime really was restored"
        );
        assert_ne!(
            exe_hash(0, path).unwrap(),
            approved,
            "same size and same mtime must not reuse the old hash"
        );
    }

    #[test]
    fn unreadable_or_odd_targets_are_unidentified() {
        assert_eq!(exe_hash(0, ""), None);
        let missing = scratch().join("definitely-not-here");
        assert_eq!(exe_hash(0, missing.to_str().unwrap()), None);
        assert_eq!(
            exe_hash(0, scratch().to_str().unwrap()),
            None,
            "a directory is not a program"
        );
    }

    #[test]
    fn a_program_named_after_its_version_is_shown_with_the_folder_that_names_it() {
        assert_eq!(display_name("/usr/bin/ssh"), "ssh");
        assert_eq!(
            display_name("/Users/a/.local/share/claude/versions/2.1.347"),
            "claude 2.1.347"
        );
        assert_eq!(display_name("/opt/tool/1.2/bin/0.9"), "tool 0.9");
        assert_eq!(display_name("/1.2/3.4"), "3.4", "nothing better to show");
        assert_eq!(display_name(""), "unknown");
        // a hostile folder name is made safe like any other text from outside
        assert!(!display_name("/x/evil\u{202e}name/versions/1.0").contains('\u{202e}'));
    }

    #[test]
    fn this_process_is_found_with_its_program_and_its_parents() {
        let me = std::process::id() as i32;
        let here = program_path(me);
        let exe = std::env::current_exe().unwrap();
        assert_eq!(
            std::path::Path::new(&here).file_name(),
            exe.file_name(),
            "own program: {here}"
        );
        assert!(parent_of(me).is_some_and(|p| p > 0), "a test run has a parent");
        let chain = ancestors(me, 8);
        assert!(!chain.is_empty() && chain.len() <= 8);
        assert_eq!(chain[0].0, parent_of(me).unwrap());
        assert!(chain.iter().all(|(p, _)| *p > 1), "stops before the first process");
        assert_eq!(ancestors(me, 0), vec![]);
        assert_eq!(parent_of(0), None);
        assert!(session_id(me) >= 0);
        assert_eq!(session_id(0), -1);
    }
}
