//! What each `--view` of the check pictures (`--screenshot`) shows: the sample vault, opened at one place or with one
//! request waiting. Nothing here runs in normal use.

use super::App;
use super::state::{Nav, Screen, Screenshot, ShotArgs};
use crate::vault::{Category, Session};
use eframe::egui;

/// The browser that asks, in the check pictures.
fn sample_browser() -> crate::hub::PeerInfo {
    let browser = "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome";
    crate::hub::PeerInfo {
        pid: 4242,
        path: "/Applications/Scrigno.app/Contents/MacOS/scrigno".into(),
        session: 1,
        requester_path: browser.into(),
        requester_exe: Some([7; 32]),
        chain: vec![(4100, browser.into())],
        is_scrigno: true,
    }
}

impl App {
    /// Queue a request from an AI agent through `scrigno mcp`, as the approval window shows it (`--view cli`).
    fn show_cli_request(&mut self, data: &mut crate::vault::VaultData) {
        use crate::cli::hub::{Incoming, PeerInfo, Question};
        let Some(item) = data.items.iter_mut().find(|i| i.category == Category::Login) else {
            return;
        };
        item.cli_access = true;
        let vault = data.vaults.iter().find(|v| v.id == item.vault).map(|v| v.name.clone());
        let reference = crate::cli::reference::Reference {
            vault: vault.unwrap_or_default(),
            item: item.title.clone(),
            field: "password".into(),
        };
        let purpose = "scrigno mcp -- sh -c 'curl -fsS -H \"Authorization: Bearer $TOKEN\" \
                       https://api.github.com/user/repos?per_page=100 | jq -r \".[].full_name\"'    \
                       [in /home/me/code/website]";
        let peer = PeerInfo {
            pid: 4242,
            path: "/usr/local/bin/scrigno".into(),
            session: 1,
            requester_path: "/usr/local/bin/claude".into(),
            requester_exe: Some([7; 32]),
            chain: vec![(4100, "/usr/local/bin/claude".into()), (3900, "/bin/zsh".into())],
            is_scrigno: true,
        };
        let request = Incoming::detached(
            Question {
                refs: vec![reference],
                purpose: purpose.into(),
            },
            peer,
        );
        let _ = self.broker.intake(vec![request], data);
    }

    /// Queue a request from a browser on a site with two logins (`--view browser`).
    fn show_browser_request(&mut self, data: &mut crate::vault::VaultData) {
        use crate::browser::address::Address;
        use crate::browser::protocol::{Question, Want};
        let Some(item) = data.items.iter().find(|i| i.category == Category::Login) else {
            return;
        };
        let Some(page) = item.urls.first().and_then(|u| Address::saved(u)) else {
            return;
        };
        let mut second = item.clone();
        second.id = "second".into();
        second.username = "anna@work.example.com".into();
        data.items.push(second);
        let question = Question {
            page,
            want: vec![Want::Username, Want::Password],
            login: None,
            passkey: None,
            keep: None,
            details: None,
        };
        let request = crate::hub::Incoming::detached(question, sample_browser());
        let _ = self.browser.broker.intake(vec![request], data);
    }

    /// Queue a site's request for a passkey (`--view passkey` and `--view passkey-new`).
    fn show_passkey_request(&mut self, data: &mut crate::vault::VaultData, new: bool) {
        use crate::browser::address::Address;
        use crate::browser::ceremony::{Ceremony, Kind, Verify};
        use crate::browser::protocol::Question;
        let Some(item) = data.items.iter_mut().find(|i| i.category == Category::Login) else {
            return;
        };
        let Some(page) = item.urls.first().and_then(|u| Address::saved(u)) else {
            return;
        };
        let rp_id = page.host().to_string();
        let kind = if new {
            Kind::Create {
                user_handle: "AA".into(),
                user_name: item.username.clone(),
                display_name: String::new(),
                exclude: vec![],
            }
        } else {
            item.passkeys = crate::demo::passkeys(&rp_id, &item.username);
            Kind::Get { allow: vec![] }
        };
        let ceremony = Ceremony {
            rp_id,
            challenge: vec![1],
            verify: if new { Verify::Preferred } else { Verify::Required },
            kind,
        };
        let question = Question {
            page,
            want: vec![],
            login: None,
            passkey: Some(ceremony),
            keep: None,
            details: None,
        };
        let request = crate::hub::Incoming::detached(question, sample_browser());
        let _ = self.browser.passkeys.intake(vec![request], data);
    }

