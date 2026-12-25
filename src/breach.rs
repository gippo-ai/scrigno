//! Offline check of passwords against a list of leaked password hashes that you download yourself.
//!
//! The list is Have I Been Pwned's "Pwned Passwords", the SHA-1 version ordered by hash (lines like
//! `5BAA61E4C9B93F3F0682250B6CF8331B7EE68FD8:3861493`, hash then how often it was seen). It is tens of gigabytes, so it
//! is never loaded: a lookup is a binary search over byte offsets in the file, about thirty-five small reads.
//!
//! Nothing here touches the network and nothing is sent anywhere. A password's SHA-1 is computed in memory, compared,
//! and wiped; the vault keeps only the path to the file. The file is untrusted input: a damaged or foreign one ends a
//! lookup with an error, never a hang or a crash.

use sha1::{Digest, Sha1};
use std::fs::File;
use std::io::{Error, ErrorKind, Read, Result, Seek, SeekFrom};
use std::path::Path;
use zeroize::Zeroizing;

/// The longest line read: a 40-character hash, a colon and a count fit with room to spare. A "line" longer than this
/// is not from a hash list.
const MAX_LINE: usize = 128;
/// A binary search over a file below 2^64 bytes ends in at most 64 steps; more means the file is not what it claims.
const MAX_STEPS: u32 = 80;

/// The SHA-1 of `password` as 40 upper-case hex digits, the way the list writes it. Wiped on drop.
pub fn sha1_hex(password: &str) -> Zeroizing<String> {
    Zeroizing::new(data_encoding::HEXUPPER.encode(&Sha1::digest(password.as_bytes())))
}

fn invalid(why: &str) -> Error {
    Error::new(ErrorKind::InvalidData, why.to_string())
}

/// A hash list opened for lookups.
pub struct BreachList {
    file: File,
    len: u64,
}

impl BreachList {
    pub fn open(path: &Path) -> Result<BreachList> {
        let file = File::open(path)?;
        let meta = file.metadata()?;
        if !meta.is_file() {
            return Err(invalid(t!("not a file", "non è un file")));
        }
        Ok(BreachList { file, len: meta.len() })
    }

    /// How often `hash` (40 hex digits) appears in the list, or `None` when it does not.
    pub fn lookup(&mut self, hash: &str) -> Result<Option<u64>> {
        let target = Zeroizing::new(hash.to_ascii_uppercase());
        if target.len() != 40 || !target.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Err(invalid(t!("invalid hash", "hash non valido")));
        }
        // the hash, if it is there, is on a line that starts at an offset in [lo, hi); `lo` is always a line start
        let (mut lo, mut hi) = (0u64, self.len);
        for _ in 0..MAX_STEPS {
            if lo >= hi {
                return Ok(None);
            }
            let mid = lo + (hi - lo) / 2;
            let start = self.line_start_at_or_after(mid)?;
            if start >= hi {
                // no line begins in [mid, hi): the hash can only be on a line starting before mid
                hi = mid;
                continue;
            }
            let (line, next) = self.read_line(start)?;
            let (found, count) = parse_line(&line)?;
            match found.as_slice().cmp(target.as_bytes()) {
                std::cmp::Ordering::Equal => return Ok(Some(count)),
                std::cmp::Ordering::Less => lo = next,
                std::cmp::Ordering::Greater => hi = mid,
            }
        }
        Err(invalid(t!(
            "the list is not sorted by hash",
            "l'elenco non è ordinato per hash"
        )))
    }

    /// The offset of the first line that starts at or after `at`; the file's length when none does.
    fn line_start_at_or_after(&mut self, at: u64) -> Result<u64> {
        if at == 0 {
            return Ok(0);
        }
        // a line starts at `at` when the byte before it ends one; otherwise it is after the next line end
        self.file.seek(SeekFrom::Start(at - 1))?;
        let mut buf = [0u8; MAX_LINE];
        let n = read_up_to(&mut self.file, &mut buf)?;
        match buf[..n].iter().position(|&b| b == b'\n') {
            Some(i) => Ok(at - 1 + i as u64 + 1),
            None if n < MAX_LINE => Ok(self.len),
            None => Err(invalid(t!(
                "line too long: not a hash list",
                "riga troppo lunga: non è un elenco di hash"
            ))),
        }
    }

    /// The line starting at `start` without its line end, and the offset of the line after it.
    fn read_line(&mut self, start: u64) -> Result<(Vec<u8>, u64)> {
        self.file.seek(SeekFrom::Start(start))?;
        let mut buf = [0u8; MAX_LINE];
        let n = read_up_to(&mut self.file, &mut buf)?;
        match buf[..n].iter().position(|&b| b == b'\n') {
            Some(i) => Ok((buf[..i].to_vec(), start + i as u64 + 1)),
            // the last line, with no line end after it
            None if n < MAX_LINE => Ok((buf[..n].to_vec(), start + n as u64)),
            None => Err(invalid(t!(
                "line too long: not a hash list",
                "riga troppo lunga: non è un elenco di hash"
            ))),
        }
    }
}

