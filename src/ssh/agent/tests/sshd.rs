//! The real thing: OpenSSH's `ssh` logging in to a throwaway `sshd` through the agent. It shows that the wire
//! formats the agent parses (the session binding, the host-bound user authentication) are what OpenSSH sends.
//! Skipped, with a note, where `ssh` or `sshd` is missing or the daemon cannot be started.

use super::behaviour::{Person, sign_request};
use super::*;
use crate::ssh::agent::SignKind;
use crate::vault::KeyGenType;
use ssh_key::{HashAlg, PublicKey};
use std::net::{TcpListener, TcpStream};
use std::process::{Child, Command, Stdio};

/// Kills the daemon when the test ends, however it ends.
struct Daemon(Child);

impl Drop for Daemon {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// Removes the test directory afterwards (it holds a throwaway host key and agent socket).
struct Cleanup(std::path::PathBuf);

impl Drop for Cleanup {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn on_path(program: &str) -> bool {
    Command::new(program).arg("-V").output().is_ok() || Command::new(program).arg("-h").output().is_ok()
}

#[test]
fn openssh_logs_in_through_the_agent_and_the_request_names_user_and_server() {
    let sshd = std::path::Path::new("/usr/sbin/sshd");
    let user = std::env::var("USER").unwrap_or_default();
    if !sshd.exists() || !on_path("ssh") || !on_path("ssh-keygen") || user.is_empty() {
        eprintln!("skipped: needs ssh, ssh-keygen, /usr/sbin/sshd and $USER");
        return;
    }
    // a short path of its own: Unix socket paths are limited to about 100 bytes, and sshd_config needs quoting
    // for anything with spaces, which the project directory can have
    let dir = std::env::temp_dir().join(format!("scrigno-sshd-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let _cleanup = Cleanup(dir.clone());

    // the client key lives in the agent; the server trusts it
    let ssh = crate::ssh::keys::generate(KeyGenType::Ed25519, 0, "e2e").unwrap();
    let mut data = VaultData::new("t");
    let vault = data.vaults[0].id.clone();
    let mut item = Item::new(Category::SshKey, &vault);
    item.title = "e2e".into();
    item.ssh = Some(ssh.clone());
    data.items.push(item);
    std::fs::write(dir.join("authorized_keys"), format!("{}\n", ssh.public_key)).unwrap();

    // a throwaway server on a free local port, with its own host key
    let host_key = dir.join("host_key");
    let made = Command::new("ssh-keygen")
        .args(["-q", "-t", "ed25519", "-N", "", "-f"])
        .arg(&host_key)
        .status()
        .unwrap();
    assert!(made.success());
    let host_pub = PublicKey::from_openssh(&std::fs::read_to_string(dir.join("host_key.pub")).unwrap()).unwrap();
    let port = TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
    std::fs::write(
        dir.join("sshd_config"),
        format!(
            "Port {port}\nListenAddress 127.0.0.1\nHostKey \"{}\"\nAuthorizedKeysFile \"{}\"\nPidFile \"{}\"\nUsePAM no\n\
             PasswordAuthentication no\nKbdInteractiveAuthentication no\nPubkeyAuthentication yes\n\
             StrictModes no\nAllowUsers {user}\n",
            host_key.display(),
            dir.join("authorized_keys").display(),
            dir.join("sshd.pid").display(),
        ),
    )
    .unwrap();
    let daemon = Command::new(sshd)
        .args(["-D", "-e", "-f"])
        .arg(dir.join("sshd_config"))
        .stdout(Stdio::null())
        .stderr(std::fs::File::create(dir.join("sshd.log")).unwrap())
        .spawn()
        .unwrap();
    let _daemon = Daemon(daemon);
    if !(0..100).any(|_| {
        std::thread::sleep(Duration::from_millis(50));
        TcpStream::connect(("127.0.0.1", port)).is_ok()
    }) {
        eprintln!("skipped: sshd did not start (see sshd.log in the test directory)");
        return;
    }

    let agent = Agent::default();
    let sock = dir.join("agent.sock");
    agent.start_at(sock.clone());
    agent.set_unlocked(true, select_keys(&data, &default_config(&data)));
    let person = Person::answers(&agent, true, ApprovalDuration::UntilLock, false);

    let out = Command::new("ssh")
        .args(["-F", "/dev/null", "-p", &port.to_string()])
        .args(["-o", "BatchMode=yes", "-o", "StrictHostKeyChecking=no"])
        .args(["-o", "PreferredAuthentications=publickey"])
        .arg("-o")
        .arg(format!("UserKnownHostsFile=\"{}\"", dir.join("known_hosts").display()))
        .arg("-o")
        .arg(format!("IdentityAgent=\"{}\"", sock.display()))
        .arg(format!("{user}@127.0.0.1"))
        .arg("echo logged-in")
        .output()
        .unwrap();
    let asked = person.asked();
    agent.stop();
    let log = std::fs::read_to_string(dir.join("sshd.log")).unwrap_or_default();
    assert!(
        out.status.success(),
        "ssh failed: {}\nsshd said:\n{log}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(String::from_utf8_lossy(&out.stdout).contains("logged-in"));

    // the person was shown a login by this user, to the server whose host key this is
    let asked = asked.expect("the agent asked before signing");
    let req = sign_request(&asked);
    assert!(
        matches!(&req.what, SignKind::Login { user: u, .. } if *u == user),
        "{:?}",
        req.what
    );
    assert!(!req.forwarded);
    let expected = host_pub.fingerprint(HashAlg::Sha256).to_string();
    assert_eq!(
        req.host.as_ref().map(|h| h.fingerprint.as_str()),
        Some(expected.as_str())
    );
    let line = agent.with(|s| s.activity[0].clone());
    assert_eq!(line.outcome, crate::vault::outcome::ALLOWED);
    assert!(line.detail.contains(&user), "{}", line.detail);
}
