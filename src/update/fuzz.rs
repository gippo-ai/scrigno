//! Entry points for the fuzzers (see `crate::fuzz_api`) into the updater's parsers, which are private to it: the
//! release description from GitHub, the downloaded archive and the signed list of checksums. Fuzzing builds only.

use super::{Version, archive, github, verify};

/// The test key the committed fixtures were signed with (see `verify`'s tests); public, and never a release key.
const TEST_KEY: &str = "RWSCjWB7brBbXV+BnjPTXC9zhLlXjpje8QzyB/P+a+3qZTS+wRIBahew";

fn version(text: &str) -> Version {
    Version::parse(text).expect("a literal version")
}

/// What `api.github.com` answered, for a build of 0.1.0 on each platform.
pub fn release_json(data: &[u8]) {
    for target in [
        "x86_64-unknown-linux-gnu",
        "x86_64-pc-windows-msvc",
        "aarch64-apple-darwin",
    ] {
        let _ = github::parse_latest(data, version("0.1.0"), target);
    }
}

/// A downloaded archive. The first byte picks the platform (and so tar.gz or zip), the rest is the archive.
pub fn archive(data: &[u8]) {
    let targets = [
        "aarch64-apple-darwin",
        "x86_64-pc-windows-msvc",
        "x86_64-unknown-linux-gnu",
    ];
    let Some((first, rest)) = data.split_first() else {
        return;
    };
    let _ = archive::program(rest, version("9.9.9"), targets[usize::from(*first) % targets.len()]);
}

/// A `SHA256SUMS` list followed by its signature (the signature starts at its `untrusted comment` line; without
/// one, the input is cut in half): the signature check and the lookup of an archive's hash.
pub fn signature(data: &[u8]) {
    const MARK: &[u8] = b"untrusted comment";
    let cut = data
        .windows(MARK.len())
        .position(|w| w == MARK)
        .unwrap_or(data.len() / 2);
    let (sums, sig) = data.split_at(cut);
    let _ = verify::signed_sums(sums, &String::from_utf8_lossy(sig), &[TEST_KEY], version("9.9.9"));
    let _ = verify::listed_sha256(
        &String::from_utf8_lossy(sums),
        "scrigno-v9.9.9-aarch64-apple-darwin.tar.gz",
    );
}
