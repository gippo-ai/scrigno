//! User preferences saved inside the vault, with their defaults.

use crate::generator::GeneratorSettings;
use serde::{Deserialize, Serialize};
use std::time::Duration;

/// The kinds of SSH key that can be generated.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum KeyGenType {
    Ed25519,
    /// Ed25519 and ML-DSA-44 together (`ssh-mldsa44-ed25519`).
    PostQuantum,
    EcdsaP256,
    EcdsaP384,
    Rsa,
}

impl KeyGenType {
    pub const ALL: [KeyGenType; 5] = [
        KeyGenType::Ed25519,
        KeyGenType::PostQuantum,
        KeyGenType::EcdsaP256,
        KeyGenType::EcdsaP384,
        KeyGenType::Rsa,
    ];

    pub fn label(self) -> &'static str {
        match self {
            KeyGenType::Ed25519 => "Ed25519",
            KeyGenType::PostQuantum => "Post-quantum (Ed25519 + ML-DSA)",
            KeyGenType::EcdsaP256 => "ECDSA P-256",
            KeyGenType::EcdsaP384 => "ECDSA P-384",
            KeyGenType::Rsa => "RSA",
        }
    }

    /// When to choose it, in one sentence or two.
    pub fn hint(self) -> &'static str {
        match self {
            KeyGenType::Ed25519 => t!(
                "Ed25519 is modern, fast and compact: recommended for most services.",
                "Ed25519 è moderna, veloce e compatta: consigliata per la maggior parte dei servizi."
            ),
            KeyGenType::PostQuantum => t!(
                "Also resists a future quantum computer. It needs OpenSSH 10.6 or later here and on the server: check that the service accepts it.",
                "Resiste anche a un futuro computer quantistico. Richiede OpenSSH 10.6 o successivo qui e sul server: verifica che il servizio la accetti."
            ),
            KeyGenType::EcdsaP256 | KeyGenType::EcdsaP384 => t!(
                "For services and company rules that ask for a NIST curve. Otherwise prefer Ed25519.",
                "Per i servizi e le regole aziendali che chiedono una curva NIST. Altrimenti preferisci Ed25519."
            ),
            KeyGenType::Rsa => t!(
                "RSA works with older servers too. More bits = safer but slower.",
                "RSA è compatibile anche con server più vecchi. Più bit = più sicura ma più lenta."
            ),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// Idle minutes before locking: default 10, -1 never, 0 at once, above 20160 the lock
    /// uses 600 s (a value that large is a mistake, not a wish never to lock).
    pub autolock_minutes: i64,
    /// Clear the clipboard after a copy: on unless turned off; the delay is fixed at 90 s.
    pub clear_clipboard: bool,
    /// Lock when the computer wakes from sleep (noticed by the clocks, so it needs the app to be running).
    pub lock_on_sleep: bool,
    /// Lock when the person locks the screen, or switches to another user.
    pub lock_with_screen: bool,
    /// Keep the window out of screenshots, recordings and screen sharing. Only Windows can (`CAPTURE_PROTECTION`).
    pub hide_from_capture: bool,
    pub reveal_passwords: bool,
    pub generator: GeneratorSettings,
    pub ssh_agent_enabled: bool,
    /// Saved under a new name since it has more than two values: a version that knows only those would refuse the whole
    /// vault over a value it cannot read, while a name it does not know is skipped.
    #[serde(rename = "new_key_type", alias = "keygen_type")]
    pub keygen_type: KeyGenType,
    pub rsa_bits: u32,
    pub approval_duration: ApprovalDuration,
    pub approval_model: AuthModel,
    /// Let the agent answer RSA requests that ask for the legacy `ssh-rsa` (SHA-1) signature, for servers too old
    /// for `rsa-sha2-*`. Off: such requests are refused, as current OpenSSH servers and clients already do.
    pub allow_sha1_rsa: bool,
    /// Serve the command line (`scrigno read`, `scrigno run`) over a local socket while unlocked. Off by default:
    /// nothing listens until it is switched on, and even then only items that have command-line access enabled
    /// are visible to it.
    pub cli_enabled: bool,
    /// Fill logins in the browser when the person asks for it there. Off by default: nothing listens until it is on.
    pub browser_enabled: bool,
    /// Keep verified copies of the (sealed) vault file in `backup_dir`: when something changed, at lock and at quit.
    pub backup_enabled: bool,
    /// Where the copies go: another disk, or a cloud-synced folder (the file is sealed, so this is safe).
    pub backup_dir: String,
    /// How many copies are kept; older ones are deleted.
    pub backup_keep: usize,
    /// Path of a leaked-password hash list to check against, offline (see `breach`). Empty: no check.
    pub breach_file: String,
}

