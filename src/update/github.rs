//! Asking GitHub for the latest release, and fetching its files over HTTPS with the system's `curl`.
//!
//! Everything GitHub answers is untrusted: the release JSON only says where to look. What gets installed is decided by
//! the signature (`verify`), never by this answer.

use super::{Release, Version};
use serde::Deserialize;
use std::io::Read;
use std::path::PathBuf;
use std::process::{Command, Stdio};

/// The repository releases come from.
const LATEST: &str = "https://api.github.com/repos/gippo-ai/scrigno/releases/latest";
/// Every file of a release is downloaded from under this address (GitHub then redirects to its file host).
const DOWNLOADS: &str = "https://github.com/gippo-ai/scrigno/releases/download/";
/// The release page shown to the person.
const PAGES: &str = "https://github.com/gippo-ai/scrigno/releases/tag/";
/// The largest release JSON read: release notes included, a real one is a few kilobytes.
const MAX_JSON: u64 = 1 << 20;
/// Release notes shown at most this long.
const MAX_NOTES: usize = 20_000;

#[derive(Deserialize)]
struct ApiRelease {
    tag_name: String,
    #[serde(default)]
    body: Option<String>,
    #[serde(default)]
    draft: bool,
    #[serde(default)]
    prerelease: bool,
    #[serde(default)]
    assets: Vec<ApiAsset>,
}

#[derive(Deserialize)]
struct ApiAsset {
    name: String,
    browser_download_url: String,
    size: u64,
}

/// The release `json` describes, if it is newer than `current` and has every file `target` needs. An older or equal
/// release is `Ok(None)`; a newer one that lacks its signature or its archive is an error, so the person hears of it.
pub(super) fn parse_latest(json: &[u8], current: Version, target: &str) -> Result<Option<Release>, String> {
    let unreadable = || {
        t!(
            "GitHub's answer could not be read.",
            "La risposta di GitHub non è leggibile."
        )
        .to_string()
    };
    let r: ApiRelease = serde_json::from_slice(json).map_err(|_| unreadable())?;
    let version = Version::parse(&r.tag_name).ok_or_else(unreadable)?;
    if r.draft || r.prerelease || version <= current {
        return Ok(None);
    }
    let file = |name: &str| -> Result<(String, u64), String> {
        let a = r.assets.iter().find(|a| a.name == name).ok_or_else(|| {
            tf!(
                "Version {version} is out, but it has no file \"{name}\": it cannot be installed from here.",
                "È uscita la versione {version}, ma non ha il file \"{name}\": non si può installare da qui."
            )
        })?;
        // the address must be this repository's download of this tag: the JSON cannot send the download elsewhere
        let expected = format!("{DOWNLOADS}v{version}/{name}");
        if a.browser_download_url != expected {
            return Err(unreadable());
        }
        Ok((expected, a.size))
    };
    let archive_name = super::archive_name(version, target);
    let (archive_url, archive_size) = file(&archive_name)?;
    let (sums_url, _) = file("SHA256SUMS")?;
    let (sig_url, _) = file("SHA256SUMS.minisig")?;
    let notes = r.body.unwrap_or_default();
    let notes: String = notes.chars().take(MAX_NOTES).collect();
    Ok(Some(Release {
        version,
        notes,
        page: format!("{PAGES}v{version}"),
        archive_name,
        archive_url,
        archive_size,
        sums_url,
        sig_url,
    }))
}

/// The system's `curl`, by absolute path: the one the operating system ships (Windows 10 and later, macOS) or the
/// distribution installs. Its TLS uses the system's trust store, proxies and certificate settings.
fn curl() -> Option<PathBuf> {
    #[cfg(windows)]
    let candidates: Vec<PathBuf> = std::env::var_os("SystemRoot")
        .map(|root| vec![PathBuf::from(root).join("System32").join("curl.exe")])
        .unwrap_or_default();
    #[cfg(not(windows))]
    let candidates: Vec<PathBuf> = ["/usr/bin/curl", "/bin/curl", "/usr/local/bin/curl"]
        .iter()
        .map(PathBuf::from)
        .collect();
    candidates.into_iter().find(|p| p.is_file())
}

/// The arguments for one download of `url`. `--disable` must come first: it stops curl reading a `.curlrc` that could
/// change where or how it connects.
fn curl_args(url: &str, limit: u64) -> Vec<String> {
    let mut args: Vec<String> = [
        "--disable",
        // HTTPS only, redirects included (GitHub sends downloads on to its file host)
        "--proto",
        "=https",
        "--proto-redir",
        "=https",
        "--tlsv1.2",
        "--location",
        "--max-redirs",
        "5",
        "--fail",
        "--silent",
        "--connect-timeout",
        "20",
        "--max-time",
        "600",
        "--user-agent",
        // a generic name: GitHub's API asks for one, and nothing about this person goes with it
        concat!("Scrigno/", env!("CARGO_PKG_VERSION")),
    ]
    .iter()
    .map(|s| s.to_string())
    .collect();
    args.extend(["--max-filesize".into(), limit.to_string()]);
    if url.starts_with("https://api.github.com/") {
        args.extend(["--header".into(), "Accept: application/vnd.github+json".into()]);
    }
    args.extend(["--url".into(), url.into()]);
    args
}

