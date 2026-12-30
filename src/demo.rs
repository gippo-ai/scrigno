//! Sample vault used for the check picture (never written to disk), in the current language.

use crate::vault::{Category, Item, KeyGenType, VaultData, VaultInfo, known, new_id};

/// Two passkeys for the check pictures: one in use and the one it took the place of. Neither holds a key.
pub fn passkeys(rp_id: &str, user_name: &str) -> Vec<crate::vault::Passkey> {
    [("new", false), ("old", true)]
        .map(|(id, replaced)| {
            let mut p = crate::vault::Passkey::default();
            p.id = id.into();
            p.rp_id = rp_id.into();
            p.user_name = user_name.into();
            p.created = crate::time::now() - if replaced { 90 * 86_400 } else { 86_400 };
            p.replaced = replaced;
            p
        })
        .into()
}

pub fn sample() -> VaultData {
    let mut d = VaultData::new("anna@example.com");
    let personal = d.vaults[0].id.clone();
    let work = new_id();
    d.vaults.push(VaultInfo {
        id: work.clone(),
        name: t!("Work", "Lavoro").into(),
        color: [0x8e, 0x5c, 0xf7],
        touched: 0,
    });

    let login = |title: &str, user: &str, pw: &str, url: &str, vault: &str, fav: bool, tags: &[&str]| {
        let mut i = Item::new(Category::Login, vault);
        i.title = title.into();
        i.username = user.into();
        i.password = pw.into();
        i.urls = vec![url.into()];
        i.favorite = fav;
        i.tags = tags.iter().map(|s| s.to_string()).collect();
        i
    };
    let mut items = vec![
        login(
            t!("Online banking", "Banca Online"),
            "anna.rossi",
            "Tq7!vR2#pLx9@mWz4sK",
            "https://banca.example.com",
            &personal,
            true,
            &[t!("finance", "finanza")],
        ),
        login(
            t!("Email", "Posta elettronica"),
            "anna@example.com",
            "lantern-Orbit-maple-quartz",
            "https://mail.example.com",
            &personal,
            true,
            &[],
        ),
        login(
            t!("Bookshop", "Negozio di libri"),
            "anna.r",
            "ciao1234",
            "http://libri.example.com",
            &personal,
            false,
            &["shopping"],
        ),
        login(
            t!("Photography forum", "Forum fotografia"),
            "annar",
            "ciao1234",
            "https://foto.example.org",
            &personal,
            false,
            &[],
        ),
        login(
            t!("Code repository", "Repository codice"),
            "anna-dev",
            "Zp4$Lq9!eR7@uX2#vB6",
            "https://git.example.dev",
            &work,
            true,
            &[t!("development", "sviluppo")],
        ),
        login(
            t!("Office ERP", "Gestionale ufficio"),
            "a.rossi",
            "summer2024",
            "https://erp.example.it",
            &work,
            false,
            &[],
        ),
    ];
    items[4].otp = "otpauth://totp/Git:anna-dev?secret=JBSWY3DPEHPK3PXP&issuer=Git".into();

    let mut key = Item::new(Category::SshKey, &personal);
    let laptop = t!("GitHub - laptop", "GitHub - portatile");
    key.title = laptop.into();
    key.tags = vec![t!("development", "sviluppo").into()];
    key.ssh = crate::ssh::keys::generate(KeyGenType::Ed25519, 0, laptop).ok();
    key.favorite = true;
    key.notes = t!(
        "Key for pushing and signing commits.",
        "Chiave per push e firma dei commit."
    )
    .into();
    items.push(key);

    let mut key2 = Item::new(Category::SshKey, &work);
    let production = t!("Production server", "Server di produzione");
    key2.title = production.into();
    key2.ssh = crate::ssh::keys::generate(KeyGenType::Ed25519, 0, production).ok();
    items.push(key2);

    let mut card = Item::new(Category::CreditCard, &personal);
    card.title = t!("Visa card", "Carta Visa").into();
    for (l, v) in [
        (known::CARDHOLDER, "Anna Rossi"),
        (known::NUMBER, "4111 1111 1111 1234"),
        (known::EXPIRY, "08/2029"),
        (known::SECURITY_CODE, "123"),
    ] {
        if let Some(f) = card.fields.iter_mut().find(|f| l.matches(&f.label)) {
            f.value = v.into();
        }
    }
    items.push(card);

    let mut note = Item::new(Category::SecureNote, &personal);
    note.title = t!("Home Wi-Fi codes", "Codici Wi-Fi di casa").into();
    note.notes = t!(
        "Network: CasaRossi\nPassword on the router, label on the back.",
        "Rete: CasaRossi\nPassword nel router, etichetta sul retro."
    )
    .into();
    items.push(note);

    let mut id = Item::new(Category::Identity, &personal);
    id.title = "Anna Rossi".into();
    for (l, v) in [
        (known::FIRST_NAME, "Anna"),
        (known::LAST_NAME, "Rossi"),
        (known::EMAIL, "anna@example.com"),
        (known::PHONE, "+39 02 5550 1234"),
        (known::ADDRESS, "Via Roma 1"),
        (known::POSTAL_CODE, "20121"),
        (known::CITY, "Milano"),
        (known::PROVINCE, "MI"),
        (known::COUNTRY, "IT"),
    ] {
        if let Some(f) = id.fields.iter_mut().find(|f| l.matches(&f.label)) {
            f.value = v.into();
        }
    }
    items.push(id);

    let mut api = Item::new(Category::ApiCredential, &work);
    api.title = t!("Weather service API", "Servizio meteo API").into();
    if let Some(f) = api.fields.first_mut() {
        f.value = "sk_test_51Hx8demo0000".into();
    }
    items.push(api);

    for (n, i) in items.iter_mut().enumerate() {
        i.updated -= (n as i64) * 86400;
        i.created = i.updated - 86400 * 30;
    }
    d.items = items;
    d
}
