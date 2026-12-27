//! In-app updates from the GitHub releases, only when the person asks (or once a day if they turned that on).
//!
//! Trust does not come from the network. The release job signs `SHA256SUMS` with a key whose public half is compiled
//! into this program (`verify::TRUSTED_KEYS`), naming the version in the signed comment; `SHA256SUMS` gives the hash of
//! each archive. HTTPS only carries bytes: a changed file, another version's signature or an older release is refused,
//! and nothing on disk changes until the program inside the archive has passed every check. This module does not touch
//! the vault, and makes no connection unless `check` or `download_and_install` is called.

mod archive;
#[cfg(fuzzing)]
pub mod fuzz;
mod github;
mod install;
mod verify;
mod version;

pub use install::{AFTER_UPDATE, Installed, relaunch};
pub use version::Version;

/// The largest archive downloaded (today's are 7 to 8 MB).
const MAX_ARCHIVE: u64 = 300 << 20;
/// `SHA256SUMS` and its signature are a few hundred bytes.
const MAX_SMALL: u64 = 64 << 10;

/// A newer release, as GitHub described it (not yet verified: nothing in it is trusted until `download_and_install`).
#[derive(Clone, Debug, PartialEq)]
pub struct Release {
    pub version: Version,
    /// The release notes, cut to a sane length. Untrusted text: show it through `textsafe`.
    pub notes: String,
    /// The release page on GitHub.
    pub page: String,
    archive_name: String,
    archive_url: String,
    /// What GitHub says the archive weighs, for the progress bar.
    pub archive_size: u64,
    sums_url: String,
    sig_url: String,
}

impl Release {
    /// A made-up release to draw the update window with (`--screenshot --view update`); it cannot be installed.
    pub fn sample() -> Release {
        let version = Version::current().next_minor();
        Release {
            version,
            notes: t!(
                "### Features\n\n* check for updates from the settings, and install them after verifying the release \
                 signature\n\n### Bug Fixes\n\n* **ui:** keep dialogs above the dimmed page",
                "### Funzionalità\n\n* cerca gli aggiornamenti dalle impostazioni e installali dopo aver verificato la \
                 firma della release\n\n### Correzioni\n\n* **ui:** le finestre restano sopra la pagina oscurata"
            )
            .to_string(),
            page: format!("https://github.com/gippo-ai/scrigno/releases/tag/v{version}"),
            archive_name: String::new(),
            archive_url: String::new(),
            archive_size: 0,
            sums_url: String::new(),
            sig_url: String::new(),
        }
    }
}

/// The release target this program was built for, if releases are made for it.
pub fn target() -> Option<&'static str> {
    if cfg!(all(target_os = "macos", target_arch = "aarch64")) {
        Some("aarch64-apple-darwin")
    } else if cfg!(all(target_os = "macos", target_arch = "x86_64")) {
        Some("x86_64-apple-darwin")
    } else if cfg!(all(target_os = "linux", target_arch = "x86_64", target_env = "gnu")) {
        Some("x86_64-unknown-linux-gnu")
    } else if cfg!(all(target_os = "linux", target_arch = "aarch64", target_env = "gnu")) {
        Some("aarch64-unknown-linux-gnu")
    } else if cfg!(all(target_os = "windows", target_arch = "x86_64", target_env = "msvc")) {
        Some("x86_64-pc-windows-msvc")
    } else {
        None
    }
}

/// The archive name `scripts/package.py` gives a release for `target`.
fn archive_name(version: Version, target: &str) -> String {
    let ext = if target.contains("windows") { "zip" } else { "tar.gz" };
    format!("scrigno-v{version}-{target}.{ext}")
}

fn unsupported() -> String {
    t!(
        "Updates are not published for this system: build Scrigno from source.",
        "Per questo sistema non vengono pubblicati aggiornamenti: compila Scrigno dai sorgenti."
    )
    .to_string()
}

/// Asks GitHub for the latest release. `Ok(None)`: this is the latest version.
pub fn check() -> Result<Option<Release>, String> {
    let target = target().ok_or_else(unsupported)?;
    github::latest(Version::current(), target)
}

/// Downloads `release`, checks it and puts it in place of this program. `progress(read, total)` follows the archive.
/// Nothing is changed on disk unless every check passes.
pub fn download_and_install(release: &Release, progress: &dyn Fn(u64, u64)) -> Result<Installed, String> {
    let target = target().ok_or_else(unsupported)?;
    // the small signed files first: a release that does not verify costs no large download
    let sums = github::fetch(&release.sums_url, MAX_SMALL, &|_, _| {})?;
    let sig = github::fetch(&release.sig_url, MAX_SMALL, &|_, _| {})?;
    let archive = github::fetch(&release.archive_url, MAX_ARCHIVE, progress)?;
    let program = verified_program(&sums, &sig, &archive, release, target, verify::TRUSTED_KEYS)?;
    install::install(&program, release.version)
}

