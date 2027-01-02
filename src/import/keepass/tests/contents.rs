//! What is in a database: folders, references, codes, files.

use super::*;

fn only(entries: &str) -> Item {
    let found = with(&V4, entries);
    assert_eq!(found.items().count(), 1);
    found.items().next().unwrap().clone()
}

#[test]
fn folders_become_tags_and_the_bin_is_left_out() {
    let one = |title| entry(&[("Title", title), ("Password", "‹x›")]);
    let bin = "AgICAgICAgICAgICAgICAg==";
    let inside = format!(
        "{}<Group><Name>Work</Name>{}<Group><Name>Servers</Name>{}</Group></Group>\
         <Group><UUID>{bin}</UUID><Name>Bin</Name>{}<Group><Name>Old</Name>{}</Group></Group>",
        one("top"),
        one("work"),
        one("deep"),
        one("gone"),
        one("long gone")
    );
    let read = |meta: &str| open(V4.file(&password("a"), &database(meta, &inside)), &password("a")).unwrap();
    let found = read(&format!(
        "<RecycleBinEnabled>True</RecycleBinEnabled><RecycleBinUUID>{bin}</RecycleBinUUID>"
    ));
    let tags: Vec<_> = found.items().map(|i| (i.title.as_str(), i.tags.join("|"))).collect();
    let right = [("top", ""), ("work", "Work"), ("deep", "Work/Servers")].map(|(a, b)| (a, b.to_string()));
    assert_eq!(tags, right);
    assert_eq!(found.left_out.binned, 2);
    // one that was turned off is a folder like the others, and so is every folder where there never was one
    let off = format!("<RecycleBinEnabled>False</RecycleBinEnabled><RecycleBinUUID>{bin}</RecycleBinUUID>");
    for meta in [
        &off[..],
        "",
        "<RecycleBinUUID>AAAAAAAAAAAAAAAAAAAAAA==</RecycleBinUUID>",
    ] {
        assert_eq!((read(meta).items().count(), read(meta).left_out.binned), (5, 0));
    }
}

#[test]
fn a_reference_is_followed_and_one_that_leads_nowhere_stays() {
    let id = "<UUID>AwMDAwMDAwMDAwMDAwMDAw==</UUID>";
    let first = entry(&[
        ("Title", "First"),
        ("UserName", "anna"),
        ("Password", "‹one›"),
        ("URL", "{REF:T@I:{x}"),
    ]);
    let first = first.replace("<Entry>", &format!("<Entry>{id}"));
    let hex = "03".repeat(16);
    let second = entry(&[
        ("Title", "Second"),
        ("UserName", "{ref:u@t:first}@example.com"),
        ("Password", &format!("‹{{REF:P@I:{hex}}}›")),
        ("Notes", "{REF:P@I:00} {REF:X@I:1} {REF: {TITLE} {REF:U@T:Third}"),
    ]);
    let third = entry(&[
        ("Title", "Third"),
        ("UserName", "{REF:U@T:Second}"),
        ("Password", "‹{REF:P@T:Third}›"),
    ]);
    let found = with(&V4, &[first, second, third].concat());
    let items: Vec<&Item> = found.items().collect();
    assert_eq!(
        (items[1].username.as_str(), items[1].password.as_str()),
        ("anna@example.com", "one")
    );
    assert_eq!(
        items[1].notes,
        "{REF:P@I:00} {REF:X@I:1} {REF: {TITLE} {REF:U@T:Third}".replace("{REF:U@T:Third}", "anna@example.com")
    );
    assert_eq!(items[2].username, "anna@example.com", "a reference to a reference");
    assert_eq!(items[2].password, "{REF:P@T:Third}", "one to itself ends");
}

#[test]
fn references_that_multiply_do_not_fill_the_memory() {
    let bomb = "{REF:N@T:b}".repeat(200);
    let found = with(&V4, &entry(&[("Title", "b"), ("Notes", &bomb)]));
    let len = found.items().next().unwrap().notes.len();
    assert!(len < 128 * 1024 * 1024, "{len}");
}