fn unreachable() -> String {
    t!(
        "GitHub could not be reached. Check the connection and try again.",
        "Non è stato possibile contattare GitHub. Controlla la connessione e riprova."
    )
    .to_string()
}

/// Fetches `url` (always one of this module's HTTPS addresses), at most `limit` bytes, calling `progress(read, 0)` as
/// it goes. The system's `curl` does the transfer: no TLS or certificate code is built into Scrigno, and trust in what
/// arrives comes from the release signature, not from the connection.
pub(super) fn fetch(url: &str, limit: u64, progress: &dyn Fn(u64, u64)) -> Result<Vec<u8>, String> {
    let curl = curl().ok_or_else(|| {
        t!(
            "Checking for updates needs the curl program, which was not found on this system.",
            "Per cercare aggiornamenti serve il programma curl, che non è presente su questo sistema."
        )
        .to_string()
    })?;
    let mut cmd = Command::new(curl);
    cmd.args(curl_args(url, limit))
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    #[cfg(windows)]
    {
        // no console window flashing up behind the app
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    let mut child = cmd.spawn().map_err(|_| unreachable())?;
    let mut out = Vec::new();
    let read = child.stdout.take().map(|stdout| {
        let mut stdout = stdout.take(limit + 1);
        let mut buf = vec![0u8; 64 * 1024];
        loop {
            match stdout.read(&mut buf) {
                Ok(0) => return Ok(()),
                Ok(n) => {
                    out.extend_from_slice(&buf[..n]);
                    progress(out.len() as u64, 0);
                }
                Err(e) => return Err(e),
            }
        }
    });
    let too_large = out.len() as u64 > limit;
    if too_large {
        let _ = child.kill();
    }
    let status = child.wait().map_err(|_| unreachable())?;
    if too_large || status.code() == Some(63) {
        return Err(t!(
            "The download is larger than expected and was stopped.",
            "Il download è più grande del previsto ed è stato interrotto."
        )
        .to_string());
    }
    if !matches!(read, Some(Ok(()))) || !status.success() {
        // 22: the server answered with an error (`--fail`); anything else is the connection
        return Err(if status.code() == Some(22) {
            t!(
                "GitHub answered with an error. Try again later.",
                "GitHub ha risposto con un errore. Riprova più tardi."
            )
            .to_string()
        } else {
            unreachable()
        });
    }
    Ok(out)
}

/// The latest release, if newer than `current` (one HTTPS request to GitHub's API).
pub(super) fn latest(current: Version, target: &str) -> Result<Option<Release>, String> {
    let json = fetch(LATEST, MAX_JSON, &|_, _| {})?;
    parse_latest(&json, current, target)
}

#[cfg(test)]
mod tests {
    use super::*;

    const T: &str = "aarch64-apple-darwin";

    fn json(tag: &str, names: &[&str]) -> String {
        let assets: Vec<String> = names
            .iter()
            .map(|n| format!(r#"{{"name":"{n}","size":42,"browser_download_url":"{DOWNLOADS}{tag}/{n}"}}"#))
            .collect();
        format!(
            r#"{{"tag_name":"{tag}","body":"Notes","draft":false,"prerelease":false,"assets":[{}]}}"#,
            assets.join(",")
        )
    }

    fn v(s: &str) -> Version {
        Version::parse(s).unwrap()
    }

    const ALL: &[&str] = &[
        "scrigno-v1.0.0-aarch64-apple-darwin.tar.gz",
        "SHA256SUMS",
        "SHA256SUMS.minisig",
    ];

    #[test]
    fn a_newer_complete_release_is_offered() {
        let r = parse_latest(json("v1.0.0", ALL).as_bytes(), v("0.5.0"), T)
            .unwrap()
            .unwrap();
        assert_eq!(r.version, v("1.0.0"));
        assert_eq!(r.archive_name, "scrigno-v1.0.0-aarch64-apple-darwin.tar.gz");
        assert_eq!(
            r.archive_url,
            format!("{DOWNLOADS}v1.0.0/scrigno-v1.0.0-aarch64-apple-darwin.tar.gz")
        );
        assert_eq!(r.archive_size, 42);
        assert_eq!(r.notes, "Notes");
        assert_eq!(r.page, "https://github.com/gippo-ai/scrigno/releases/tag/v1.0.0");
    }

    #[test]
    fn the_same_or_an_older_release_is_no_update() {
        assert_eq!(
            parse_latest(json("v1.0.0", ALL).as_bytes(), v("1.0.0"), T).unwrap(),
            None
        );
        assert_eq!(
            parse_latest(json("v1.0.0", ALL).as_bytes(), v("1.0.1"), T).unwrap(),
            None
        );
    }

    #[test]
    fn a_newer_release_without_its_signature_or_archive_is_an_error() {
        let unsigned = &ALL[..2];
        assert!(parse_latest(json("v1.0.0", unsigned).as_bytes(), v("0.5.0"), T).is_err());
        let other_target = &[
            "scrigno-v1.0.0-x86_64-apple-darwin.tar.gz",
            "SHA256SUMS",
            "SHA256SUMS.minisig",
        ];
        assert!(parse_latest(json("v1.0.0", other_target).as_bytes(), v("0.5.0"), T).is_err());
    }

    #[test]
    fn a_download_address_elsewhere_is_refused() {
        let elsewhere = json("v1.0.0", ALL).replace(DOWNLOADS, "https://example.com/releases/download/");
        assert!(parse_latest(elsewhere.as_bytes(), v("0.5.0"), T).is_err());
        // another tag of the same repository is not this release's file either
        let other_tag = json("v1.0.0", ALL).replace(&format!("{DOWNLOADS}v1.0.0/"), &format!("{DOWNLOADS}v0.1.0/"));
        assert!(parse_latest(other_tag.as_bytes(), v("0.5.0"), T).is_err());
    }

    #[test]
    fn drafts_pre_releases_and_odd_tags_are_not_updates() {
        let draft = json("v1.0.0", ALL).replace(r#""draft":false"#, r#""draft":true"#);
        assert_eq!(parse_latest(draft.as_bytes(), v("0.5.0"), T).unwrap(), None);
        let pre = json("v1.0.0", ALL).replace(r#""prerelease":false"#, r#""prerelease":true"#);
        assert_eq!(parse_latest(pre.as_bytes(), v("0.5.0"), T).unwrap(), None);
        assert!(parse_latest(json("v1.0.0-rc.1", ALL).as_bytes(), v("0.5.0"), T).is_err());
        assert!(parse_latest(b"not json", v("0.5.0"), T).is_err());
    }

    #[test]
    fn long_notes_are_cut() {
        let long = json("v1.0.0", ALL).replace(
            r#""body":"Notes""#,
            &format!(r#""body":"{}""#, "a".repeat(MAX_NOTES + 5)),
        );
        let r = parse_latest(long.as_bytes(), v("0.5.0"), T).unwrap().unwrap();
        assert_eq!(r.notes.chars().count(), MAX_NOTES);
    }

    /// Talks to the real GitHub: `cargo test --locked real_github -- --ignored`.
    #[test]
    #[ignore = "uses the network"]
    fn real_github_answers_about_the_latest_release() {
        match latest(v("0.0.1"), T) {
            Ok(Some(r)) => assert!(r.version > v("0.0.1")),
            // releases made before signing have no SHA256SUMS.minisig: that must be the reason, not the network
            Err(e) => assert!(e.contains("SHA256SUMS.minisig"), "{e}"),
            Ok(None) => panic!("a release exists"),
        }
        assert_eq!(latest(v("999.0.0"), T), Ok(None));
    }

    #[test]
    fn curl_reads_no_config_and_speaks_only_https() {
        let args = curl_args(LATEST, MAX_JSON);
        assert_eq!(args[0], "--disable", "must be the first argument");
        let joined = args.join(" ");
        assert!(joined.contains("--proto =https --proto-redir =https"));
        assert!(joined.contains("--fail"));
        assert!(joined.ends_with(&format!("--url {LATEST}")));
        assert!(joined.contains("Accept: application/vnd.github+json"));
        let download = curl_args(&format!("{DOWNLOADS}v1.0.0/SHA256SUMS"), 10).join(" ");
        assert!(!download.contains("Accept:"), "downloads take what the file host sends");
        assert!(download.contains("--max-filesize 10"));
    }

    mod hostile_input {
        use super::*;
        use proptest::prelude::*;

        proptest! {
            #[test]
            fn any_answer_is_read_without_panicking(bytes in proptest::collection::vec(any::<u8>(), 0..400)) {
                let _ = parse_latest(&bytes, v("0.5.0"), T);
            }

            #[test]
            fn any_tag_and_names_are_read_without_panicking(tag in ".{0,20}", name in ".{0,40}") {
                let j = serde_json::json!({"tag_name": tag, "assets": [{"name": name, "size": 1, "browser_download_url": name}]});
                let _ = parse_latest(j.to_string().as_bytes(), v("0.5.0"), T);
            }
        }
    }
}
