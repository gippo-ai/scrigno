//! Agent tests: configuration, the run against OpenSSH's own tools, and the submodules for the rest.

use super::*;
use crate::vault::{Category, Item, VaultData};

#[test]
fn config_selects_vault_keys() {
    let mut d = VaultData::new("a@b.c");
    let v = d.vaults[0].id.clone();
    let mut i = Item::new(Category::SshKey, &v);
    i.title = "k".into();
    i.ssh = Some(crate::ssh::keys::generate(crate::vault::KeyGenType::Ed25519, 0, "k").unwrap());
    d.items.push(i);
    assert_eq!(select_keys(&d, &default_config(&d)).len(), 1);
    assert_eq!(select_keys(&d, "[[ssh-keys]]\nvault = \"Altro\"\n").len(), 0);
    assert!(validate_config("[[ssh-keys]\n").is_err());
}

#[test]
fn the_default_config_names_the_first_vault_whatever_it_is_called() {
    let mut d = VaultData::new("a@b.c");
    let v = d.vaults[0].id.clone();
    let mut i = Item::new(Category::SshKey, &v);
    i.ssh = Some(crate::ssh::keys::generate(crate::vault::KeyGenType::Ed25519, 0, "k").unwrap());
    d.items.push(i);
    // an account made in Italian, and a name that needs escaping in TOML
    for name in ["Personale", "Mie \"chiavi\" \\ casa", "a\nb"] {
        d.vaults[0].name = name.into();
        let text = default_config(&d);
        assert_eq!(validate_config(&text), Ok(1), "{text}");
        assert_eq!(select_keys(&d, &text).len(), 1, "{text}");
    }
}

/// The OpenSSH tool called `name`, or `None` when it is missing (the test then skips itself). On Windows that is the
/// one Windows ships, never one that comes with another program (Git for Windows has its own, which cannot reach a pipe).
/// `SCRIGNO_TEST_OPENSSH=<prefix>` uses the OpenSSH installed there instead, to test with a newer one than the system's.
fn openssh(name: &str) -> Option<std::path::PathBuf> {
    if let Some(prefix) = std::env::var_os("SCRIGNO_TEST_OPENSSH") {
        let dir = if name == "sshd" { "sbin" } else { "bin" };
        let tool = std::path::PathBuf::from(prefix).join(dir).join(name);
        assert!(tool.exists(), "SCRIGNO_TEST_OPENSSH has no {}", tool.display());
        return Some(tool);
    }
    if name == "sshd" {
        let tool = std::path::PathBuf::from("/usr/sbin/sshd");
        return tool.exists().then_some(tool);
    }
    if cfg!(windows) {
        let root = std::env::var_os("SystemRoot")?;
        let tool = std::path::PathBuf::from(root)
            .join("System32")
            .join("OpenSSH")
            .join(format!("{name}.exe"));
        return tool.exists().then_some(tool);
    }
    std::process::Command::new(name)
        .arg("-h")
        .output()
        .ok()
        .map(|_| std::path::PathBuf::from(name))
}

/// Whether the installed OpenSSH knows the post-quantum keys (10.6 and later do). Says so when it does not.
fn openssh_knows_post_quantum_keys() -> bool {
    let known = openssh("ssh")
        .and_then(|ssh| std::process::Command::new(ssh).args(["-Q", "key"]).output().ok())
        .is_some_and(|out| {
            String::from_utf8_lossy(&out.stdout)
                .lines()
                .any(|l| l == "ssh-mldsa44-ed25519")
        });
    if !known {
        eprintln!("skipped for post-quantum keys: needs OpenSSH 10.6 (see SCRIGNO_TEST_OPENSSH)");
    }
    known
}

/// End to end with the system's OpenSSH tools: list keys, then sign after approval.
#[test]
fn openssh_tools_talk_to_agent() {
    let (Some(ssh_add), Some(ssh_keygen)) = (openssh("ssh-add"), openssh("ssh-keygen")) else {
        // on CI the tools are there on every platform, and a green run must mean this test ran
        assert!(std::env::var_os("CI").is_none(), "the OpenSSH tools are missing on CI");
        return;
    };
    let home = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("target/agent-test");
    let _ = std::fs::create_dir_all(&home);
    // SAFETY: test-only. Other tests in this binary use their own directories and do not read the environment
    // while this one sets it (see the SCRIGNO_HOME gotcha in CLAUDE.md).
    unsafe { std::env::set_var("SCRIGNO_HOME", &home) };
    for kind in crate::vault::KeyGenType::ALL {
        if kind == crate::vault::KeyGenType::PostQuantum && !openssh_knows_post_quantum_keys() {
            continue;
        }
        let mut d = VaultData::new("t");
        let v = d.vaults[0].id.clone();
        let mut i = Item::new(Category::SshKey, &v);
        i.title = "prova".into();
        let ssh = crate::ssh::keys::generate(kind, 2048, "prova").unwrap();
        i.ssh = Some(ssh.clone());
        d.items.push(i);
        let agent = Agent::default();
        agent.start();
        agent.set_unlocked(true, select_keys(&d, &default_config(&d)));
        let sock = socket_path();
        let out = std::process::Command::new(&ssh_add)
            .arg("-l")
            .env("SSH_AUTH_SOCK", &sock)
            .output()
            .unwrap();
        let listed = String::from_utf8_lossy(&out.stdout).to_string();
        assert!(
            listed.contains(&ssh.fingerprint),
            "{} -l with SSH_AUTH_SOCK={} said: {listed} {} ({})",
            ssh_add.display(),
            sock.display(),
            String::from_utf8_lossy(&out.stderr),
            out.status
        );
        // approve the request as soon as it shows up
        let a2 = agent.clone();
        let approver = std::thread::spawn(move || {
            for _ in 0..200 {
                if let Some(id) = a2.with(|s| s.pending.first().map(|p| p.id)) {
                    a2.decide(id, true, ApprovalDuration::UntilLock, false);
                    return true;
                }
                std::thread::sleep(Duration::from_millis(25));
            }
            false
        });
        let pubfile = home.join("prova.pub");
        let msg = home.join("msg.txt");
        std::fs::write(&pubfile, format!("{}\n", ssh.public_key)).unwrap();
        std::fs::write(&msg, "ciao").unwrap();
        let _ = std::fs::remove_file(home.join("msg.txt.sig"));
        let out = std::process::Command::new(&ssh_keygen)
            .args(["-Y", "sign", "-n", "file", "-f"])
            .arg(&pubfile)
            .arg(&msg)
            .env("SSH_AUTH_SOCK", &sock)
            .output()
            .unwrap();
        assert!(approver.join().unwrap(), "no approval request arrived");
        assert!(
            out.status.success(),
            "ssh-keygen: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        // verify the signature with OpenSSH
        let signers = home.join("allowed");
        std::fs::write(&signers, format!("t@t {}\n", ssh.public_key)).unwrap();
        let v = std::process::Command::new(&ssh_keygen)
            .args(["-Y", "verify", "-n", "file", "-I", "t@t", "-f"])
            .arg(&signers)
            .arg("-s")
            .arg(home.join("msg.txt.sig"))
            .stdin(std::fs::File::open(&msg).unwrap())
            .output()
            .unwrap();
        assert!(v.status.success(), "verify: {}", String::from_utf8_lossy(&v.stderr));
        assert_eq!(agent.with(|s| s.activity.len()), 1);
        agent.stop();
    }
}

mod approvals;
mod behaviour;
mod hostile;
mod limits;
#[cfg(unix)]
mod sshd;
mod transport;
