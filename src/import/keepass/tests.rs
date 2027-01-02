//! Databases made by KeePassXC, and others written here (`writer`), with made-up contents.

use super::*;
use crate::import::item::past;
use crate::import::{LeftOut, Source};
use crate::totp::Totp;
use crate::vault::{Category, Field, FieldKind, Item};
use writer::{AES, AES_KDF, ARGON2ID, CHACHA20, V3, V4, Writer};

mod contents;
mod hostile;
mod writer;

fn password(text: &str) -> Keys {
    Keys {
        password: Zeroizing::new(text.into()),
        key_file: None,
    }
}

fn open(file: Vec<u8>, keys: &Keys) -> Result<Found, String> {
    Locked::new(file)?.open(keys)
}

/// A database with these entries in its first folder, opened again.
fn with(writer: &Writer, entries: &str) -> Found {
    open(writer.file(&password("a"), &database("", entries)), &password("a")).unwrap()
}

fn database(meta: &str, inside: &str) -> String {
    format!(
        "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n<KeePassFile><Meta><HeaderHash>{{HASH}}</HeaderHash>{meta}</Meta><Root>\
         <Group><UUID>AQEBAQEBAQEBAQEBAQEBAQ==</UUID><Name>Root</Name>{inside}</Group></Root></KeePassFile>"
    )
}

/// An entry with these values; one that starts with `‹` is protected.
fn entry(values: &[(&str, &str)]) -> String {
    let one = |(key, value): &(&str, &str)| {
        let mark = if value.starts_with('‹') {
            " Protected=\"True\""
        } else {
            ""
        };
        format!("<String><Key>{key}</Key><Value{mark}>{value}</Value></String>")
    };
    format!("<Entry>{}</Entry>", values.iter().map(one).collect::<String>())
}

fn field<'a>(item: &'a Item, label: &str) -> Option<&'a Field> {
    item.fields.iter().find(|f| f.label == label)
}

/// The same made-up contents, written by KeePassXC 2.8 as version 3.1 and as version 4.1.
const KEEPASSXC: [&[u8]; 2] = [
    include_bytes!("testdata/keepassxc.kdbx"),
    include_bytes!("testdata/keepassxc-4.kdbx"),
];

#[test]
fn a_database_of_keepassxc_comes_whole() {
    for file in KEEPASSXC {
        comes_whole(open(file.to_vec(), &password("correct horse")).unwrap());
    }
}

fn comes_whole(found: Found) {
    let left_out = LeftOut {
        binned: 1,
        ..Default::default()
    };
    assert_eq!((found.source, found.left_out), (Source::KeePass, left_out));
    let item = |title: &str| found.items().find(|i| i.title == title).unwrap();

    let mail = item("Mail");
    assert_eq!(
        (mail.username.as_str(), mail.password.as_str()),
        ("anna", "s3cret & <b> “è”")
    );
    assert_eq!(mail.urls, ["https://mail.example.com", "https://webmail.example.com"]);
    assert_eq!(mail.notes, "first line\nsecond line");
    assert_eq!(mail.tags, ["home", "mail"]);
    assert_eq!((mail.created, mail.updated), (1_577_836_800, 1_622_541_600));
    assert!(Totp::parse(&mail.otp).is_some_and(|t| t.account == "anna"));
    let old = [(1_622_541_600, "two".to_string()), (1_585_699_200, "one".to_string())];
    assert_eq!(mail.password_history, old, "each with the day it was changed");
    assert_eq!(field(mail, "PIN").unwrap().kind, FieldKind::Concealed);
    assert_eq!(field(mail, "Customer").unwrap().kind, FieldKind::Text);
    assert!(field(mail, "Expires").unwrap().value.starts_with("2030-05-01"));
    let [file] = &mail.attachments[..] else {
        panic!("one file")
    };
    assert_eq!(
        (file.name.as_str(), file.content.bytes()),
        ("codes.txt", &b"recovery codes: 1111 2222\n"[..])
    );

    let same = item("Same password");
    assert_eq!((&same.username, &same.password), (&mail.username, &mail.password));
    assert_eq!(same.tags, ["Work"]);
    let passkey = &item("Passkey").passkeys[0];
    assert_eq!(
        (passkey.rp_id.as_str(), passkey.user_name.as_str()),
        ("example.com", "me@example.com")
    );
    assert!(item("Passkey").fields.is_empty(), "nothing of it is left in the open");
    assert_eq!(item("Only a note").category, Category::SecureNote);
    let folder = item("Servers");
    assert_eq!(
        (folder.category, folder.notes.as_str()),
        (Category::SecureNote, "Ask Bruno before a restart")
    );

    // the login with the key attached, and the key unlocked with its password
    let server: Vec<_> = found.items().filter(|i| i.title == "Server").collect();
    assert_eq!(server.len(), 2);
    assert_eq!(
        server[0]
            .attachments
            .iter()
            .map(|a| a.name.as_str())
            .collect::<Vec<_>>(),
        ["id_ed25519"]
    );
    assert_eq!(
        (server[1].category, &server[1].tags),
        (Category::SshKey, &vec!["Work/Servers".to_string()])
    );
    assert_eq!(server[1].ssh.as_ref().unwrap().key_type, "Ed25519");

    // a code that would be wrong is left to read
    assert!(item("Steam").otp.is_empty() && field(item("Steam"), "TOTP Seed").is_some());
    let code = Totp::parse(&item("Old code").otp).unwrap();
    assert_eq!((code.digits, code.period), (8, 60));
}

