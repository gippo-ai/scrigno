//! Linux: what `systemd-logind` knows about this login session, over the system bus. The desktop tells it when the
//! screen is locked (GNOME and KDE do; a bare window manager with a locker of its own may not).

use std::time::{Duration, Instant};
use zbus::blocking::{Connection, Proxy};
use zbus::proxy::CacheProperties;
use zbus::zvariant::OwnedObjectPath;

const LOGIND: &str = "org.freedesktop.login1";
/// How long to leave the bus alone after it could not be reached, or after this session was not found on it.
const RETRY: Duration = Duration::from_secs(60);

#[derive(Default)]
pub(super) struct Session {
    proxy: Option<Proxy<'static>>,
    failed: Option<Instant>,
}

impl Session {
    pub(super) fn new() -> Self {
        Self::default()
    }

    pub(super) fn is_locked(&mut self) -> Option<bool> {
        if self.failed.is_some_and(|at| at.elapsed() < RETRY) {
            return None;
        }
        let answer = self.ask();
        self.failed = answer.is_none().then(Instant::now);
        if answer.is_none() {
            self.proxy = None;
        }
        answer
    }

    fn ask(&mut self) -> Option<bool> {
        if self.proxy.is_none() {
            self.proxy = own_session().ok();
        }
        let session = self.proxy.as_ref()?;
        let locked: bool = session.get_property("LockedHint").ok()?;
        // false while another session is on the screen
        let active: bool = session.get_property("Active").ok()?;
        Some(locked || !active)
    }
}

/// The session this program was started in. When it was started by the user's service manager, as desktops do, it is
/// in none, and logind's "auto" is the user's session on the screen.
fn own_session() -> zbus::Result<Proxy<'static>> {
    let bus = Connection::system()?;
    let manager = Proxy::new(
        &bus,
        LOGIND,
        "/org/freedesktop/login1",
        "org.freedesktop.login1.Manager",
    )?;
    let find = |id: &str| manager.call::<_, _, OwnedObjectPath>("GetSession", &(id,));
    let path = match std::env::var("XDG_SESSION_ID") {
        Ok(id) => find(&id).or_else(|_| find("auto"))?,
        Err(_) => find("auto")?,
    };
    // read afresh each time: a copy kept up to date by signals would go stale unnoticed if they stopped
    zbus::blocking::proxy::Builder::new(&bus)
        .destination(LOGIND)?
        .path(path)?
        .interface("org.freedesktop.login1.Session")?
        .cache_properties(CacheProperties::No)
        .build()
}
