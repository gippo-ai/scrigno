//! Whether a page may ask for a site's passkeys.
//!
//! WebAuthn names a site by a domain, the RP ID. A page may name its own host, or a parent domain of it that somebody can
//! register: `login.example.com` may say `example.com`, never `com`. What cannot be registered (`co.uk`, and also
//! `github.io`, under which strangers have their own sites) is in the public suffix list, compiled in by the `psl` crate.
//! A list that has aged costs little: a passkey only exists where one was made, the person sees the site's name each
//! time, and the site itself checks the page's address, which is part of what is signed.

use crate::browser::address::Address;

/// Whether `page` may use passkeys of the site `rp_id`.
pub fn allowed(rp_id: &str, page: &Address) -> bool {
    let host = page.host();
    let numeric = |h: &str| h.starts_with('[') || h.parse::<std::net::Ipv4Addr>().is_ok();
    if numeric(host) || numeric(rp_id) {
        return false;
    }
    if host == "localhost" || host.ends_with(".localhost") {
        // the machine itself, where developers try things out: the one place without https
        return rp_id == host;
    }
    if !page.is_https() {
        return false;
    }
    rp_id == host
        || (host
            .strip_suffix(rp_id)
            .is_some_and(|rest| rest.len() > 1 && rest.ends_with('.'))
            && registrable(rp_id))
}

/// Whether `domain` is one somebody registered, or is under one. An ending that is not on the list counts as public.
fn registrable(domain: &str) -> bool {
    !domain.starts_with('.') && psl::domain_str(domain).is_some()
}