#[test]
fn every_kind_of_database_opens() {
    let xml = database(
        "",
        &entry(&[("Title", "One"), ("Password", "‹pass&amp;word›"), ("PIN", "‹12›")]),
    );
    for writer in [
        V3,
        Writer { major: 2, ..V3 },
        Writer { packed: false, ..V3 },
        Writer {
            cipher: CHACHA20,
            stream: 3,
            ..V3
        },
        V4,
        Writer {
            packed: false,
            stream: 2,
            ..V4
        },
        Writer { cipher: CHACHA20, ..V4 },
        Writer { kdf: ARGON2ID, ..V4 },
        Writer {
            kdf: AES_KDF,
            cipher: AES,
            ..V4
        },
    ] {
        let file = writer.file(&password("à la carte"), &xml);
        let found = open(file, &password("à la carte")).unwrap();
        let item = found.items().next().unwrap();
        assert_eq!((item.title.as_str(), item.password.as_str()), ("One", "pass&word"));
        assert_eq!(
            field(item, "PIN").unwrap().value,
            "12",
            "the stream goes on from one value to the next"
        );
    }
}

#[test]
fn a_wrong_key_and_a_damaged_file_are_told_apart() {
    for writer in [V3, V4] {
        let file = writer.file(&password("right"), &database("", ""));
        assert!(open(file.clone(), &password("right")).is_ok());
        let said = |file: Vec<u8>, keys: &Keys| open(file, keys).err().unwrap();
        assert_eq!(said(file.clone(), &password("wrong")), wrong_key());
        assert_eq!(said(file.clone(), &password("")), wrong_key());
        let mut short = file.clone();
        short.truncate(file.len() - 40);
        assert_ne!(said(short, &password("right")), "");
        // the cipher's first field, which is then no longer one that is known, or the last byte
        let mut changed = file.clone();
        *changed.last_mut().unwrap() ^= 1;
        assert!(open(changed, &password("right")).is_err() || writer.major == 3);
    }
    // version 4: the end is as well guarded as the start
    let mut file = V4.file(&password("a"), &database("", ""));
    let end = file.len() - 50;
    file[end] ^= 1;
    assert_eq!(open(file, &password("a")).err(), Some(damaged()));
    // version 3.1: the header is vouched for by what is inside
    let file = V3.file(&password("a"), &database("", "").replace("{HASH}", "AAAA"));
    assert_eq!(open(file, &password("a")).err(), Some(damaged()));
}

#[test]
fn a_key_file_of_every_kind_is_read_as_the_programs_do() {
    let key = [0x5A; 32];
    let hex = "5a".repeat(32);
    let v1 = "<?xml version=\"1.0\"?><KeyFile><Meta><Version>1.00</Version></Meta><Key><Data>\
              WlpaWlpaWlpaWlpaWlpaWlpaWlpaWlpaWlpaWlpaWlo=</Data></Key></KeyFile>";
    let v2 = |sum: &str| {
        format!(
            "<KeyFile><Meta><Version>2.0</Version></Meta><Key><Data Hash=\"{sum}\">\n {} {}\n</Data></Key></KeyFile>",
            &hex[..32],
            &hex[32..]
        )
    };
    let sum: String = <sha2::Sha256 as sha2::Digest>::digest(key)[..4]
        .iter()
        .map(|b| format!("{b:02X}"))
        .collect();
    for file in [&key[..], hex.as_bytes(), v1.as_bytes(), v2(&sum).as_bytes()] {
        assert_eq!(*key::from_file(file).unwrap(), key);
    }
    assert!(
        key::from_file(v2("00000000").as_bytes()).is_err(),
        "a slip in a copy made by hand"
    );
    let any = key::from_file(b"a picture of the sea").unwrap();
    assert_eq!(
        *any,
        <[u8; 32]>::from(<sha2::Sha256 as sha2::Digest>::digest(b"a picture of the sea"))
    );

    let keys = |text: &str| Keys {
        key_file: Some(Zeroizing::new(key.to_vec())),
        ..password(text)
    };
    for text in ["", "both"] {
        let file = V4.file(&keys(text), &database("", ""));
        assert!(open(file.clone(), &keys(text)).is_ok());
        assert_eq!(open(file, &password(text)).err(), Some(wrong_key()));
    }
}