/// Read until `buf` is full or the file ends; returns how many bytes were read.
fn read_up_to(file: &mut File, buf: &mut [u8]) -> Result<usize> {
    let mut total = 0;
    while total < buf.len() {
        match file.read(&mut buf[total..])? {
            0 => break,
            n => total += n,
        }
    }
    Ok(total)
}

/// `HASH` or `HASH:COUNT` (with an optional trailing `\r`): the upper-cased hash and the count (1 when absent).
fn parse_line(line: &[u8]) -> Result<([u8; 40], u64)> {
    let line = line.strip_suffix(b"\r").unwrap_or(line);
    let hash: [u8; 40] = line
        .get(..40)
        .and_then(|h| h.try_into().ok())
        .filter(|h: &[u8; 40]| h.iter().all(u8::is_ascii_hexdigit))
        .ok_or_else(|| {
            invalid(t!(
                "invalid line: not a list of SHA-1 hashes",
                "riga non valida: non è un elenco di hash SHA-1"
            ))
        })?;
    let count = match &line[40..] {
        [] => 1,
        [b':', digits @ ..] if !digits.is_empty() && digits.iter().all(u8::is_ascii_digit) => digits
            .iter()
            .fold(0u64, |acc, d| acc.saturating_mul(10).saturating_add((d - b'0') as u64)),
        _ => {
            return Err(invalid(t!(
                "invalid line: not a list of SHA-1 hashes",
                "riga non valida: non è un elenco di hash SHA-1"
            )));
        }
    };
    Ok((hash.map(|b| b.to_ascii_uppercase()), count))
}

/// What a check of a set of passwords found.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Outcome {
    /// (id, how often that password was seen) for each password found in the list.
    pub hits: Vec<(String, u64)>,
    pub checked: usize,
}