#[test]
fn a_one_time_code_is_read_in_every_way_it_is_written() {
    let code = |values: &[(&str, &str)]| only(&entry(&[&[("Title", "A b"), ("Password", "‹x›")], values].concat()));
    let right = |digits, period, hash: &str| {
        format!("otpauth://totp/A%20b?secret=GEZDGNBVGY3TQOJQ&algorithm={hash}&digits={digits}&period={period}")
    };
    let b32 = "gezd gnbv gy3t qojq";
    for (values, want) in [
        (
            &[("TOTP Seed", b32), ("TOTP Settings", "30;6")][..],
            right(6, 30, "SHA1"),
        ),
        (&[("TOTP Seed", b32)], right(6, 30, "SHA1")),
        (
            &[(
                "otp",
                "key=GEZDGNBVGY3TQOJQ&amp;size=8&amp;step=60&amp;otpHashMode=Sha256",
            )],
            right(8, 60, "SHA256"),
        ),
        (
            &[("TimeOtp-Secret", "1234567890"), ("TimeOtp-Algorithm", "HMAC-SHA-512")],
            right(6, 30, "SHA512"),
        ),
        (
            &[
                ("TimeOtp-Secret-Hex", "31 32 33 34 35 36 37 38 39 30"),
                ("TimeOtp-Length", "7"),
            ],
            right(7, 30, "SHA1"),
        ),
        (
            &[("TimeOtp-Secret-Base32", b32), ("TimeOtp-Period", "45")],
            right(6, 45, "SHA1"),
        ),
        (&[("TimeOtp-Secret-Base64", "MTIzNDU2Nzg5MA==")], right(6, 30, "SHA1")),
    ] {
        let item = code(values);
        assert_eq!(item.otp.to_uppercase(), want.to_uppercase(), "{values:?}");
        assert!(item.fields.is_empty(), "{:?}", item.fields);
        assert_eq!(Totp::parse(&item.otp).unwrap().secret, b"1234567890");
    }
    // what Scrigno would get wrong stays as it is, every value of it
    for values in [
        &[("TOTP Seed", b32), ("TOTP Settings", "30;S")][..],
        &[("TOTP Seed", b32), ("TOTP Settings", "30;10")],
        &[("otp", "otpauth://totp/x?secret=GEZDGNBV&amp;encoder=steam")],
        &[("otp", "otpauth://totp/x?secret=GEZDGNBV&amp;digits=10")],
        &[("otp", "otpauth://hotp/x?secret=GEZDGNBV&amp;counter=1")],
        &[("otp", "key=GEZDGNBV&amp;type=Hotp&amp;counter=3")],
        &[("HmacOtp-Secret", "1234567890"), ("HmacOtp-Counter", "4")],
        &[("TimeOtp-Secret-Hex", "zz")],
    ] {
        let item = code(values);
        assert_eq!((item.otp.as_str(), item.fields.len()), ("", values.len()), "{values:?}");
    }
}

