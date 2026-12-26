//! Telling a browser where its local program is: a small file per browser (on Windows a registry value that names one).
//!
//! Only what Scrigno itself writes, under its own name, is ever changed or removed.

use super::{EXTENSIONS, HOST};
use std::io;
use std::path::{Path, PathBuf};

#[cfg(windows)]
mod registry;

/// A browser that keeps its data in `dir`, under the folder where programs keep theirs.
struct Known {
    name: &'static str,
    dir: &'static str,
    /// The browser whose folder it looks in for local programs, when that is not its own.
    shares: Option<&'static str>,
    /// The registry key of the browser, on Windows.
    #[cfg_attr(
        not(windows),
        allow(dead_code, reason = "only Windows connects through the registry")
    )]
    key: &'static str,
}

const fn known(name: &'static str, dir: &'static str, key: &'static str) -> Known {
    Known {
        name,
        dir,
        shares: None,
        key,
    }
}

#[cfg(target_os = "macos")]
const BROWSERS: &[Known] = &[
    known("Google Chrome", "Google/Chrome", ""),
    known("Chromium", "Chromium", ""),
    known("Arc", "Arc/User Data", ""),
    // Dia ignores such a file in its own folder and reads Chrome's
    Known {
        shares: Some("Google Chrome"),
        ..known("Dia", "Dia/User Data", "")
    },
];
#[cfg(windows)]
const BROWSERS: &[Known] = &[
    known("Google Chrome", r"Google\Chrome\User Data", r"Software\Google\Chrome"),
    known("Chromium", r"Chromium\User Data", r"Software\Chromium"),
];
#[cfg(not(any(target_os = "macos", windows)))]
const BROWSERS: &[Known] = &[
    known("Google Chrome", "google-chrome", ""),
    known("Chromium", "chromium", ""),
];

/// Browsers packaged so that they cannot start a program of the system: where each keeps its data, under the home folder.
#[cfg(target_os = "linux")]
const CONFINED: &[(&str, &str)] = &[
    ("Chromium (Snap)", "snap/chromium"),
    ("Chromium (Flatpak)", ".var/app/org.chromium.Chromium"),
    ("Google Chrome (Flatpak)", ".var/app/com.google.Chrome"),
];
#[cfg(not(target_os = "linux"))]
const CONFINED: &[(&str, &str)] = &[];

/// A browser found on this computer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Found {
    pub name: &'static str,
    pub state: State,
    /// The browser it is connected and disconnected together with.
    pub shares: Option<&'static str>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum State {
    Off,
    /// It starts this program.
    On,
    /// It starts a Scrigno that is somewhere else.
    Elsewhere,
    /// It cannot start programs at all.
    Unsupported,
}

/// Where things are on this computer.
pub struct Places {
    /// The folder where programs keep their data.
    apps: PathBuf,
    home: PathBuf,
    /// This program.
    program: PathBuf,
    /// Scrigno's data directory, for the file that Windows' registry points at.
    #[cfg_attr(not(windows), allow(dead_code, reason = "only Windows keeps the file there"))]
    data: PathBuf,
}

impl Places {
    pub fn here() -> Option<Places> {
        // on macOS "Application Support", on Linux "~/.config", on Windows "AppData\Local"
        let apps = if cfg!(windows) {
            dirs::data_local_dir()
        } else {
            dirs::config_dir()
        };
        Some(Places {
            apps: apps?,
            home: dirs::home_dir()?,
            program: std::env::current_exe().ok()?,
            data: crate::vault::data_dir(),
        })
    }

    /// The browsers this person has used, and whether each is connected.
    pub fn browsers(&self) -> Vec<Found> {
        // the file a browser keeps its own state in: other programs may leave the folder behind without the browser
        let found = BROWSERS
            .iter()
            .filter(|b| self.apps.join(b.dir).join("Local State").is_file());
        let mut list: Vec<Found> = found
            .map(|b| Found {
                name: b.name,
                state: self.state(b),
                shares: b.shares,
            })
            .collect();
        for (name, dir) in CONFINED {
            if self.home.join(dir).is_dir() {
                list.push(Found {
                    name,
                    state: State::Unsupported,
                    shares: None,
                });
            }
        }
        list
    }

