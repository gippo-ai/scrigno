//! Release versions: `MAJOR.MINOR.PATCH`, the only form the release job tags (`vX.Y.Z`).

use std::fmt;

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub struct Version {
    major: u32,
    minor: u32,
    patch: u32,
}

impl Version {
    /// `1.2.3` or `v1.2.3`. Anything else (pre-releases, build metadata, leading zeros, spaces) is `None`: an update
    /// is only ever a plain release.
    pub fn parse(s: &str) -> Option<Version> {
        let s = s.strip_prefix('v').unwrap_or(s);
        let mut parts = s.split('.');
        let mut next = || -> Option<u32> {
            let p = parts.next()?;
            let leading_zero = p.len() > 1 && p.starts_with('0');
            if p.is_empty() || leading_zero || !p.bytes().all(|b| b.is_ascii_digit()) {
                return None;
            }
            p.parse().ok()
        };
        let v = Version {
            major: next()?,
            minor: next()?,
            patch: next()?,
        };
        parts.next().is_none().then_some(v)
    }

    /// The version of this program.
    pub fn current() -> Version {
        // a build that is not a plain release (a local build stamped otherwise) counts as 0.0.0: anything newer
        // that is signed is an update for it
        Version::parse(env!("CARGO_PKG_VERSION")).unwrap_or(Version {
            major: 0,
            minor: 0,
            patch: 0,
        })
    }

    /// The first release of the next minor line: what the made-up release of a screenshot is, so the window drawn
    /// never offers something older than the program that draws it.
    pub(super) fn next_minor(self) -> Version {
        Version {
            major: self.major,
            minor: self.minor.saturating_add(1),
            patch: 0,
        }
    }
}

impl fmt::Display for Version {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}.{}.{}", self.major, self.minor, self.patch)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_plain_releases_parse() {
        assert_eq!(
            Version::parse("v1.2.3").map(|v| v.to_string()).as_deref(),
            Some("1.2.3")
        );
        assert_eq!(
            Version::parse("0.10.0").map(|v| v.to_string()).as_deref(),
            Some("0.10.0")
        );
        for bad in [
            "", "1.2", "1.2.3.4", "1.2.3-rc.1", "1.2.3+b", "01.2.3", " 1.2.3", "v", "vv1.2.3", "1..3", "-1.2.3",
        ] {
            assert_eq!(Version::parse(bad), None, "{bad:?}");
        }
        assert_eq!(Version::parse("99999999999.0.0"), None, "out of range");
    }

    #[test]
    fn versions_order_by_number_not_by_text() {
        let v = |s| Version::parse(s).unwrap();
        assert!(v("0.10.0") > v("0.9.9"));
        assert!(v("1.0.0") > v("0.99.99"));
        assert!(v("0.5.1") > v("0.5.0"));
        assert_eq!(v("v0.5.0"), v("0.5.0"));
    }

    #[test]
    fn this_program_has_a_plain_version() {
        assert_eq!(Version::current().to_string(), env!("CARGO_PKG_VERSION"));
    }
}
