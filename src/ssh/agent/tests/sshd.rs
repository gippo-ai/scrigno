//! The real thing: OpenSSH's `ssh` logging in to a throwaway `sshd` through the agent. It shows that the wire
//! formats the agent parses (the session binding, the host-bound user authentication) are what OpenSSH sends, for
//! every kind of host key a server can have.
//! Skipped, with a note, where `ssh` or `sshd` is missing or the daemon cannot be started.

use super::behaviour::{approves, declines, sign_request};
use super::*;
use crate::ssh::agent::SignKind;
use crate::vault::KeyGenType;
use ssh_key::{HashAlg, PublicKey};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Output, Stdio};

/// Kills the daemon when the test ends, however it ends.
struct Daemon(Child);

impl Drop for Daemon {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// Removes the test directory afterwards (it holds a throwaway host key and agent socket).
struct Cleanup(PathBuf);

impl Drop for Cleanup {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn ssh_keygen(args: &[&str], file: &Path) {
    let made = Command::new(openssh("ssh-keygen").unwrap())
        .args(args)
        .arg(file)
        .status()
        .unwrap();
    assert!(made.success(), "ssh-keygen {args:?}");
}

/// A throwaway server, and an unlocked agent whose one key it lets in.
struct Setup {
    // dropped in this order: the daemon stops before its directory goes
    _daemon: Daemon,
    _cleanup: Cleanup,
    dir: PathBuf,
    ssh: PathBuf,
    port: u16,
    user: String,
    agent: Agent,
}

impl Setup {
    /// `name` keeps the directories of tests running at once apart; `client` is the kind of the key in the agent, and
    /// `host_key` what `ssh-keygen` is told to make. With `certified`, the server presents a certificate for that key
    /// instead of the bare key.
    fn start(name: &str, client: KeyGenType, host_key: &[&str], certified: bool) -> Option<Setup> {
        let user = std::env::var("USER").unwrap_or_default();
        let (Some(program), Some(sshd), Some(_), false) =
            (openssh("ssh"), openssh("sshd"), openssh("ssh-keygen"), user.is_empty())
        else {
            eprintln!("skipped: needs ssh, ssh-keygen, /usr/sbin/sshd and $USER");
            return None;
        };
        // a short path of its own: Unix socket paths are limited to about 100 bytes, and sshd_config needs quoting
        // for anything with spaces, which the project directory can have
        let dir = std::env::temp_dir().join(format!("scrigno-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let cleanup = Cleanup(dir.clone());

        // the client key lives in the agent; the server trusts it
        let ssh = crate::ssh::keys::generate(client, 2048, "e2e").unwrap();
        let mut data = VaultData::new("t");
        let vault = data.vaults[0].id.clone();
        let mut item = Item::new(Category::SshKey, &vault);
        item.title = "e2e".into();
        item.ssh = Some(ssh.clone());
        data.items.push(item);
        std::fs::write(dir.join("authorized_keys"), format!("{}\n", ssh.public_key)).unwrap();

        // a throwaway server on a free local port, with its own host key
        let key = dir.join("host_key");
        ssh_keygen(&[&["-q", "-N", ""], host_key, &["-f"]].concat(), &key);
        let mut certificate = String::new();
        if certified {
            let ca = dir.join("ca");
            ssh_keygen(&["-q", "-N", "", "-t", "ed25519", "-f"], &ca);
            let ca = ca.to_string_lossy();
            let sign = ["-q", "-s", &ca, "-h", "-I", "test", "-n", "127.0.0.1"];
            ssh_keygen(&sign, &dir.join("host_key.pub"));
            // the client trusts the authority: it would fall back to the bare key otherwise
            let ca_key = std::fs::read_to_string(dir.join("ca.pub")).unwrap();
            std::fs::write(dir.join("known_hosts"), format!("@cert-authority * {ca_key}")).unwrap();
            certificate = format!("HostCertificate \"{}\"\n", dir.join("host_key-cert.pub").display());
        }
        let port = TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
        std::fs::write(
            dir.join("sshd_config"),
            format!(
                "Port {port}\nListenAddress 127.0.0.1\nHostKey \"{}\"\n{certificate}AuthorizedKeysFile \"{}\"\n\
                 PidFile \"{}\"\nUsePAM no\nPasswordAuthentication no\nKbdInteractiveAuthentication no\n\
                 PubkeyAuthentication yes\nStrictModes no\nAllowUsers {user}\n",
                key.display(),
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
        let daemon = Daemon(daemon);
        if !(0..100).any(|_| {
            std::thread::sleep(Duration::from_millis(50));
            TcpStream::connect(("127.0.0.1", port)).is_ok()
        }) {
            eprintln!("skipped: sshd did not start (see sshd.log in the test directory)");
            return None;
        }

        let agent = Agent::default();
        agent.start_at(dir.join("agent.sock"));
        agent.set_unlocked(true, select_keys(&data, &default_config(&data)));
        Some(Setup {
            _daemon: daemon,
            _cleanup: cleanup,
            dir,
            ssh: program,
            port,
            user,
            agent,
        })
    }

    /// `SHA256:...` of the server's bare host key.
    fn fingerprint(&self) -> String {
        let key = std::fs::read_to_string(self.dir.join("host_key.pub")).unwrap();
        let key = PublicKey::from_openssh(&key).unwrap();
        key.fingerprint(HashAlg::Sha256).to_string()
    }

    /// The options every login here uses, whichever agent it goes through.
    fn login_options(&self) -> Vec<String> {
        let known_hosts = self.dir.join("known_hosts");
        [
            "-F",
            "/dev/null",
            "-p",
            &self.port.to_string(),
            "-oBatchMode=yes",
            "-oStrictHostKeyChecking=no",
            "-oPreferredAuthentications=publickey",
            &format!("-oUserKnownHostsFile=\"{}\"", known_hosts.display()),
        ]
        .map(String::from)
        .to_vec()
    }

    /// Log in through the agent and run `command` there, forwarding the agent if told to.
    fn ssh(&self, forward: bool, command: &str) -> Output {
        Command::new(&self.ssh)
            .args(self.login_options())
            .arg(if forward { "-A" } else { "-a" })
            .arg(format!("-oIdentityAgent=\"{}\"", self.dir.join("agent.sock").display()))
            .arg(format!("{}@127.0.0.1", self.user))
            .arg(command)
            .output()
            .unwrap()
    }

    /// The same login once more, as a command for the far end of a forwarded connection.
    fn login_from_there(&self) -> String {
        let options: Vec<_> = self.login_options().iter().map(|o| format!("'{o}'")).collect();
        let ssh = self.ssh.display();
        format!("'{ssh}' {} {}@127.0.0.1 echo from-there", options.join(" "), self.user)
    }

    /// Fail, with what both sides said, unless `out` is a login that ran its command and printed `text`.
    fn logged_in(&self, out: &Output, text: &str) {
        let log = std::fs::read_to_string(self.dir.join("sshd.log")).unwrap_or_default();
        assert!(
            out.status.success() && String::from_utf8_lossy(&out.stdout).contains(text),
            "ssh failed: {}\nsshd said:\n{log}",
            String::from_utf8_lossy(&out.stderr)
        );
    }
}

impl Drop for Setup {
    fn drop(&mut self) {
        self.agent.stop();
    }
}

fn shown_fingerprint(asked: &Pending) -> Option<String> {
    sign_request(asked).host.as_ref().map(|h| h.fingerprint.clone())
}

#[test]
fn openssh_logs_in_through_the_agent_and_the_request_names_user_and_server() {
    let Some(server) = Setup::start("names", KeyGenType::Ed25519, &["-t", "ed25519"], false) else {
        return;
    };
    let person = approves(&server.agent);
    let out = server.ssh(false, "echo logged-in");
    let asked = person.asked();
    server.logged_in(&out, "logged-in");

    // the person was shown a login by this user, to the server whose host key this is
    let asked = asked.expect("the agent asked before signing");
    let req = sign_request(&asked);
    assert!(
        matches!(&req.what, SignKind::Login { user: u, .. } if *u == server.user),
        "{:?}",
        req.what
    );
    assert!(!req.forwarded);
    assert_eq!(shown_fingerprint(&asked), Some(server.fingerprint()));
    let line = server.agent.with(|s| s.activity[0].clone());
    assert_eq!(line.outcome, crate::vault::outcome::ALLOWED);
    assert!(line.detail.contains(&server.user), "{}", line.detail);
}

/// A login approved until lock covers the next login from here, and never the same login made from the far end of a
/// forwarded connection.
fn an_approval_stays_on_this_side(name: &str, host_key: &[&str], certified: bool) {
    let Some(server) = Setup::start(name, KeyGenType::Ed25519, host_key, certified) else {
        return;
    };
    let person = approves(&server.agent);
    let out = server.ssh(false, "echo first");
    let asked = person.asked().expect("the first login is asked");
    server.logged_in(&out, "first");
    assert_eq!(shown_fingerprint(&asked), Some(server.fingerprint()));

    let person = declines(&server.agent);
    let out = server.ssh(true, &format!("echo second; {}", server.login_from_there()));
    let asked = person.asked();
    let said = String::from_utf8_lossy(&out.stdout).into_owned();
    assert!(said.contains("second"), "the approval covers this login: {out:?}");
    assert!(!said.contains("from-there"), "the far end logged in with the key");
    let asked = asked.expect("a login from the far end is asked");
    assert!(sign_request(&asked).forwarded && sign_request(&asked).always_ask);
}

#[test]
fn approvals_never_reach_the_far_end_of_a_server_with_an_ed25519_key() {
    an_approval_stays_on_this_side("ed25519", &["-t", "ed25519"], false);
}

#[test]
fn approvals_never_reach_the_far_end_of_a_server_with_an_rsa_key() {
    an_approval_stays_on_this_side("rsa", &["-t", "rsa", "-b", "2048"], false);
}

#[test]
fn approvals_never_reach_the_far_end_of_a_server_with_an_ecdsa_key() {
    for bits in ["256", "384", "521"] {
        an_approval_stays_on_this_side(&format!("ecdsa{bits}"), &["-t", "ecdsa", "-b", bits], false);
    }
}

#[test]
fn approvals_never_reach_the_far_end_of_a_server_with_a_certificate() {
    an_approval_stays_on_this_side("cert", &["-t", "ed25519"], true);
}

#[test]
fn approvals_never_reach_the_far_end_of_a_server_with_a_post_quantum_key() {
    if openssh_knows_post_quantum_keys() {
        an_approval_stays_on_this_side("mldsa", &["-t", "mldsa44-ed25519"], false);
    }
}

/// The server accepts what the agent signs, whatever the kind of key (Ed25519 is in every other test here).
#[test]
fn openssh_logs_in_with_every_other_kind_of_key() {
    for kind in KeyGenType::ALL {
        if kind == KeyGenType::Ed25519 || (kind == KeyGenType::PostQuantum && !openssh_knows_post_quantum_keys()) {
            continue;
        }
        // not just the kind: macOS takes `Rsa` and the `rsa` of the test above for one directory
        let name = format!("client-{kind:?}");
        let Some(server) = Setup::start(&name, kind, &["-t", "ed25519"], false) else {
            return;
        };
        let person = approves(&server.agent);
        let out = server.ssh(false, "echo logged-in");
        let asked = person.asked();
        server.logged_in(&out, "logged-in");
        let asked = asked.expect("the agent asked before signing");
        assert_eq!(shown_fingerprint(&asked), Some(server.fingerprint()), "{kind:?}");
    }
}

#[test]
fn openssh_signs_in_with_a_key_limited_to_the_server_and_not_with_one_limited_to_another() {
    let Some(server) = Setup::start("limited", KeyGenType::Ed25519, &["-t", "ed25519"], false) else {
        return;
    };
    let limit = |to: &str| {
        let servers = Some(vec![to.to_string()]);
        server
            .agent
            .with(|s| s.keys.iter_mut().for_each(|k| k.servers.clone_from(&servers)));
    };
    limit("SHA256:another");
    let nobody = declines(&server.agent);
    assert!(!server.ssh(false, "echo logged-in").status.success());
    assert!(nobody.asked().is_none(), "the key was not even offered");
    limit(&server.fingerprint());
    let _person = approves(&server.agent);
    server.logged_in(&server.ssh(false, "echo logged-in"), "logged-in");
}
