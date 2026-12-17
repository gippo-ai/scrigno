//! Putting a verified program in place of the running one, and starting it.
//!
//! The new program is written beside the old one and moved over it in one rename, so a failure halfway leaves the old
//! program whole. On Windows a running `.exe` cannot be overwritten or deleted, only renamed: it is moved aside first
//! and put back if the new one cannot take its place. Inside a
//! macOS app bundle (`Scrigno.app`, as `scripts/make-macos-app.sh` builds it) the bundle's version is updated and the
//! bundle signed again (ad hoc, as the script does), or macOS would see a bundle whose seal no longer matches.

use super::Version;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

/// Passed to the new program after an update: it waits for the old one to let go of the data directory.
pub const AFTER_UPDATE: &str = "--after-update";

/// Where the new program was put.
pub struct Installed {
    pub exe: PathBuf,
}

/// Replaces the running program with `program` (the bytes of the new version's executable).
pub(super) fn install(program: &[u8], version: Version) -> Result<Installed, String> {
    let cannot = |why: &dyn std::fmt::Display| {
        tf!(
            "The new version could not be put in place ({why}). Nothing was changed: download it from the release page.",
            "Non è stato possibile installare la nuova versione ({why}). Non è cambiato nulla: scaricala dalla pagina \
             della release."
        )
    };
    let exe = std::env::current_exe()
        .and_then(|p| p.canonicalize())
        .map_err(|e| cannot(&e))?;
    let bundle = bundle_of(&exe);
    replace(&exe, program).map_err(|e| cannot(&e))?;
    if let Some(app) = bundle {
        // the program is already the new one: from here a failure is reported, not undone
        refresh_bundle(&app, version).map_err(|why| {
            tf!(
                "The new version is installed, but the app could not be signed again ({why}). If macOS refuses to \
                 open it, download it from the release page.",
                "La nuova versione è installata, ma non è stato possibile firmare di nuovo l'app ({why}). Se macOS \
                 non la apre, scaricala dalla pagina della release."
            )
        })?;
    }
    Ok(Installed { exe })
}

/// The `.app` bundle `exe` runs from (`<Name>.app/Contents/MacOS/<exe>`), if any.
fn bundle_of(exe: &Path) -> Option<PathBuf> {
    let macos = exe.parent()?;
    let contents = macos.parent()?;
    let app = contents.parent()?;
    let named = |p: &Path, n: &str| p.file_name().and_then(|f| f.to_str()) == Some(n);
    let is_app = app.extension().and_then(|e| e.to_str()) == Some("app");
    (named(macos, "MacOS") && named(contents, "Contents") && is_app).then(|| app.to_path_buf())
}

/// Writes `program` beside `target` and moves it over `target`.
fn replace(target: &Path, program: &[u8]) -> std::io::Result<()> {
    if !std::fs::metadata(target)?.is_file() {
        return Err(std::io::Error::other("the program is not a file"));
    }
    let dir = target
        .parent()
        .ok_or_else(|| std::io::Error::other("the program has no folder"))?;
    let tmp = dir.join(format!(".scrigno-update-{}", std::process::id()));
    let _ = std::fs::remove_file(&tmp);
    let written = (|| {
        let mut opts = std::fs::OpenOptions::new();
        opts.write(true).create_new(true);
        #[cfg(unix)]
        std::os::unix::fs::OpenOptionsExt::mode(&mut opts, 0o755);
        let mut f = opts.open(&tmp)?;
        f.write_all(program)?;
        f.sync_all()
    })();
    let moved = written.and_then(|()| swap(&tmp, target));
    let _ = std::fs::remove_file(&tmp);
    moved
}

#[cfg(unix)]
fn swap(new: &Path, target: &Path) -> std::io::Result<()> {
    // the running program keeps its open copy; the next start reads the new file
    std::fs::rename(new, target)
}

/// The name the old program is moved to on Windows; it cannot be deleted while it runs, so the next update removes it.
#[cfg(windows)]
const ASIDE: &str = ".scrigno-old-";

#[cfg(windows)]
fn swap(new: &Path, target: &Path) -> std::io::Result<()> {
    let dir = target.parent().unwrap_or(Path::new("."));
    // leftovers of earlier updates, whose programs have quit by now (a running one refuses, and stays)
    if let Ok(entries) = std::fs::read_dir(dir) {
        for e in entries.flatten() {
            if e.file_name().to_string_lossy().starts_with(ASIDE) {
                let _ = std::fs::remove_file(e.path());
            }
        }
    }
    let aside = dir.join(format!("{ASIDE}{}.exe", std::process::id()));
    std::fs::rename(target, &aside)?;
    if let Err(e) = std::fs::rename(new, target) {
        let _ = std::fs::rename(&aside, target);
        return Err(e);
    }
    let _ = std::fs::remove_file(&aside);
    Ok(())
}