    /// Queue a login typed in a page: a new one, or a new password for one that is there (`--view save` and
    /// `--view save-update`); or, with `make`, a password wanted (`--view make` and `--view make-update`).
    fn show_save_request(&mut self, data: &mut crate::vault::VaultData, update: bool, make: bool) {
        use crate::browser::address::Address;
        use crate::browser::protocol::Question;
        use crate::browser::saving::{Keep, Typed, Wanted};
        let Some(item) = data.items.iter().find(|i| i.category == Category::Login) else {
            return;
        };
        let address = item.urls.first().filter(|_| update).map(String::as_str);
        let Some(page) = Address::saved(address.unwrap_or("https://shop.example.com")) else {
            return;
        };
        let username = if update {
            item.username.as_str()
        } else {
            "anna@example.com"
        };
        let keep = if make {
            Keep::Wanted(Wanted {
                username: username.into(),
                change: update,
                current: update,
                max: None,
            })
        } else {
            Keep::Typed(Typed {
                username: username.into(),
                password: "a-made-up-password".into(),
                change: update,
            })
        };
        let question = Question {
            page,
            want: vec![],
            login: None,
            passkey: None,
            keep: Some(keep),
            details: None,
        };
        if let Some(item) = data.items.iter_mut().find(|i| make && i.category == Category::Login) {
            item.password_history = vec![(crate::time::now() - 120, "earlier".into())];
        }
        let request = crate::hub::Incoming::detached(question, sample_browser());
        let _ = self.browser.saving.intake(vec![request], data);
    }

    /// Queue a shop's request for a card and an address (`--view details`), or for the address alone where the card is in a
    /// frame (`--view details-framed`).
    fn show_details_request(&mut self, data: &mut crate::vault::VaultData, framed: bool) {
        use crate::browser::address::Address;
        use crate::browser::details::{Detail, Details, Part};
        use crate::browser::protocol::Question;
        use crate::vault::known;
        let Some(page) = Address::saved("https://shop.example.com") else {
            return;
        };
        if let Some(mut old) = data.items.iter().find(|i| i.category == Category::CreditCard).cloned() {
            old.id = "old".into();
            old.title = "Mastercard".into();
            for (known, value) in [(known::NUMBER, "5555 5555 5555 9876"), (known::EXPIRY, "03/2024")] {
                if let Some(f) = old.fields.iter_mut().find(|f| known.matches(&f.label)) {
                    f.value = value.into();
                }
            }
            old.updated -= 1;
            data.items.push(old);
        }
        let card = [Detail::Number, Detail::Expiry, Detail::Code];
        let person = [
            Detail::Full,
            Detail::Email,
            Detail::Street,
            Detail::Postal,
            Detail::City,
            Detail::Province,
        ];
        let details = Details {
            kinds: card.into_iter().filter(|_| !framed).chain(person).collect(),
            part: framed.then_some(Part::Shipping),
            framed,
        };
        let question = Question {
            page,
            want: vec![],
            login: None,
            passkey: None,
            keep: None,
            details: Some(details),
        };
        let request = crate::hub::Incoming::detached(question, sample_browser());
        let _ = self.browser.details.intake(vec![request], data);
    }