    fn state(&self, b: &Known) -> State {
        match self.started_program(b) {
            None => State::Off,
            Some(p) if p == self.program => State::On,
            Some(_) => State::Elsewhere,
        }
    }

    /// The program the browser starts for the extension now.
    fn started_program(&self, b: &Known) -> Option<PathBuf> {
        let text = std::fs::read(self.file(b)?).ok()?;
        let file: serde_json::Value = serde_json::from_slice(&text).ok()?;
        Some(PathBuf::from(file["path"].as_str()?))
    }

    /// The file that names the program, if the browser has been told of one.
    #[cfg(not(windows))]
    fn file(&self, b: &Known) -> Option<PathBuf> {
        Some(self.own_file(b))
    }
    #[cfg(windows)]
    fn file(&self, b: &Known) -> Option<PathBuf> {
        registry::read(b.key)
    }

    /// Where Scrigno writes that file.
    fn own_file(&self, b: &Known) -> PathBuf {
        if cfg!(windows) {
            return self.data.join("browser-host.json");
        }
        let owner = BROWSERS.iter().find(|o| Some(o.name) == b.shares).unwrap_or(b);
        let dir = self.apps.join(owner.dir).join("NativeMessagingHosts");
        dir.join(format!("{HOST}.json"))
    }

    /// Connect or disconnect the browser called `name`.
    pub fn set(&self, name: &str, on: bool) -> io::Result<()> {
        let Some(b) = BROWSERS.iter().find(|b| b.name == name) else {
            return Err(io::ErrorKind::NotFound.into());
        };
        if on { self.connect(b) } else { self.disconnect(b) }
    }

    fn connect(&self, b: &Known) -> io::Result<()> {
        // macOS runs an app opened straight from the downloads at a made-up path that is gone the next time
        if self.program.components().any(|c| c.as_os_str() == "AppTranslocation") {
            return Err(io::Error::other(t!(
                "move Scrigno to the Applications folder first, then open it from there",
                "prima sposta Scrigno nella cartella Applicazioni, poi aprilo da lì"
            )));
        }
        let program = self.program.to_str().ok_or(io::ErrorKind::InvalidData)?;
        let origins: Vec<_> = EXTENSIONS
            .iter()
            .map(|id| format!("chrome-extension://{id}/"))
            .collect();
        let file = serde_json::json!({
            "name": HOST,
            "description": "Scrigno",
            "path": program,
            "type": "stdio",
            "allowed_origins": origins,
        });
        let to = self.own_file(b);
        std::fs::create_dir_all(to.parent().unwrap_or(Path::new("")))?;
        std::fs::write(&to, format!("{file:#}\n"))?;
        #[cfg(windows)]
        registry::write(b.key, &to)?;
        Ok(())
    }

    #[cfg(not(windows))]
    fn disconnect(&self, b: &Known) -> io::Result<()> {
        match std::fs::remove_file(self.own_file(b)) {
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
            other => other,
        }
    }
    #[cfg(windows)]
    fn disconnect(&self, b: &Known) -> io::Result<()> {
        registry::remove(b.key)
    }

    /// The program was moved: browsers that would start one that is no longer there are pointed at this one. A second
    /// copy of Scrigno, which is there, keeps its connections.
    pub fn follow_a_move(&self) {
        for b in BROWSERS {
            if self.started_program(b).is_some_and(|p| !p.exists()) {
                let _ = self.connect(b);
            }
        }
    }
}

#[cfg(all(test, not(windows)))]
mod tests {
    use super::*;