/// Clipboard clear delay: long enough to paste into a slow login page, short enough not to linger.
pub const CLIPBOARD_CLEAR_SECS: u64 = 90;
/// Longest idle setting honoured, in minutes; beyond it the lock uses 600 s.
pub const AUTOLOCK_MAX_MINUTES: i64 = 20160;

/// Whether this system can keep a window out of screen captures. macOS has a setting for it too, but it was not shown to
/// hold against every way of capturing the screen, and Linux has none, so nothing is promised there.
pub const CAPTURE_PROTECTION: bool = cfg!(windows);

impl Settings {
    /// Seconds of inactivity before locking, or None for never.
    pub fn autolock_secs(&self) -> Option<u64> {
        let m = self.autolock_minutes;
        if m < 0 {
            None
        } else if m > AUTOLOCK_MAX_MINUTES {
            Some(600)
        } else {
            Some(m as u64 * 60)
        }
    }
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            autolock_minutes: 10,
            clear_clipboard: true,
            lock_on_sleep: true,
            lock_with_screen: true,
            hide_from_capture: true,
            reveal_passwords: false,
            generator: GeneratorSettings::default(),
            ssh_agent_enabled: true,
            keygen_type: KeyGenType::Ed25519,
            rsa_bits: 2048,
            approval_duration: ApprovalDuration::UntilLock,
            approval_model: AuthModel::ApplicationAndTerminalSession,
            allow_sha1_rsa: false,
            cli_enabled: false,
            browser_enabled: false,
            backup_enabled: false,
            backup_dir: String::new(),
            backup_keep: 10,
            breach_file: String::new(),
        }
    }
}

// ---------------------------------------------------------------- SSH approvals

/// How long an SSH approval is remembered.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum ApprovalDuration {
    UntilLock,
    Hours4,
    Hours12,
    Hours24,
    UntilQuit,
}

impl ApprovalDuration {
    pub const ALL: [ApprovalDuration; 5] = [
        ApprovalDuration::UntilLock,
        ApprovalDuration::Hours4,
        ApprovalDuration::Hours12,
        ApprovalDuration::Hours24,
        ApprovalDuration::UntilQuit,
    ];
    pub fn label(self) -> &'static str {
        match self {
            ApprovalDuration::UntilLock => t!("until Scrigno locks", "fino al blocco di Scrigno"),
            ApprovalDuration::Hours4 => t!("for 4 hours", "per 4 ore"),
            ApprovalDuration::Hours12 => t!("for 12 hours", "per 12 ore"),
            ApprovalDuration::Hours24 => t!("for 24 hours", "per 24 ore"),
            ApprovalDuration::UntilQuit => t!("until Scrigno quits", "fino alla chiusura di Scrigno"),
        }
    }
    /// When an approval given now expires, for the timed durations.
    pub fn ttl(self) -> Option<Duration> {
        let h = match self {
            ApprovalDuration::Hours4 => 4,
            ApprovalDuration::Hours12 => 12,
            ApprovalDuration::Hours24 => 24,
            _ => return None,
        };
        Some(Duration::from_secs(h * 3600))
    }
}

/// Who one approval covers: by default the application in one terminal session, so another terminal asks again. Windows has
/// no terminal sessions to tell apart: there it is the application in one Windows (logon) session, and the label says so.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize, Default)]
pub enum AuthModel {
    #[default]
    ApplicationAndTerminalSession,
    Application,
}

impl AuthModel {
    pub fn label(self) -> &'static str {
        match self {
            AuthModel::ApplicationAndTerminalSession if cfg!(windows) => {
                t!(
                    "each new application and Windows session",
                    "ogni nuova applicazione e sessione di Windows"
                )
            }
            AuthModel::ApplicationAndTerminalSession => {
                t!(
                    "each new application and terminal session",
                    "ogni nuova applicazione e sessione del terminale"
                )
            }
            AuthModel::Application => t!("each new application", "ogni nuova applicazione"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The kinds of key the first versions could store under `keygen_type`. Any other value there makes them refuse the
    /// whole vault, so it must never be written under that name.
    #[test]
    fn the_kind_of_new_keys_is_read_from_old_vaults_and_never_breaks_an_old_version() {
        let old: Settings = serde_json::from_str(r#"{"keygen_type":"Rsa"}"#).unwrap();
        assert_eq!(old.keygen_type, KeyGenType::Rsa);
        for kind in KeyGenType::ALL {
            let settings = Settings {
                keygen_type: kind,
                ..Settings::default()
            };
            let saved = serde_json::to_value(&settings).unwrap();
            assert!(saved.get("keygen_type").is_none(), "{saved}");
            assert_eq!(serde_json::from_value::<Settings>(saved).unwrap(), settings);
        }
    }
}
