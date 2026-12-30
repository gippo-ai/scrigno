//! The extension itself, compiled into the program and written to a folder the person points the browser at.
//!
//! It therefore has the program's version and is covered by the signature of its release. The files are not secret.

use std::borrow::Cow;
use std::io;
use std::path::{Path, PathBuf};

macro_rules! files {
    ($($path:literal),* $(,)?) => {
        [$(($path, include_bytes!(concat!("../../extension/", $path)))),*]
    };
}

const FILES: &[(&str, &[u8])] = &files!(
    "manifest.json",
    "worker.js",
    "page.js",
    "details.js",
    "passkeys.js",
    "popup.html",
    "popup.css",
    "popup.js",
    "icons/16.png",
    "icons/32.png",
    "icons/48.png",
    "icons/128.png",
    "_locales/en/messages.json",
    "_locales/it/messages.json",
);

/// The folder in the data directory `data`.
pub fn dir(data: &Path) -> PathBuf {
    data.join("browser-extension")
}

/// The version a browser accepts: numbers and dots.
fn version() -> &'static str {
    let v = env!("CARGO_PKG_VERSION");
    v.split(['-', '+']).next().unwrap_or(v)
}

fn content(path: &str, bytes: &'static [u8]) -> Cow<'static, [u8]> {
    if path != "manifest.json" {
        return Cow::Borrowed(bytes);
    }
    let text = String::from_utf8_lossy(bytes);
    let own = format!("\"version\": \"{}\"", version());
    Cow::Owned(text.replacen("\"version\": \"0.0.0\"", &own, 1).into_bytes())
}

/// Write the extension into `dir`, only the files that differ from what this version holds.
pub fn write(dir: &Path) -> io::Result<()> {
    for (path, bytes) in FILES {
        let (to, bytes) = (dir.join(path), content(path, bytes));
        if std::fs::read(&to).is_ok_and(|now| now == *bytes) {
            continue;
        }
        std::fs::create_dir_all(to.parent().unwrap_or(dir))?;
        std::fs::write(&to, &bytes)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use base64::Engine;
    use sha2::Digest;

    fn manifest() -> serde_json::Value {
        let (path, bytes) = FILES[0];
        serde_json::from_slice(&content(path, bytes)).unwrap()
    }

    #[test]
    fn the_identifier_is_the_one_of_the_manifests_key() {
        let key = base64::engine::general_purpose::STANDARD
            .decode(manifest()["key"].as_str().unwrap())
            .unwrap();
        let id: String = sha2::Sha256::digest(key)[..16]
            .iter()
            .flat_map(|b| [b >> 4, b & 15])
            .map(|n| char::from(b'a' + n))
            .collect();
        assert_eq!(id, super::super::EXTENSIONS[0]);
    }

    #[test]
    fn it_asks_for_no_more_than_it_needs() {
        let m = manifest();
        assert_eq!(
            m["permissions"],
            serde_json::json!(["activeTab", "nativeMessaging", "scripting"])
        );
        for key in [
            "host_permissions",
            "optional_permissions",
            "optional_host_permissions",
            "content_scripts",
            "web_accessible_resources",
            "content_security_policy",
        ] {
            assert!(m.get(key).is_none(), "{key}");
        }
        assert_eq!(m["version"], version());
    }

    /// On a Mac, Option with a letter types a character: a browser that also gives the keys to the page would leave it in
    /// the field the person is in. Dia also leaves out shortcuts without Command.
    #[test]
    fn the_shortcut_on_a_mac_has_command() {
        let keys = &manifest()["commands"]["_execute_action"]["suggested_key"];
        assert_eq!(keys["mac"], "Command+Shift+Y");
        assert_eq!(keys["default"], "Alt+Shift+F");
    }

    #[test]
    fn every_file_of_the_folder_is_in_the_program_and_changed_ones_are_put_back() {
        let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("extension");
        let mut found = Vec::new();
        let mut look = vec![source.clone()];
        while let Some(d) = look.pop() {
            for e in std::fs::read_dir(d).unwrap().flatten() {
                if e.path().is_dir() {
                    look.push(e.path());
                } else if e.file_name() != ".DS_Store" {
                    let path = e.path().strip_prefix(&source).unwrap().to_path_buf();
                    found.push(path.to_string_lossy().replace('\\', "/"));
                }
            }
        }
        found.sort();
        let mut held: Vec<_> = FILES.iter().map(|(p, _)| p.to_string()).collect();
        held.sort();
        assert_eq!(found, held);

        let dir = std::env::temp_dir().join(format!("scrigno-bundle-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        write(&dir).unwrap();
        std::fs::write(dir.join("worker.js"), "changed").unwrap();
        write(&dir).unwrap();
        assert_eq!(std::fs::read(dir.join("worker.js")).unwrap(), FILES[1].1);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn both_languages_have_every_text_the_extension_shows() {
        let texts = |lang: &str| -> serde_json::Map<String, serde_json::Value> {
            let path = format!("_locales/{lang}/messages.json");
            let (_, bytes) = FILES.iter().find(|(p, _)| *p == path).unwrap();
            serde_json::from_slice(bytes).unwrap()
        };
        let (en, it) = (texts("en"), texts("it"));
        assert_eq!(en.keys().collect::<Vec<_>>(), it.keys().collect::<Vec<_>>());
        // every reason the app or the local program can give
        for code in [
            "held", "not_found_ready", "not_found_held", "locked", "disabled", "not_found", "denied", "timeout",
            "busy", "bad_request", "stranger", "unreachable",
        ] {
            assert!(en.contains_key(code), "{code}");
        }
    }
}