/// The program inside `archive`, if `sig` is a valid signature of `sums` by one of `keys` for this release and `sums`
/// lists the archive's hash.
fn verified_program(
    sums: &[u8],
    sig: &[u8],
    archive: &[u8],
    release: &Release,
    target: &str,
    keys: &[&str],
) -> Result<Vec<u8>, String> {
    let sig = std::str::from_utf8(sig).unwrap_or_default();
    verify::signed_sums(sums, sig, keys, release.version)?;
    // signed, so this text is the release job's
    let sums = std::str::from_utf8(sums).unwrap_or_default();
    let mismatch = || {
        t!(
            "The downloaded file does not match the signed checksum: it was not installed.",
            "Il file scaricato non corrisponde al checksum firmato: non è stato installato."
        )
        .to_string()
    };
    let expected = verify::listed_sha256(sums, &release.archive_name).ok_or_else(mismatch)?;
    if !verify::sha256_is(archive, &expected) {
        return Err(mismatch());
    }
    archive::program(archive, release.version, target)
}

#[cfg(test)]
mod tests {
    use super::*;
    use verify::tests::TEST_KEY;

    const T: &str = "aarch64-apple-darwin";
    const SUMS: &[u8] = include_bytes!("testdata/SHA256SUMS");
    const SIG: &[u8] = include_bytes!("testdata/SHA256SUMS.minisig");
    const ARCHIVE: &[u8] = include_bytes!("testdata/scrigno-v9.9.9-aarch64-apple-darwin.tar.gz");

    fn release(v: &str) -> Release {
        let version = Version::parse(v).unwrap();
        Release {
            version,
            notes: String::new(),
            page: String::new(),
            archive_name: archive_name(version, T),
            archive_url: String::new(),
            archive_size: 0,
            sums_url: String::new(),
            sig_url: String::new(),
        }
    }

    #[test]
    fn a_signed_release_yields_its_program() {
        let p = verified_program(SUMS, SIG, ARCHIVE, &release("9.9.9"), T, &[TEST_KEY]).unwrap();
        assert_eq!(p, b"#!/bin/sh\necho scrigno 9.9.9\n");
    }

    #[test]
    fn every_link_of_the_chain_is_checked() {
        let r = release("9.9.9");
        // the archive was changed
        let mut changed = ARCHIVE.to_vec();
        let last = changed.len() - 1;
        changed[last] ^= 1;
        assert!(verified_program(SUMS, SIG, &changed, &r, T, &[TEST_KEY]).is_err());
        // a key this program does not trust
        assert!(verified_program(SUMS, SIG, ARCHIVE, &r, T, verify::TRUSTED_KEYS).is_err());
        // presented as another version
        assert!(verified_program(SUMS, SIG, ARCHIVE, &release("9.9.10"), T, &[TEST_KEY]).is_err());
        // the archive of another target is not listed
        let mut other = r.clone();
        other.archive_name = archive_name(r.version, "x86_64-apple-darwin");
        assert!(verified_program(SUMS, SIG, ARCHIVE, &other, T, &[TEST_KEY]).is_err());
        // a listed file that does not hold this target's program
        let win = "x86_64-pc-windows-msvc";
        let mut listed = r.clone();
        listed.archive_name = archive_name(r.version, win);
        assert!(verified_program(SUMS, SIG, ARCHIVE, &listed, win, &[TEST_KEY]).is_err());
        assert!(verified_program(SUMS, b"\xff\xfe", ARCHIVE, &r, T, &[TEST_KEY]).is_err());
    }

    #[test]
    fn archive_names_follow_the_release_job() {
        let v = Version::parse("1.2.3").unwrap();
        assert_eq!(
            archive_name(v, "aarch64-apple-darwin"),
            "scrigno-v1.2.3-aarch64-apple-darwin.tar.gz"
        );
        assert_eq!(
            archive_name(v, "x86_64-pc-windows-msvc"),
            "scrigno-v1.2.3-x86_64-pc-windows-msvc.zip"
        );
        let package = include_str!("../../scripts/package.py");
        assert!(
            package.contains(r#"name = f"scrigno-v{version}-{target}""#),
            "package.py names archives otherwise"
        );
        // every target the release job builds has an update target here
        let workflow = include_str!("../../.github/workflows/release.yml");
        for t in [
            "aarch64-apple-darwin",
            "x86_64-apple-darwin",
            "x86_64-unknown-linux-gnu",
            "aarch64-unknown-linux-gnu",
            "x86_64-pc-windows-msvc",
        ] {
            assert!(workflow.contains(t), "{t}");
        }
    }

    #[test]
    fn this_build_knows_its_release_target() {
        if cfg!(any(
            target_os = "macos",
            target_os = "windows",
            all(
                target_os = "linux",
                any(target_arch = "x86_64", target_arch = "aarch64")
            )
        )) {
            assert!(target().is_some());
        }
    }
}
