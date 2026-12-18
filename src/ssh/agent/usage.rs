//! The lines a person copies to point OpenSSH at the agent. They differ between a Unix shell and PowerShell.

use std::path::Path;

/// Set `SSH_AUTH_SOCK` for the terminal it is pasted into.
pub fn env_command(sock: &Path) -> String {
    if cfg!(windows) {
        format!("$env:SSH_AUTH_SOCK = '{}'", sock.display())
    } else {
        format!("export SSH_AUTH_SOCK=\"{}\"", sock.display())
    }
}

/// List the keys the agent offers, from any terminal.
pub fn test_command(sock: &Path) -> String {
    if cfg!(windows) {
        format!("{}; ssh-add -l", env_command(sock))
    } else {
        format!("SSH_AUTH_SOCK=\"{}\" ssh-add -l", sock.display())
    }
}

/// `~/.ssh/config` lines for the agent. None on Windows: a pipe name is made of backslashes, which the quoting of
/// OpenSSH's configuration file may read as escapes, so there the variable is what points at the agent.
pub fn ssh_config(sock: &Path) -> Option<String> {
    (!cfg!(windows)).then(|| format!("Host *\n  IdentityAgent \"{}\"", sock.display()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_commands_name_the_endpoint() {
        let sock = Path::new("/some/where/agent.sock");
        for text in [env_command(sock), test_command(sock)] {
            assert!(text.contains("SSH_AUTH_SOCK") && text.contains("agent.sock"), "{text}");
        }
        assert!(test_command(sock).ends_with("ssh-add -l"));
        assert_eq!(ssh_config(sock).is_some(), cfg!(unix));
    }
}
