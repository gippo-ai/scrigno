//! Copying a secret so it stays out of clipboard history, cloud clipboards and clipboard monitors.
//!
//! Each platform has its own marker for "this is sensitive": macOS pasteboard types that history tools
//! honour, Windows' history/cloud/monitoring exclusions, and the password-manager hint on Linux.
//! Applications that ignore the marker can still read the clipboard while the secret is on it, which is
//! why it is also cleared after a delay.

use arboard::Clipboard;

pub(super) fn set_secret(clipboard: &mut Clipboard, text: &str) -> Result<(), arboard::Error> {
    let set = clipboard.set();
    #[cfg(target_os = "macos")]
    let set = arboard::SetExtApple::exclude_from_history(set);
    #[cfg(windows)]
    let set = {
        use arboard::SetExtWindows;
        set.exclude_from_cloud()
            .exclude_from_history()
            .exclude_from_monitoring()
    };
    #[cfg(target_os = "linux")]
    let set = arboard::SetExtLinux::exclude_from_history(set);
    set.text(text.to_string())
}