#[test]
fn what_cannot_be_opened_is_said_before_the_password_is_asked() {
    let said = |file: Vec<u8>| Locked::new(file).err().unwrap();
    let base = V4.file(&password("a"), &database("", ""));
    let mut old = base.clone();
    old[4..8].copy_from_slice(&0xB54B_FB65_u32.to_le_bytes());
    assert!(said(old).contains("version 1"));
    let mut new = base.clone();
    new[10] = 5;
    assert!(said(new).contains("version 5"));
    let mut twofish = base.clone();
    twofish[17..33].copy_from_slice(&0xAD68F29F_576F_4BB9_A36A_D47AF965346C_u128.to_be_bytes());
    assert!(said(twofish).contains("Twofish"));
    assert_eq!(said(base[..60].to_vec()), damaged());
    assert!(!is_one(b"PK\x03\x04") && is_one(&base[..4]) && !is_one(b""));
}

#[test]
fn a_file_cannot_ask_for_more_work_than_the_limits() {
    let asks = |kdf, rounds, memory| {
        let writer = Writer {
            kdf,
            rounds,
            memory,
            ..V4
        };
        // only its header is read: nothing here pays for the key
        let read = Locked::new(writer.header_alone());
        read.err()
    };
    let gib = 1024 * 1024 * 1024;
    assert_eq!(asks(ARGON2ID, 64, gib), None);
    for (kdf, rounds, memory) in [
        (ARGON2ID, 1, gib + 1024),
        (ARGON2ID, 65, gib),
        (ARGON2ID, u64::MAX, 8192),
        (ARGON2ID, 1, u64::MAX),
        (AES_KDF, 1_000_000_001, 0),
    ] {
        let said = asks(kdf, rounds, memory).unwrap();
        assert!(said.contains("more work"), "{said}");
    }
    assert_eq!(asks(ARGON2ID, 0, 8192), Some(damaged()));
    assert_eq!(asks(ARGON2ID, 1, 0), Some(damaged()));
}

/// By hand: how long the most work that is accepted takes.
#[test]
#[ignore = "takes a minute or more"]
fn the_most_work_takes_about_a_minute() {
    let gib = 1024 * 1024 * 1024;
    for (kdf, rounds, memory) in [(AES_KDF, 1_000_000_000, 0), (ARGON2ID, 64, gib)] {
        let writer = Writer {
            kdf,
            rounds,
            memory,
            ..V4
        };
        let header = Locked::new(writer.header_alone()).unwrap().header;
        let start = std::time::Instant::now();
        cost::derive(&header.cost, &[1; 32]).unwrap();
        println!("{kdf:032X}: {:?}", start.elapsed());
    }
}

mod hostile_input {
    use super::*;
    use proptest::prelude::*;

    proptest! {
        #[test]
        fn any_bytes_are_refused_without_a_panic(bytes in proptest::collection::vec(any::<u8>(), 0..600)) {
            let _ = key::from_file(&bytes);
            let mut file = vec![0x03, 0xD9, 0xA2, 0x9A, 0x67, 0xFB, 0x4B, 0xB5, 1, 0];
            file.extend(&bytes);
            let _ = Locked::new(file);
            let _ = Locked::new(bytes);
        }

        #[test]
        fn a_changed_database_never_panics(at in 0..3000_usize, to in any::<u8>(), old in any::<bool>()) {
            let writer = if old { V3 } else { V4 };
            let mut file = writer.file(&password("a"), &database("", &entry(&[("Title", "‹x›")])));
            let at = at % file.len();
            // a cost within the limits could still take seconds
            prop_assume!(!(100..250).contains(&at));
            file[at] = to;
            let _ = open(file, &password("a"));
        }

        #[test]
        fn values_come_out_as_they_went_in(values in proptest::collection::vec("[^‹›\\p{C}]{0,40}", 1..6)) {
            let escaped = |v: &String| v.replace('&', "&amp;").replace('<', "&lt;");
            let text: String = values.iter().map(|v| entry(&[("Title", "x"), ("Password", &format!("‹{}›", escaped(v)))])).collect();
            for writer in [V3, V4] {
                let found = with(&writer, &text);
                let back: Vec<&str> = found.items().map(|i| i.password.as_str()).collect();
                prop_assert_eq!(&back, &values);
            }
        }
    }
}
