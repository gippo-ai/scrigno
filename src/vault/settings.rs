//! User preferences saved inside the vault, with their defaults.

use crate::generator::GeneratorSettings;
use serde::{Deserialize, Serialize};
use std::time::Duration;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum KeyGenType {
    Ed25519,
    Rsa,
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
