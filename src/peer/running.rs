//! macOS: whether a process runs the program that is in its file now.
//!
//! The hash of a program is read from its file, and a file can be replaced after the program started. The kernel knows the
//! signature of the code it loaded, and Apple's code signing services compare that with the file's.

use security_framework::base::Error;
use security_framework::os::macos::code_signing::{Flags, GuestAttributes, SecCode, SecRequirement};
use std::fs::Metadata;
use std::os::unix::fs::MetadataExt;

/// `errSecCSUnsigned`
const UNSIGNED: i32 = -67062;

/// Whether `pid` runs the program at `path`, whose file is in the state `meta`. False when another program is there now, when
/// the code was altered since it started, and when the system cannot say. The caller makes sure afterwards that the file is
/// still in that state: moving a file is a change to it, so it cannot have been swapped and put back in between.
pub(super) fn is_file_at(pid: i32, path: &str, meta: &Metadata) -> bool {
    let unaltered = match signature(pid) {
        Ok(()) => true,
        // no signature to compare, which happens on Intel only: the file must not have changed since the process started
        Err(e) if e.code() == UNSIGNED => {
            super::unix::started(pid).is_some_and(|at| (meta.ctime(), meta.ctime_nsec() / 1000) < at)
        }
        Err(_) => false,
    };
    // the system looks at the file where it is now, which is elsewhere if the running program was moved
    unaltered && super::program_path(pid) == path
}

/// Compare the code the kernel loaded for `pid` with its file.
fn signature(pid: i32) -> Result<(), Error> {
    let any = "always".parse::<SecRequirement>()?;
    let mut who = GuestAttributes::new();
    who.set_pid(pid);
    SecCode::copy_guest_with_attribues(None, &who, Flags::NONE)?.check_validity(Flags::NO_NETWORK_ACCESS, &any)
}

#[cfg(test)]
mod tests {
    use super::super::exe_hash;
    use std::os::unix::fs::MetadataExt;
    use std::path::{Path, PathBuf};
    use std::process::{Child, Command};

    struct Running(Child);

    impl Drop for Running {
        fn drop(&mut self) {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }

    fn put(from: &str, at: &Path) {
        // beside it and then over it: writing into the file of a running program would kill it
        let new = at.with_extension("new");
        std::fs::copy(from, &new).unwrap();
        std::fs::rename(&new, at).unwrap();
    }

    #[test]
    fn a_program_replaced_after_it_started_is_not_identified() {
        let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("target/running-test");
        std::fs::create_dir_all(&dir).unwrap();
        let program = dir.join("program");
        put("/bin/sleep", &program);
        let path = program.to_str().unwrap();
        let child = Running(Command::new(&program).arg("60").spawn().unwrap());
        let pid = child.0.id() as i32;
        let genuine = exe_hash(pid, path);
        assert!(genuine.is_some());

        put("/bin/cat", &program);
        assert!(exe_hash(0, path).is_some(), "the file alone reads well");
        assert_eq!(exe_hash(pid, path), None, "but it is not what runs");

        put("/bin/sleep", &program);
        assert_eq!(exe_hash(pid, path), genuine, "the same program again");
    }

    #[test]
    fn a_program_moved_aside_for_another_is_not_taken_for_it() {
        let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("target/running-test/moved");
        std::fs::create_dir_all(&dir).unwrap();
        let program = dir.join("program");
        put("/bin/sleep", &program);
        let path = program.to_str().unwrap();
        let child = Running(Command::new(&program).arg("60").spawn().unwrap());
        let pid = child.0.id() as i32;
        assert!(exe_hash(pid, path).is_some());
        // the system follows the running program to its new name, and finds nothing wrong there
        std::fs::rename(&program, dir.join("aside")).unwrap();
        put("/bin/cat", &program);
        assert!(super::signature(pid).is_ok());
        assert_eq!(exe_hash(pid, path), None, "the name is another program's now");
    }

    #[test]
    fn moving_a_file_counts_as_a_change_to_it() {
        let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("target/running-test");
        std::fs::create_dir_all(&dir).unwrap();
        let (here, there) = (dir.join("here"), dir.join("there"));
        std::fs::write(&here, "x").unwrap();
        let changed = |p: &Path| {
            let m = std::fs::metadata(p).unwrap();
            (m.ctime(), m.ctime_nsec())
        };
        let before = changed(&here);
        std::fs::rename(&here, &there).unwrap();
        std::fs::rename(&there, &here).unwrap();
        assert_ne!(changed(&here), before);
    }

    #[test]
    fn a_process_that_is_gone_is_not_identified() {
        let mut child = Command::new("/usr/bin/true").spawn().unwrap();
        child.wait().unwrap();
        assert_eq!(exe_hash(child.id() as i32, "/usr/bin/true"), None);
    }

    #[test]
    fn a_process_started_after_its_file_was_written() {
        let me = std::process::id() as i32;
        let (seconds, micros) = super::super::unix::started(me).unwrap();
        let file = std::fs::metadata(std::env::current_exe().unwrap()).unwrap();
        assert!(file.ctime() <= seconds && seconds <= crate::time::now() && micros < 1_000_000);
        assert_eq!(super::super::unix::started(0), None);
    }
}