/// Sets the bundle's version to `version` and signs the bundle again, as `scripts/make-macos-app.sh` does.
fn refresh_bundle(app: &Path, version: Version) -> Result<(), String> {
    let plist = app.join("Contents/Info.plist");
    let text = std::fs::read_to_string(&plist).map_err(|e| e.to_string())?;
    if let Some(updated) = with_version(&text, version) {
        std::fs::write(&plist, updated).map_err(|e| e.to_string())?;
    }
    let ok = Command::new("/usr/bin/codesign")
        .args(["--force", "--options", "runtime", "--sign", "-"])
        .arg(app)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map(|s| s.success())
        .unwrap_or(false);
    if ok { Ok(()) } else { Err("codesign".into()) }
}

/// `plist` with the bundle version strings set to `version`; None when it has no such keys.
fn with_version(plist: &str, version: Version) -> Option<String> {
    let mut out = plist.to_string();
    let mut changed = false;
    for key in ["CFBundleShortVersionString", "CFBundleVersion"] {
        let open = format!("<key>{key}</key><string>");
        let Some(start) = out.find(&open).map(|i| i + open.len()) else {
            continue;
        };
        let Some(len) = out[start..].find("</string>") else {
            continue;
        };
        out.replace_range(start..start + len, &version.to_string());
        changed = true;
    }
    changed.then_some(out)
}

/// Starts the installed program. It waits until this one has quit (see `AFTER_UPDATE`).
pub fn relaunch(installed: &Installed) -> Result<(), String> {
    Command::new(&installed.exe)
        .arg(AFTER_UPDATE)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map(|_| ())
        .map_err(|e| {
            tf!(
                "The new version is installed but could not be started ({e}): open Scrigno again.",
                "La nuova versione è installata ma non è partita ({e}): riapri Scrigno."
            )
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dir(name: &str) -> PathBuf {
        let d = PathBuf::from("target/update-tests").join(name);
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn the_new_program_takes_the_old_ones_place() {
        let d = dir("replace");
        let exe = d.join("scrigno");
        std::fs::write(&exe, b"old").unwrap();
        replace(&exe, b"new program").unwrap();
        assert_eq!(std::fs::read(&exe).unwrap(), b"new program");
        // nothing is left beside it
        assert_eq!(std::fs::read_dir(&d).unwrap().count(), 1);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(std::fs::metadata(&exe).unwrap().permissions().mode() & 0o777, 0o755);
        }
    }

    #[test]
    fn a_failed_replace_leaves_the_old_program() {
        let d = dir("fail");
        // the "program" is a folder: the rename over it fails
        let exe = d.join("scrigno");
        std::fs::create_dir(&exe).unwrap();
        std::fs::write(exe.join("keep"), b"x").unwrap();
        assert!(replace(&exe, b"new").is_err());
        assert!(exe.join("keep").exists());
        assert_eq!(std::fs::read_dir(&d).unwrap().count(), 1, "the temporary file is gone");
    }

    #[test]
    fn an_app_bundle_is_recognised_by_its_layout() {
        let p = Path::new("/Applications/Scrigno.app/Contents/MacOS/scrigno");
        assert_eq!(bundle_of(p), Some(PathBuf::from("/Applications/Scrigno.app")));
        assert_eq!(bundle_of(Path::new("/usr/local/bin/scrigno")), None);
        assert_eq!(bundle_of(Path::new("/x/Scrigno/Contents/MacOS/scrigno")), None);
        assert_eq!(bundle_of(Path::new("scrigno")), None);
    }

    #[test]
    fn the_bundle_version_is_rewritten_in_place() {
        // the lines scripts/make-macos-app.sh writes
        let plist = "<dict>\n  <key>CFBundleShortVersionString</key><string>0.5.0</string>\n  \
                     <key>CFBundleVersion</key><string>0.5.0</string>\n</dict>";
        let v = Version::parse("0.6.1").unwrap();
        let out = with_version(plist, v).unwrap();
        assert!(out.contains("<key>CFBundleShortVersionString</key><string>0.6.1</string>"));
        assert!(out.contains("<key>CFBundleVersion</key><string>0.6.1</string>"));
        assert_eq!(with_version("<dict></dict>", v), None);
        let script = include_str!("../../scripts/make-macos-app.sh");
        assert!(
            script.contains("<key>CFBundleShortVersionString</key><string>"),
            "the script's layout changed"
        );
        assert!(
            script.contains("codesign --force --options runtime --sign -"),
            "sign as the script does"
        );
    }
}
