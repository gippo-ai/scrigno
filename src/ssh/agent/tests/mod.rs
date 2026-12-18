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

/// End to end with the system's OpenSSH tools: list keys, then sign after approval.
#[test]
fn openssh_tools_talk_to_agent() {
    if std::process::Command::new("ssh-add").arg("-h").output().is_err() {
        return;
    }
    let home = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("target/agent-test");
    let _ = std::fs::create_dir_all(&home);
    // SAFETY: test-only. Other tests in this binary use their own directories and do not read the environment
    // while this one sets it (see the SCRIGNO_HOME gotcha in CLAUDE.md).
    unsafe { std::env::set_var("SCRIGNO_HOME", &home) };
    for kind in [crate::vault::KeyGenType::Ed25519, crate::vault::KeyGenType::Rsa] {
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
        let out = std::process::Command::new("ssh-add")
            .arg("-l")
            .env("SSH_AUTH_SOCK", &sock)
            .output()
            .unwrap();
        let listed = String::from_utf8_lossy(&out.stdout).to_string();
        assert!(listed.contains(&ssh.fingerprint), "ssh-add -l said: {listed}");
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
        let out = std::process::Command::new("ssh-keygen")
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
        let v = std::process::Command::new("ssh-keygen")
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
#[cfg(unix)]
mod sshd;
mod transport;