    fn places(name: &str) -> (Places, PathBuf) {
        let root = std::env::temp_dir().join(format!("scrigno-connect-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let p = Places {
            apps: root.join("apps"),
            home: root.join("home"),
            program: root.join("Scrigno/scrigno"),
            data: root.join("data"),
        };
        std::fs::create_dir_all(p.apps.join(BROWSERS[0].dir)).unwrap();
        std::fs::write(p.apps.join(BROWSERS[0].dir).join("Local State"), "{}").unwrap();
        // left behind by another program: not a browser in use
        std::fs::create_dir_all(p.apps.join(BROWSERS[1].dir)).unwrap();
        std::fs::create_dir_all(p.program.parent().unwrap()).unwrap();
        std::fs::write(&p.program, "").unwrap();
        (p, root)
    }

    #[test]
    fn a_browser_in_use_is_found_connected_and_disconnected() {
        let (p, root) = places("set");
        let name = BROWSERS[0].name;
        let state = |p: &Places| p.browsers().iter().map(|f| (f.name, f.state)).collect::<Vec<_>>();
        assert_eq!(state(&p), [(name, State::Off)], "the others are not installed");
        // another program's file next to ours is never touched
        let folder = p.own_file(&BROWSERS[0]).parent().unwrap().to_path_buf();
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(folder.join("com.example.other.json"), "{}").unwrap();

        p.set(name, true).unwrap();
        assert_eq!(state(&p), [(name, State::On)]);
        let text = std::fs::read_to_string(p.own_file(&BROWSERS[0])).unwrap();
        let file: serde_json::Value = serde_json::from_str(&text).unwrap();
        assert_eq!(file["name"], HOST);
        assert_eq!(file["type"], "stdio");
        assert_eq!(file["path"], p.program.to_str().unwrap());
        assert_eq!(
            file["allowed_origins"],
            serde_json::json!([format!("chrome-extension://{}/", EXTENSIONS[0])])
        );
        p.set(name, false).unwrap();
        p.set(name, false).unwrap();
        assert_eq!(state(&p), [(name, State::Off)]);
        assert!(folder.join("com.example.other.json").exists());
        assert!(p.set("Netscape", true).is_err());
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn a_moved_program_is_followed_and_a_second_copy_is_left_alone() {
        let (mut p, root) = places("move");
        let name = BROWSERS[0].name;
        p.set(name, true).unwrap();
        let old = std::mem::replace(&mut p.program, root.join("Elsewhere/scrigno"));
        p.follow_a_move();
        assert_eq!(p.browsers()[0].state, State::Elsewhere, "the old one is still there");
        std::fs::remove_file(old).unwrap();
        p.follow_a_move();
        assert_eq!(p.browsers()[0].state, State::On);
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn a_made_up_path_is_not_written_down() {
        let (mut p, root) = places("translocated");
        p.program = PathBuf::from("/private/var/folders/x/AppTranslocation/1234/d/Scrigno.app/Contents/MacOS/scrigno");
        assert!(p.set(BROWSERS[0].name, true).is_err());
        assert_eq!(p.browsers()[0].state, State::Off);
        std::fs::remove_dir_all(root).unwrap();
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn dia_is_connected_where_it_looks_which_is_chromes_folder() {
        let (p, root) = places("dia");
        std::fs::create_dir_all(p.apps.join("Dia/User Data")).unwrap();
        std::fs::write(p.apps.join("Dia/User Data/Local State"), "{}").unwrap();
        let state = |p: &Places| p.browsers().iter().map(|f| (f.name, f.state)).collect::<Vec<_>>();
        p.set("Dia", true).unwrap();
        let file = format!("NativeMessagingHosts/{HOST}.json");
        assert!(p.apps.join("Google/Chrome").join(&file).is_file());
        assert!(!p.apps.join("Dia/User Data").join(&file).exists());
        assert_eq!(state(&p), [("Google Chrome", State::On), ("Dia", State::On)]);
        p.set("Google Chrome", false).unwrap();
        assert_eq!(state(&p), [("Google Chrome", State::Off), ("Dia", State::Off)]);
        std::fs::remove_dir_all(root).unwrap();
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn a_confined_browser_is_named_but_not_offered() {
        let (p, root) = places("confined");
        std::fs::create_dir_all(p.home.join("snap/chromium")).unwrap();
        assert_eq!(
            p.browsers()[1],
            Found {
                name: "Chromium (Snap)",
                state: State::Unsupported,
                shares: None
            }
        );
        std::fs::remove_dir_all(root).unwrap();
    }
}
