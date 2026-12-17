//! Taking the program out of a release archive, in memory.
//!
//! Only one entry is read, the one `scripts/package.py` writes: `scrigno-v<version>-<target>/scrigno` (`scrigno.exe`
//! on Windows), a regular file. Nothing is unpacked to disk, so paths in the archive cannot point anywhere.

use super::Version;
use std::io::{Cursor, Read};

/// The largest program accepted (today's is about 17 MB).
const MAX_EXE: u64 = 256 << 20;

/// The path of the program inside the archive for `target`.
fn entry(version: Version, target: &str) -> String {
    let exe = if target.contains("windows") {
        "scrigno.exe"
    } else {
        "scrigno"
    };
    format!("scrigno-v{version}-{target}/{exe}")
}

fn damaged() -> String {
    t!(
        "The downloaded archive is damaged or not a Scrigno release.",
        "L'archivio scaricato è danneggiato o non è una release di Scrigno."
    )
    .to_string()
}

/// The program inside `archive` (tar.gz, or zip for Windows targets).
pub(super) fn program(archive: &[u8], version: Version, target: &str) -> Result<Vec<u8>, String> {
    let want = entry(version, target);
    let exe = if target.contains("windows") {
        from_zip(archive, &want)
    } else {
        from_tar_gz(archive, &want)
    }?;
    if exe.is_empty() {
        return Err(damaged());
    }
    Ok(exe)
}

fn read_bounded(r: impl Read, size: u64) -> Result<Vec<u8>, String> {
    if size > MAX_EXE {
        return Err(damaged());
    }
    let mut out = Vec::with_capacity(size as usize);
    r.take(MAX_EXE + 1).read_to_end(&mut out).map_err(|_| damaged())?;
    if out.len() as u64 != size {
        return Err(damaged());
    }
    Ok(out)
}

fn from_tar_gz(archive: &[u8], want: &str) -> Result<Vec<u8>, String> {
    let mut tar = tar::Archive::new(flate2::read::GzDecoder::new(archive));
    let mut found = None;
    for e in tar.entries().map_err(|_| damaged())? {
        let e = e.map_err(|_| damaged())?;
        let path = e.path().map_err(|_| damaged())?;
        if path.to_str() != Some(want) {
            continue;
        }
        // a link or a second entry with the same name is not what the release job writes
        if e.header().entry_type() != tar::EntryType::Regular || found.is_some() {
            return Err(damaged());
        }
        let size = e.header().size().map_err(|_| damaged())?;
        found = Some(read_bounded(e, size)?);
    }
    found.ok_or_else(damaged)
}

fn from_zip(archive: &[u8], want: &str) -> Result<Vec<u8>, String> {
    let mut zip = zip::ZipArchive::new(Cursor::new(archive)).map_err(|_| damaged())?;
    if zip.file_names().filter(|n| n.as_ref().is_ok_and(|n| n == want)).count() != 1 {
        return Err(damaged());
    }
    let f = zip.by_name(want).map_err(|_| damaged())?;
    if !f.is_file() || f.is_symlink() {
        return Err(damaged());
    }
    let size = f.size();
    read_bounded(f, size)
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;
    use std::io::Write;

    fn v() -> Version {
        Version::parse("9.9.9").unwrap()
    }

    /// A tar.gz with `files` (path, content), the way package.py lays them out.
    pub(in crate::update) fn tar_gz(files: &[(&str, &[u8])]) -> Vec<u8> {
        let mut b = tar::Builder::new(flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast()));
        for (path, data) in files {
            let mut h = tar::Header::new_gnu();
            h.set_size(data.len() as u64);
            h.set_mode(0o755);
            h.set_cksum();
            b.append_data(&mut h, path, *data).unwrap();
        }
        b.into_inner().unwrap().finish().unwrap()
    }

    fn zip_of(files: &[(&str, &[u8])]) -> Vec<u8> {
        let mut w = zip::ZipWriter::new(Cursor::new(Vec::new()));
        for (path, data) in files {
            w.start_file(*path, zip::write::SimpleFileOptions::default()).unwrap();
            w.write_all(data).unwrap();
        }
        w.finish().unwrap().into_inner()
    }

    const MAC: &str = "aarch64-apple-darwin";
    const WIN: &str = "x86_64-pc-windows-msvc";

    #[test]
    fn the_program_comes_out_of_a_tar_gz() {
        let a = tar_gz(&[
            ("scrigno-v9.9.9-aarch64-apple-darwin/README.md", b"readme"),
            ("scrigno-v9.9.9-aarch64-apple-darwin/scrigno", b"\x7fprogram"),
        ]);
        assert_eq!(program(&a, v(), MAC).unwrap(), b"\x7fprogram");
    }

    #[test]
    fn the_program_comes_out_of_a_zip() {
        let a = zip_of(&[
            ("scrigno-v9.9.9-x86_64-pc-windows-msvc/LICENSE", b"gpl"),
            ("scrigno-v9.9.9-x86_64-pc-windows-msvc/scrigno.exe", b"MZprogram"),
        ]);
        assert_eq!(program(&a, v(), WIN).unwrap(), b"MZprogram");
    }

    #[test]
    fn a_missing_misplaced_or_doubled_program_is_refused() {
        assert!(
            program(
                &tar_gz(&[("scrigno-v9.9.9-aarch64-apple-darwin/README.md", b"x")]),
                v(),
                MAC
            )
            .is_err()
        );
        // another version's folder
        assert!(
            program(
                &tar_gz(&[("scrigno-v9.9.8-aarch64-apple-darwin/scrigno", b"x")]),
                v(),
                MAC
            )
            .is_err()
        );
        assert!(
            program(
                &tar_gz(&[("scrigno-v9.9.9-aarch64-apple-darwin/bin/scrigno", b"x")]),
                v(),
                MAC
            )
            .is_err()
        );
        let twice = tar_gz(&[
            ("scrigno-v9.9.9-aarch64-apple-darwin/scrigno", b"one"),
            ("scrigno-v9.9.9-aarch64-apple-darwin/scrigno", b"two"),
        ]);
        assert!(program(&twice, v(), MAC).is_err());
        assert!(
            program(
                &tar_gz(&[("scrigno-v9.9.9-aarch64-apple-darwin/scrigno", b"")]),
                v(),
                MAC
            )
            .is_err()
        );
        assert!(program(&zip_of(&[("scrigno.exe", b"MZ")]), v(), WIN).is_err());
        assert!(program(b"not an archive", v(), MAC).is_err());
        assert!(program(b"not an archive", v(), WIN).is_err());
    }

    #[test]
    fn a_link_in_place_of_the_program_is_refused() {
        let mut b = tar::Builder::new(flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast()));
        let mut h = tar::Header::new_gnu();
        h.set_entry_type(tar::EntryType::Symlink);
        h.set_size(0);
        b.append_link(&mut h, "scrigno-v9.9.9-aarch64-apple-darwin/scrigno", "/bin/sh")
            .unwrap();
        let a = b.into_inner().unwrap().finish().unwrap();
        assert!(program(&a, v(), MAC).is_err());
    }

    mod hostile_input {
        use super::*;
        use proptest::prelude::*;

        proptest! {
            #[test]
            fn any_bytes_are_refused_or_read_without_panicking(bytes in proptest::collection::vec(any::<u8>(), 0..600)) {
                let _ = program(&bytes, v(), MAC);
                let _ = program(&bytes, v(), WIN);
            }
        }
    }
}
