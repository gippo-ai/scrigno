//! Stopping a command together with what it started, when it runs out of time, is cancelled or the agent goes away:
//! a shell's children hold the secrets in their environment as much as the shell does.
//!
//! On Unix the command leads a process group of its own, and the whole group is killed while its leader is still
//! alive (so the group id cannot belong to anyone else yet). On Windows the tree is ended with the system's
//! `taskkill /T`. A process that leaves the group or the tree on purpose (`setsid`, a detached process) escapes both.

use std::process::{Child, Command};

/// Make the command start in a way that lets `stop` reach everything it starts.
pub fn prepare(command: &mut Command) {
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        command.process_group(0);
    }
    #[cfg(not(unix))]
    let _ = command;
}

/// Kill the command and everything still in its group or tree, then reap it. The child must not have been reaped yet.
pub fn stop(child: &mut Child) {
    kill_tree(child.id());
    let _ = child.kill();
    let _ = child.wait();
}

#[cfg(unix)]
#[allow(unsafe_code, reason = "sending a signal to a process group needs libc")]
fn kill_tree(pid: u32) {
    let Ok(pid) = libc::pid_t::try_from(pid) else {
        return;
    };
    if pid <= 1 {
        return;
    }
    // SAFETY: `kill` takes plain integers and touches no memory of ours. `-pid` names the group the child leads
    // (`process_group(0)`); the child is not reaped yet, so that group id is still its own.
    unsafe {
        libc::kill(-pid, libc::SIGKILL);
    }
}

#[cfg(windows)]
fn kill_tree(pid: u32) {
    // the system's own copy, never one found on the PATH
    let Some(root) = std::env::var_os("SystemRoot") else {
        return;
    };
    let taskkill = std::path::Path::new(&root).join("System32").join("taskkill.exe");
    let _ = Command::new(taskkill)
        .args(["/PID", &pid.to_string(), "/T", "/F"])
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status();
}

#[cfg(not(any(unix, windows)))]
fn kill_tree(_pid: u32) {}