#[test]
fn files_come_from_where_each_version_keeps_them() {
    let file = |name: &str, value: &str| format!("<Binary><Key>{name}</Key>{value}</Binary>");
    let holds = |files: &[String]| {
        let all = entry(&[("Title", "x")]);
        all.replace("</Entry>", &format!("{}</Entry>", files.concat()))
    };
    let writer = Writer {
        files: &[b"zero".to_vec(), vec![], vec![1; crate::vault::MAX_FILE + 1]],
        ..V4
    };
    let refs = [
        file("../a.txt", "<Value Ref=\"0\"/>"),
        file("empty", "<Value Ref=\"1\"/>"),
        file("large", "<Value Ref=\"2\"/>"),
        file("missing", "<Value Ref=\"3\"/>"),
    ];
    let found = with(&writer, &holds(&refs));
    let item = found.items().next().unwrap();
    let names: Vec<_> = item.attachments.iter().map(|a| (a.name.as_str(), a.size())).collect();
    assert_eq!(names, [("_a.txt", 4), ("empty", 0)]);
    assert_eq!(found.left_out.files, 2);

    // gzip of "packed"; a protected one; one written in the entry itself
    let packed = "H4sIAAAAAAAC/ytITM5OTQEAELT2IQYAAAA=";
    let meta = format!(
        "<Binaries><Binary ID=\"7\" Compressed=\"True\">{packed}</Binary><Binary ID=\"8\" Protected=\"True\">‹secret›</Binary></Binaries>"
    );
    let refs = [
        file("p", "<Value Ref=\"7\"/>"),
        file("s", "<Value Ref=\"8\"/>"),
        file("i", "<Value>aGVyZQ==</Value>"),
    ];
    let xml = database(&meta, &holds(&refs));
    let found = open(V3.file(&password("a"), &xml), &password("a")).unwrap();
    let item = found.items().next().unwrap();
    let files: Vec<_> = item.attachments.iter().map(|a| a.content.bytes()).collect();
    assert_eq!(files, [&b"packed"[..], b"secret", b"here"]);
}

#[test]
fn times_are_read_in_both_ways_and_odd_ones_are_now() {
    let at = |text: &str| {
        let times = format!("<Times><CreationTime>{text}</CreationTime></Times></Entry>");
        only(&entry(&[("Title", "x")]).replace("</Entry>", &times)).created
    };
    assert_eq!(at("2020-01-01T00:00:00Z"), 1_577_836_800);
    // the same moment in seconds from the year 1
    assert_eq!(at("ANid1Q4AAAA="), 1_577_836_800);
    for odd in ["", "x", "AAAAAAAAAAA=", "////////////", "//////////8="] {
        assert!((past(None) - at(odd)).abs() < 5, "{odd}");
    }
}

#[test]
fn a_passkey_that_could_not_sign_in_is_counted() {
    let found = with(
        &V4,
        &entry(&[
            ("Title", "x"),
            ("KPEX_PASSKEY_RELYING_PARTY", "example.com"),
            (
                "KPEX_PASSKEY_PRIVATE_KEY_PEM",
                "‹-----BEGIN PRIVATE KEY-----\nAAAA\n-----END PRIVATE KEY-----›",
            ),
        ]),
    );
    assert_eq!(found.left_out.passkeys, 1);
    assert!(found.items().next().unwrap().fields.is_empty());
}

#[test]
fn a_key_the_agent_cannot_use_stays_in_its_item() {
    let settings = "<EntrySettings><Location><SelectedType>attachment</SelectedType><AttachmentName>k</AttachmentName></Location></EntrySettings>";
    let writer = Writer {
        files: &[b"PuTTY-User-Key-File-3: ssh-ed25519".to_vec(), settings.into()],
        ..V4
    };
    let files = "<Binary><Key>k</Key><Value Ref=\"0\"/></Binary><Binary><Key>KeeAgent.settings</Key><Value Ref=\"1\"/></Binary></Entry>";
    let found = with(&writer, &entry(&[("Title", "x")]).replace("</Entry>", files));
    assert_eq!((found.items().count(), found.left_out.keys), (1, 1));
    assert_eq!(found.items().next().unwrap().attachments.len(), 2);
}

#[test]
fn importing_the_same_database_again_adds_nothing() {
    let read = || open(KEEPASSXC[0].to_vec(), &password("correct horse")).unwrap();
    let mut data = crate::vault::VaultData::new("x");
    let into = data.vaults[0].id.clone();
    let first = crate::import::add(&mut data, read(), &into, false);
    assert_eq!((first.items, first.already, first.passkeys, first.files), (9, 0, 1, 2));
    let again = crate::import::add(&mut data, read(), &into, false);
    assert_eq!((again.items, again.already, again.passkeys, again.files), (0, 9, 0, 0));
}