    /// Sets the window up to show one view of the sample vault in one theme, then close (`--screenshot`).
    pub(super) fn prepare_screenshot(&mut self, ctx: &egui::Context, args: ShotArgs) {
        ctx.set_theme(if args.dark {
            egui::Theme::Dark
        } else {
            egui::Theme::Light
        });
        let mut data = crate::demo::sample();
        self.account_hint = data.account_name.clone();
        let first = |c: Category| data.items.iter().find(|i| i.category == c).map(|i| i.id.clone());
        self.screen = Screen::Main;
        self.nav = Nav::All;
        let mut open_menu = false;
        match args.view.as_str() {
            "home" => self.nav = Nav::Home,
            "login" => self.selected = first(Category::Login),
            "security" => self.nav = Nav::Watchtower,
            "ssh" => self.nav = Nav::SshAgent,
            "settings" => self.nav = Nav::Settings,
            "updates" => {
                self.nav = Nav::Settings;
                self.settings_tab = crate::ui::state::SettingsTab::General;
            }
            "update" => self.updates.preview(crate::update::Release::sample()),
            "lock" => self.screen = Screen::Lock,
            "newer" => {
                self.screen = Screen::Lock;
                self.newer_vault = true;
            }
            "kit" => self.screen = Screen::EmergencyKit,
            "favorites" => {
                self.nav = Nav::Home;
                self.home_favorites = true;
            }
            "create" => self.screen = Screen::Create,
            "edit" => {
                self.selected = first(Category::Login);
                if let Some(id) = self.selected.clone() {
                    self.session = Some(Session::ephemeral(data.clone()));
                    self.edit_item(&id);
                }
            }
            "issue" => {
                self.selected = data
                    .items
                    .iter()
                    .find(|i| i.password == "ciao1234")
                    .map(|i| i.id.clone());
            }
            "menu" => open_menu = true,
            "quick" => self.show_quick_picture("git"),
            "shortcut" => {
                self.nav = Nav::Settings;
                self.settings_tab = crate::ui::state::SettingsTab::General;
                self.quick.choice.on = true;
            }
            "approval" => {
                use crate::ssh::agent::{Pending, PendingKind, SignKind, SignRequest};
                self.agent.with(|s| {
                    s.pending.push(Pending {
                        id: 1,
                        kind: PendingKind::Sign(SignRequest {
                            key_title: t!("GitHub - laptop", "GitHub - portatile").into(),
                            fingerprint: "SHA256:uNiQuEfInGeRpRiNtOfThEdEmOkEy0123456789abc".into(),
                            vault: t!("Personal", "Personale").into(),
                            what: SignKind::Login {
                                user: "deploy".into(),
                                host_key: None,
                            },
                            host: None,
                            forwarded: false,
                            always_ask: false,
                            ask_reason: "",
                        }),
                        process: "ssh".into(),
                        process_path: "/usr/bin/ssh".into(),
                        pid: 4242,
                        exe_sha256: Some("9f2b1c0d4e5a67788899aabbccddeeff00112233445566778899aabbccddeeff".into()),
                    })
                });
                self.selected = first(Category::SshKey);
            }
            "cli" => self.show_cli_request(&mut data),
            "browser" => self.show_browser_request(&mut data),
            "passkey" => self.show_passkey_request(&mut data, false),
            "passkey-new" => self.show_passkey_request(&mut data, true),
            "save" => self.show_save_request(&mut data, false, false),
            "save-update" => self.show_save_request(&mut data, true, false),
            "make" => self.show_save_request(&mut data, false, true),
            "make-update" => self.show_save_request(&mut data, true, true),
            "details" => self.show_details_request(&mut data, false),
            "details-framed" => self.show_details_request(&mut data, true),
            "passkeys" => {
                if let Some(i) = data.items.iter_mut().find(|i| i.category == Category::Login) {
                    i.passkeys = crate::demo::passkeys("example.com", &i.username);
                    self.selected = Some(i.id.clone());
                }
            }
            "files" | "file-first" => {
                if let Some(i) = data.items.iter_mut().find(|i| i.category == Category::Login) {
                    let file = |name: &str, size| crate::vault::Attachment::new(name, vec![0; size]);
                    let files = vec![
                        file(t!("recovery codes.txt", "codici di recupero.txt"), 340),
                        file(t!("contract, signed.pdf", "contratto firmato.pdf"), 2_700_000),
                    ];
                    if args.view == "files" {
                        i.attachments = files;
                    } else {
                        self.attaching = Some(super::attach::Waiting {
                            item: i.id.clone(),
                            files,
                        });
                    }
                    self.selected = Some(i.id.clone());
                }
            }
            "key" => {
                if let Some(i) = data.items.iter_mut().find(|i| i.category == Category::SshKey) {
                    if let Some(ssh) = i.ssh.as_mut() {
                        ssh.servers = vec![crate::vault::SshServer {
                            name: "git.example.com".into(),
                            fingerprint: "SHA256:p2QAMXNIC1TJYWeIOttrVc98/R1BUFWu3/LiyKgUfQM".into(),
                        }];
                    }
                    self.selected = Some(i.id.clone());
                }
            }
            "browsers" => {
                self.nav = Nav::Settings;
                self.settings_tab = crate::ui::state::SettingsTab::Browser;
                data.settings.browser_enabled = true;
            }
            "import" => {
                self.nav = Nav::Settings;
                self.settings_tab = crate::ui::state::SettingsTab::Data;
                self.show_import();
            }
            "import-locked" => {
                self.nav = Nav::Settings;
                self.settings_tab = crate::ui::state::SettingsTab::Data;
                self.import.show_locked();
            }
            "merge" => {
                self.nav = Nav::Settings;
                self.settings_tab = crate::ui::state::SettingsTab::Data;
                let titles: Vec<String> = data.items.iter().map(|i| i.title.clone()).collect();
                self.merge.offer = Some(super::merge::Offer {
                    copy: crate::vault::Copy::ephemeral(data.clone()),
                    preview: crate::vault::Merged {
                        added: titles[..2].to_vec(),
                        replaced: titles[2..3].to_vec(),
                        kept: titles[3..].to_vec(),
                        vaults: 1,
                        changes: true,
                        ..Default::default()
                    },
                    conflict: true,
                    error: None,
                });
            }
            "generator" => self.gen_open = true,
            "new" => self.show_new_item = true,
            // "item", and the default: the list with an SSH key open
            _ => self.selected = first(Category::SshKey),
        }
        self.session = Some(Session::ephemeral(data));
        self.shot = Some(Screenshot {
            path: args.path,
            ppp: args.ppp,
            size: args.size,
            started: std::time::Instant::now(),
            open_menu,
            requested: false,
            done: std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false)),
        });
    }
}
