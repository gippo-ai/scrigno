//! Which saved address a page belongs to: the rule that keeps a password from a look-alike site.
//!
//! Addresses are compared by scheme, host and port, never by path. The host must be the same, apart from one leading
//! `www.`; a subdomain is another site until it is saved too. Everything that is not plainly an address, or that two
//! programs could read differently, is refused: refusing costs a click, a wrong match costs a password.

/// The scheme, host and port of an address.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Address {
    https: bool,
    /// Lower-case ASCII.
    host: String,
    port: u16,
}

/// The longest address looked at, in bytes.
const MAX: usize = 2048;

fn usual_port(https: bool) -> u16 {
    if https { 443 } else { 80 }
}

fn is_host(host: &str) -> bool {
    if let Some(v6) = host.strip_prefix('[').and_then(|h| h.strip_suffix(']')) {
        return v6.parse::<std::net::Ipv6Addr>().is_ok();
    }
    let label = |l: &str| !l.is_empty() && l.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_');
    !host.is_empty() && host.len() <= 253 && host.split('.').all(label)
}

/// `host` or `host:port`, and nothing else.
fn authority(https: bool, text: &str) -> Option<Address> {
    // the colon of a port comes after the bracket of an IPv6 address, whose own colons are not one
    let after = text.rfind(']').map_or(0, |i| i + 1);
    let (host, port) = match text.get(after..)?.find(':') {
        Some(i) => (text.get(..after + i)?, Some(text.get(after + i + 1..)?)),
        None => (text, None),
    };
    let port = match port {
        None => usual_port(https),
        Some(p) if !p.is_empty() && p.len() <= 5 && p.bytes().all(|b| b.is_ascii_digit()) => p.parse().ok()?,
        Some(_) => return None,
    };
    let host = host.to_ascii_lowercase();
    is_host(&host).then_some(Address { https, host, port })
}

/// The host without one leading `www.`, when what is left is still a domain.
fn bare(host: &str) -> &str {
    host.strip_prefix("www.").filter(|h| h.contains('.')).unwrap_or(host)
}

impl Address {
    /// A page's origin as a browser writes it: `https://example.com`, with the port only when it is not the usual one.
    pub fn page(origin: &str) -> Option<Address> {
        let (https, rest) = match origin.split_once("://")? {
            ("https", rest) => (true, rest),
            ("http", rest) => (false, rest),
            _ => return None,
        };
        authority(https, rest).filter(|a| a.to_string() == origin)
    }

    /// An address as a person saves it: with or without a scheme (then `https`), usually with a path.
    pub fn saved(text: &str) -> Option<Address> {
        let text = text.trim();
        if text.len() > MAX {
            return None;
        }
        let (https, rest) = match text.split_once("://") {
            Some((s, rest)) if s.eq_ignore_ascii_case("https") => (true, rest),
            Some((s, rest)) if s.eq_ignore_ascii_case("http") => (false, rest),
            // an address inside the path or the query of one without a scheme
            Some((before, _)) if before.contains(['/', '?', '#']) => (true, text),
            Some(_) => return None,
            None => (true, text),
        };
        // a browser ends the host at a backslash too. A user part (`https://bank.com@evil.com`) is not a host, and it
        // leaves an `@` that `is_host` refuses.
        authority(https, rest.split(['/', '\\', '?', '#']).next()?)
    }

    pub fn host(&self) -> &str {
        &self.host
    }

    pub fn is_https(&self) -> bool {
        self.https
    }

    /// Whether a login saved for this address may be filled in on `page`.
    pub fn covers(&self, page: &Address) -> bool {
        let same = self.https == page.https && self.port == page.port;
        // the same site moved to the safer scheme, both on their usual ports; never the other way round
        let safer = !self.https && page.https && self.port == usual_port(false) && page.port == usual_port(true);
        bare(&self.host) == bare(&page.host) && (same || safer)
    }
}

