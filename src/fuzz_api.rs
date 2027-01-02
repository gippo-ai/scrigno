//! Entry points for the fuzzers in `fuzz/`: one function per parser of untrusted input, each taking the raw bytes
//! the fuzzer made up. Compiled only when `cargo fuzz` sets `--cfg fuzzing`, so none of it is in a normal or release
//! build. A function must never panic on its own account: a panic or a hang inside it is the finding.

use crate::vault::storage::Envelope;

/// The vault file's header and envelope, as read from a file that may have been swapped or damaged.
pub fn vault_envelope(data: &[u8]) {
    let _ = Envelope::parse(&String::from_utf8_lossy(data));
}

/// An address saved in a login, and a page's origin: whatever is saved must be read back as itself.
pub fn browser_address(data: &[u8]) {
    use crate::browser::address::Address;
    let text = String::from_utf8_lossy(data);
    let (saved, page) = text.split_once('\n').unwrap_or((&text, ""));
    if let Some(a) = Address::saved(saved) {
        assert_eq!(
            Address::page(&a.to_string()).as_ref(),
            Some(&a),
            "an address did not survive being written"
        );
        assert!(a.covers(&a), "an address does not cover itself");
        if let Some(p) = Address::page(page) {
            assert!(
                !a.covers(&p) || p.is_https() || !a.is_https(),
                "a safe address was used on an unsafe page"
            );
        }
    }
}

/// A message from the extension to the local program that the browser starts.
pub fn browser_message(data: &[u8]) {
    crate::browser::host::fuzz_message(data);
}

/// A leaked-password list: a file the person points the security review at, so it is written out and opened.
pub fn breach_list(data: &[u8]) {
    let path = std::env::temp_dir().join(format!("scrigno-fuzz-breach-{}", std::process::id()));
    if std::fs::write(&path, data).is_err() {
        return;
    }
    if let Ok(mut list) = crate::breach::BreachList::open(&path) {
        for hash in [
            "0000000000000000000000000000000000000000",
            "5BAA61E4C9B93F3F0682250B6CF8331B7EE68FD8",
            "FFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFF",
        ] {
            let _ = list.lookup(hash);
        }
    }
    let _ = std::fs::remove_file(&path);
}

/// A CSV file to import logins from; what comes out must survive an export and a second import unchanged.
pub fn csv_import(data: &[u8]) {
    use crate::vault::csv::{export_logins, items_from_csv};
    let items = items_from_csv(&String::from_utf8_lossy(data), "v");
    let back = items_from_csv(&export_logins(&items), "v");
    assert_eq!(items.len(), back.len(), "an export lost or invented items");
    for (a, b) in items.iter().zip(&back) {
        assert_eq!(
            (&a.title, &a.urls, &a.username, &a.password, &a.notes, &a.otp),
            (&b.title, &b.urls, &b.username, &b.password, &b.notes, &b.otp),
            "an export changed an item"
        );
    }
}

/// A file exported by another password manager: every item in it is added or said to be there.
pub fn import_file(data: &[u8]) {
    crate::import::fuzz(data);
}

/// A KeePass database, or what is inside one: what it starts with says which.
pub fn keepass_file(data: &[u8]) {
    crate::import::fuzz_keepass(data);
}

/// A raw message to the SSH agent's socket.
pub fn agent_message(data: &[u8]) {
    crate::ssh::agent::fuzz::message(data);
}

/// What a client puts inside an SSH agent signing or session-binding request.
pub fn agent_request(data: &[u8]) {
    crate::ssh::agent::fuzz::request(data);
}

/// A private key pasted into the importer, with and without a passphrase to decrypt it.
pub fn ssh_key_import(data: &[u8]) {
    let text = String::from_utf8_lossy(data);
    let _ = crate::ssh::keys::import(&text, "", "fuzz");
    let _ = crate::ssh::keys::import(&text, "fuzz", "fuzz");
}

/// The text of `agent.toml`, which the person edits in the app.
pub fn agent_config(data: &[u8]) {
    let _ = crate::ssh::agent::validate_config(&String::from_utf8_lossy(data));
}

/// A `scrigno://vault/item/field` reference, as a script writes it on the command line or in an env file.
pub fn cli_reference(data: &[u8]) {
    use crate::cli::reference::Reference;
    let text = String::from_utf8_lossy(data);
    let _ = Reference::looks_like(&text);
    let _ = Reference::parse(&text);
}

/// One framed request on the command-line socket.
pub fn cli_message(data: &[u8]) {
    let _ = crate::cli::protocol::read_message::<crate::cli::protocol::Request>(&mut &data[..]);
}

/// What an AI agent sends to `scrigno mcp`, line by line, answered by a server whose app refuses everything.
pub fn mcp_lines(data: &[u8]) {
    crate::cli::mcp::fuzz_lines(data);
}

/// An `otpauth://` address or a bare secret in the one-time code box; a code is made from whatever parses.
pub fn otpauth(data: &[u8]) {
    if let Some(totp) = crate::totp::Totp::parse(&String::from_utf8_lossy(data)) {
        let _ = totp.code_at(0);
        let _ = totp.code_at(u64::MAX);
    }
}

/// A picture file copied or dropped on a login, in which a QR code is looked for.
pub fn qr_picture(data: &[u8]) {
    let _ = crate::qr::from_picture(data);
}

/// The squares of a QR code, as they are once it was found in a picture.
pub fn qr_squares(data: &[u8]) {
    crate::qr::fuzz_squares(data);
}

/// Text pasted into the recovery box: shares are looked for in it, and put back together both from what was found
/// and from every line as it is.
pub fn recovery_shares(data: &[u8]) {
    use crate::recovery::share::{find_shares, recover};
    let text = String::from_utf8_lossy(data);
    let _ = recover(&find_shares(&text));
    let lines: Vec<String> = text.lines().map(str::to_string).collect();
    let _ = recover(&lines);
}

/// GitHub's description of the latest release.
pub fn update_release_json(data: &[u8]) {
    crate::update::fuzz::release_json(data);
}

/// A downloaded release archive (tar.gz or zip).
pub fn update_archive(data: &[u8]) {
    crate::update::fuzz::archive(data);
}

/// A `SHA256SUMS` list and its minisign signature.
pub fn update_signature(data: &[u8]) {
    crate::update::fuzz::signature(data);
}

/// Release notes from GitHub, turned into the lines the update window shows.
pub fn update_notes(data: &[u8]) {
    let _ = crate::ui::windows::update::readable_notes(&String::from_utf8_lossy(data));
}