/// Look every `(id, SHA-1 hex)` up in the list at `path`.
pub fn check_all(path: &Path, hashes: &[(String, Zeroizing<String>)]) -> std::result::Result<Outcome, String> {
    let mut list = BreachList::open(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let mut out = Outcome::default();
    for (id, hash) in hashes {
        match list.lookup(hash) {
            Ok(Some(count)) => out.hits.push((id.clone(), count)),
            Ok(None) => {}
            Err(e) => return Err(format!("{}: {e}", path.display())),
        }
        out.checked += 1;
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;
    use std::path::PathBuf;

    fn dir(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("scrigno-breach-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    /// A sorted list file of the given (hash, count) pairs, written with `eol` between lines.
    fn write_list(path: &Path, entries: &[(String, u64)], eol: &str, counts: bool, trailing_eol: bool) {
        let mut sorted: Vec<&(String, u64)> = entries.iter().collect();
        sorted.sort();
        let lines: Vec<String> = sorted
            .iter()
            .map(|(h, c)| if counts { format!("{h}:{c}") } else { h.clone() })
            .collect();
        let mut text = lines.join(eol);
        if trailing_eol && !lines.is_empty() {
            text.push_str(eol);
        }
        std::fs::write(path, text).unwrap();
    }

    /// `n` made-up but well-formed hashes.
    fn fake_hashes(n: usize, salt: &str) -> Vec<(String, u64)> {
        (0..n)
            .map(|i| {
                (
                    sha1_hex(&format!("{salt}-{i}")).to_string(),
                    1 + (i as u64 * 7919) % 100_000,
                )
            })
            .collect()
    }

    #[test]
    fn sha1_matches_the_published_vectors() {
        assert_eq!(
            sha1_hex("password").as_str(),
            "5BAA61E4C9B93F3F0682250B6CF8331B7EE68FD8"
        );
        assert_eq!(sha1_hex("abc").as_str(), "A9993E364706816ABA3E25717850C26C9CD0D89D");
        assert_eq!(sha1_hex("").as_str(), "DA39A3EE5E6B4B0D3255BFEF95601890AFD80709");
    }

    #[test]
    fn every_listed_hash_is_found_with_its_count_and_others_are_not() {
        let d = dir("found");
        let mut entries = fake_hashes(500, "in");
        entries.push((sha1_hex("password").to_string(), 3_861_493));
        for (eol, counts, trailing) in [
            ("\n", true, true),
            ("\r\n", true, true),
            ("\n", true, false),
            ("\n", false, true),
            ("\r\n", false, false),
        ] {
            let path = d.join("list.txt");
            write_list(&path, &entries, eol, counts, trailing);
            let mut list = BreachList::open(&path).unwrap();
            for (hash, count) in &entries {
                let want = if counts { *count } else { 1 };
                assert_eq!(
                    list.lookup(hash).unwrap(),
                    Some(want),
                    "{hash} {eol:?} counts={counts} trailing={trailing}"
                );
            }
            for (hash, _) in fake_hashes(500, "out") {
                assert_eq!(list.lookup(&hash).unwrap(), None, "{hash}");
            }
        }
    }

    #[test]
    fn the_first_and_last_lines_and_tiny_files_work() {
        let d = dir("edges");
        for n in [0usize, 1, 2, 3] {
            let entries = fake_hashes(n, "edge");
            let path = d.join("list.txt");
            write_list(&path, &entries, "\n", true, true);
            let mut list = BreachList::open(&path).unwrap();
            for (hash, count) in &entries {
                assert_eq!(list.lookup(hash).unwrap(), Some(*count), "{n} lines");
            }
            assert_eq!(list.lookup(&sha1_hex("not there")).unwrap(), None);
        }
        // the smallest and largest possible hashes, which sit at the very ends of any list
        let entries = vec![("0".repeat(40), 5), ("F".repeat(40), 9), ("8".repeat(40), 2)];
        let path = d.join("ends.txt");
        write_list(&path, &entries, "\n", true, false);
        let mut list = BreachList::open(&path).unwrap();
        assert_eq!(list.lookup(&"0".repeat(40)).unwrap(), Some(5));
        assert_eq!(list.lookup(&"f".repeat(40)).unwrap(), Some(9), "case does not matter");
        assert_eq!(list.lookup(&"1".repeat(40)).unwrap(), None);
    }

    #[test]
    fn a_large_list_is_searched_without_being_read() {
        let d = dir("large");
        let entries = fake_hashes(60_000, "large");
        let path = d.join("list.txt");
        write_list(&path, &entries, "\n", true, true);
        let mut list = BreachList::open(&path).unwrap();
        for i in [0usize, 1, 29_999, 30_000, 59_999] {
            assert!(list.lookup(&entries[i].0).unwrap().is_some());
        }
        assert_eq!(list.lookup(&sha1_hex("definitely absent")).unwrap(), None);
    }

    #[test]
    fn a_file_that_is_not_a_hash_list_fails_cleanly() {
        let d = dir("garbage");
        let target = sha1_hex("x");
        let cases: Vec<(&str, Vec<u8>)> = vec![
            ("prose", b"this is not a list of hashes\nit is a note\n".to_vec()),
            ("one long line", vec![b'A'; 10_000]),
            ("binary", (0..5000u32).map(|i| (i * 31 % 256) as u8).collect()),
            ("short hashes", b"ABC:1\nDEF:2\nFFF:3\n".to_vec()),
            ("bad count", format!("{}:12x\n", "A".repeat(40)).into_bytes()),
        ];
        for (name, bytes) in cases {
            let path = d.join("g.txt");
            std::fs::write(&path, &bytes).unwrap();
            let mut list = BreachList::open(&path).unwrap();
            // an error, or "not found", but never a hang or a panic
            let _ = list.lookup(&target);
            assert!(list.lookup(&target).is_err() || bytes.is_empty(), "{name}");
        }
        assert!(BreachList::open(&d).is_err(), "a directory is not a list");
        assert!(BreachList::open(&d.join("missing")).is_err());
        let mut empty = {
            std::fs::write(d.join("e.txt"), b"").unwrap();
            BreachList::open(&d.join("e.txt")).unwrap()
        };
        assert_eq!(empty.lookup(&target).unwrap(), None);
        assert!(empty.lookup("not a hash").is_err());
    }

    #[test]
    fn an_unsorted_list_cannot_make_the_search_loop() {
        let d = dir("unsorted");
        let mut entries = fake_hashes(200, "u");
        entries.reverse();
        let path = d.join("u.txt");
        let text: Vec<String> = entries.iter().map(|(h, c)| format!("{h}:{c}")).collect();
        std::fs::write(&path, text.join("\n")).unwrap();
        let mut list = BreachList::open(&path).unwrap();
        for (hash, _) in entries.iter().take(20) {
            let _ = list.lookup(hash); // may miss, must end
        }
    }

    #[test]
    fn check_all_reports_ids_counts_and_how_many_were_checked() {
        let d = dir("all");
        let mut entries = fake_hashes(50, "a");
        let bad = sha1_hex("hunter2").to_string();
        entries.push((bad.clone(), 17_000));
        let path = d.join("list.txt");
        write_list(&path, &entries, "\n", true, true);
        let hashes = vec![
            ("login-1".to_string(), sha1_hex("hunter2")),
            ("login-2".to_string(), sha1_hex("a long unique passphrase 8f3k")),
        ];
        let out = check_all(&path, &hashes).unwrap();
        assert_eq!(
            out,
            Outcome {
                hits: vec![("login-1".into(), 17_000)],
                checked: 2
            }
        );
        assert!(check_all(&d.join("missing"), &hashes).is_err());
    }

    /// A number no other case of this run has: each case writes a file of its own.
    fn unique() -> u64 {
        static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
    }

    proptest! {
        #![proptest_config(ProptestConfig::with_cases(64))]

        #[test]
        fn a_list_of_random_hashes_finds_exactly_its_members(
            members in prop::collection::btree_set("[0-9A-F]{40}", 0..40),
            others in prop::collection::vec("[0-9A-F]{40}", 0..20),
            crlf in any::<bool>(),
            trailing in any::<bool>(),
        ) {
            let d = std::env::temp_dir().join(format!("scrigno-breach-prop-{}", std::process::id()));
            std::fs::create_dir_all(&d).unwrap();
            let path = d.join(format!("{:x}.txt", unique()));
            let entries: Vec<(String, u64)> = members.iter().cloned().zip(1u64..).collect();
            write_list(&path, &entries, if crlf { "\r\n" } else { "\n" }, true, trailing);
            let mut list = BreachList::open(&path).unwrap();
            for (hash, count) in &entries {
                prop_assert_eq!(list.lookup(hash).unwrap(), Some(*count));
            }
            for other in others.iter().filter(|o| !members.contains(*o)) {
                prop_assert_eq!(list.lookup(other).unwrap(), None);
            }
            let _ = std::fs::remove_file(&path);
        }

        #[test]
        fn arbitrary_bytes_never_hang_or_panic(bytes in prop::collection::vec(any::<u8>(), 0..2000), seed in "[0-9A-F]{40}") {
            let d = std::env::temp_dir().join(format!("scrigno-breach-fuzz-{}", std::process::id()));
            std::fs::create_dir_all(&d).unwrap();
            let path = d.join(format!("{:x}.bin", unique()));
            std::fs::write(&path, &bytes).unwrap();
            if let Ok(mut list) = BreachList::open(&path) {
                let _ = list.lookup(&seed);
            }
            let _ = std::fs::remove_file(&path);
        }
    }
}