impl std::fmt::Display for Address {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let scheme = if self.https { "https" } else { "http" };
        write!(f, "{scheme}://{}", self.host)?;
        if self.port != usual_port(self.https) {
            write!(f, ":{}", self.port)?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fills(saved: &str, page: &str) -> bool {
        let page = Address::page(page).unwrap_or_else(|| panic!("{page} is an origin"));
        Address::saved(saved).is_some_and(|s| s.covers(&page))
    }

    #[test]
    fn the_same_site_is_filled() {
        for (saved, page) in [
            ("https://github.com/login", "https://github.com"),
            ("github.com", "https://github.com"),
            ("  GitHub.com/login?next=/  ", "https://github.com"),
            ("HTTPS://GitHub.com:443/", "https://github.com"),
            ("https://github.com", "https://www.github.com"),
            ("https://www.github.com", "https://github.com"),
            ("http://nas.local", "https://nas.local"),
            ("http://nas.local", "http://nas.local"),
            ("https://localhost:3000/x", "https://localhost:3000"),
            ("http://192.168.1.1", "http://192.168.1.1"),
            ("http://[::1]:8080/a", "http://[::1]:8080"),
            ("example.com/?u=https://other.com", "https://example.com"),
            ("https://xn--githb-lva.com", "https://xn--githb-lva.com"),
        ] {
            assert!(fills(saved, page), "{saved} on {page}");
        }
    }

    #[test]
    fn any_other_site_is_not() {
        for (saved, page) in [
            ("https://github.com", "http://github.com"),
            ("github.com", "http://github.com"),
            ("https://google.com", "https://accounts.google.com"),
            ("https://accounts.google.com", "https://google.com"),
            ("https://localhost:3000", "https://localhost:4000"),
            ("http://nas.local:8080", "https://nas.local"),
            ("http://nas.local", "https://nas.local:8443"),
            ("https://github.com", "https://github.com.example.org"),
            ("https://github.com", "https://xn--githb-lva.com"),
            ("https://githüb.com", "https://xn--githb-lva.com"),
            ("https://github.com@example.org", "https://github.com"),
            ("https://github.com@example.org", "https://example.org"),
            ("https://github.com:x@example.org", "https://example.org"),
            ("https://example.org\\@github.com", "https://github.com"),
            ("https://github.com.", "https://github.com"),
            ("ftp://github.com", "https://github.com"),
            ("javascript:github.com", "https://github.com"),
            ("www.com", "https://com"),
            ("https://www.www.github.com", "https://github.com"),
            ("", "https://github.com"),
        ] {
            assert!(!fills(saved, page), "{saved} on {page}");
        }
    }

    #[test]
    fn a_page_is_only_an_origin_written_the_way_browsers_do() {
        for text in [
            "https://github.com/",
            "https://github.com/login",
            "https://GitHub.com",
            "https://github.com:443",
            "https://a@github.com",
            "github.com",
            "null",
            "file://",
            "chrome://settings",
            "https://",
            "https://github.com:0443",
            "https://github.com:99999",
            "https://git hub.com",
            "https://github.com\n",
            "",
        ] {
            assert_eq!(Address::page(text), None, "{text:?}");
        }
    }

    mod hostile_input {
        use super::*;
        use proptest::prelude::*;

        proptest! {
            #[test]
            fn anything_can_be_saved_or_claimed_without_a_panic(text in ".{0,80}") {
                let _ = Address::page(&text);
                if let Some(a) = Address::saved(&text) {
                    prop_assert_eq!(Address::page(&a.to_string()), Some(a), "what is read is an origin");
                }
            }

            /// Whatever is saved, only its own host (give or take `www.`) is ever covered.
            #[test]
            fn a_different_host_never_matches(
                saved in "(https?://)?[a-z.@:/\\\\?#-]{1,24}", host in "[a-z]{1,6}(\\.[a-z]{1,6}){1,3}",
            ) {
                let page = Address::page(&format!("https://{host}")).unwrap();
                if let Some(s) = Address::saved(&saved) && s.covers(&page) {
                    let read = saved.split("://").last().unwrap().split(['/', '\\', '?', '#']).next().unwrap();
                    let read = read.split(':').next().unwrap();
                    prop_assert_eq!(bare(read), bare(&host));
                }
            }
        }
    }
}
