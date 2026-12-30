//! What the extension asks, through the local program, and what the app answers. The app side is a service of `hub`.

use super::address::Address;
use super::ceremony::{Asked, Ceremony, Made};
use super::details::{Details, Given};
use super::saving::{Keep, Typed, Wanted};
use crate::hub::Service;
use crate::hub::wire::Code;
use serde::{Deserialize, Serialize};
use zeroize::{Zeroize, ZeroizeOnDrop};

/// Protocol version.
pub const VERSION: u32 = 1;

/// Something a page has a field for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Want {
    Username,
    Password,
    Otp,
}

impl Want {
    pub fn label(self) -> &'static str {
        match self {
            Want::Username => t!("username", "nome utente"),
            Want::Password => "password",
            Want::Otp => t!("one-time code", "codice monouso"),
        }
    }
}

#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Request {
    pub v: u32,
    /// The origin of the page, as the browser reports it.
    pub origin: String,
    /// The fields the page has.
    #[serde(default)]
    pub want: Vec<Want>,
    /// The login the person picked, when there were several.
    #[serde(default)]
    pub login: Option<String>,
    /// What the page wants of a passkey: then there are no fields to fill.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub passkey: Option<Asked>,
    /// A login typed in the page, to be saved: then there is nothing to fill in either.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub save: Option<Typed>,
    /// A password wanted for a new login, or in place of the one that a login has.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub create: Option<Wanted>,
    /// Fields for a card or a person's details.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub details: Option<Details>,
}

/// One login the person can pick.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, Zeroize, ZeroizeOnDrop)]
pub struct Login {
    pub id: String,
    pub title: String,
    pub username: String,
}

/// The answer: values to fill in, or logins to pick from, or why there is nothing. Wiped when dropped.
#[derive(Debug, Default, PartialEq, Eq, Serialize, Deserialize, Zeroize, ZeroizeOnDrop)]
pub struct Response {
    #[zeroize(skip)]
    pub ok: bool,
    /// Why not, one of `Code`'s names. The extension puts it into words.
    #[serde(default)]
    pub code: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub username: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub password: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub otp: Option<String>,
    /// A password just made and saved; `password` is then the one it takes the place of.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fresh: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub logins: Vec<Login>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub passkey: Option<Made>,
    /// Of a card and of a person.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub details: Vec<Given>,
}

/// A well-formed request.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Question {
    pub page: Address,
    pub want: Vec<Want>,
    pub login: Option<String>,
    pub passkey: Option<Ceremony>,
    pub keep: Option<Keep>,
    pub details: Option<Details>,
}

pub struct Browser;

impl Service for Browser {
    type Request = Request;
    type Question = Question;
    type Response = Response;

    fn failure(code: Code, _message: &str) -> Response {
        let mut r = Response::default();
        r.code = code.as_str().into();
        r
    }

    fn cannot_start(e: &std::io::Error) -> String {
        tf!(
            "Cannot listen for the browser: {e}",
            "Impossibile restare in ascolto del browser: {e}"
        )
    }

    fn check(req: Request, enabled: bool, unlocked: bool) -> Result<Question, Box<Response>> {
        let no = |code| Err(Box::new(Browser::failure(code, "")));
        let mut want = req.want;
        want.dedup();
        // one thing at a time
        let asks = [
            !want.is_empty(),
            req.passkey.is_some(),
            req.save.is_some(),
            req.create.is_some(),
            req.details.is_some(),
        ];
        let one = asks.into_iter().filter(|a| *a).count() == 1;
        let page = Address::page(&req.origin).filter(|_| req.v == VERSION && one && want.len() <= 3);
        match page {
            None => no(Code::BadRequest),
            Some(_) if !enabled => no(Code::Disabled),
            Some(_) if !unlocked => no(Code::Locked),
            Some(page) => {
                let passkey = match req.passkey.map(|asked| asked.check(&page)) {
                    None => None,
                    Some(Ok(Some(ceremony))) => Some(ceremony),
                    // yes, it would be heard
                    Some(Ok(None)) => {
                        let mut yes = Response::default();
                        yes.ok = true;
                        return Err(Box::new(yes));
                    }
                    Some(Err(code)) => return no(code),
                };
                let keep = match (req.save, req.create) {
                    (Some(typed), _) => typed.check().map(Keep::Typed),
                    (None, Some(wanted)) => wanted.check().map(Keep::Wanted),
                    (None, None) => None,
                };
                let details = req.details.and_then(Details::check);
                if keep.is_none() && want.is_empty() && passkey.is_none() && details.is_none() {
                    return no(Code::BadRequest);
                }
                Ok(Question {
                    page,
                    want,
                    login: req.login,
                    passkey,
                    keep,
                    details,
                })
            }
        }
    }

    /// On Windows the browser may start its local program through the command processor, which says nothing about who
    /// asks: the program that started that one is the browser.
    fn requester(chain: &[(i32, String)]) -> (String, Option<[u8; 32]>) {
        let shell = cfg!(windows) && chain.first().is_some_and(|(_, path)| is_command_processor(path));
        crate::hub::requester_of(if shell { &chain[1..] } else { chain })
    }
}

/// Windows' own `cmd.exe`, and not a file of that name somewhere else.
fn is_command_processor(path: &str) -> bool {
    let root = std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".into());
    path.eq_ignore_ascii_case(&format!(r"{root}\System32\cmd.exe"))
        || path.eq_ignore_ascii_case(&format!(r"{root}\SysWOW64\cmd.exe"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::browser::details::{Detail, Part};

    fn ask(origin: &str, want: &str) -> Result<Question, Box<Response>> {
        let text = format!(r#"{{"v":1,"origin":"{origin}","want":{want}}}"#);
        Browser::check(serde_json::from_str(&text).unwrap(), true, true)
    }

    #[test]
    fn a_request_names_a_page_and_the_fields_it_has() {
        let q = ask("https://github.com", r#"["username","password"]"#).unwrap();
        assert_eq!(q.page.to_string(), "https://github.com");
        assert_eq!(q.want, [Want::Username, Want::Password]);
        for (origin, want) in [
            ("https://github.com/login", r#"["password"]"#),
            ("null", r#"["password"]"#),
            ("https://github.com", "[]"),
        ] {
            assert_eq!(ask(origin, want).unwrap_err().code, "bad_request", "{origin} {want}");
        }
        assert!(serde_json::from_str::<Request>(r#"{"v":1,"origin":"https://a.b","want":["notes"]}"#).is_err());
    }

    #[test]
    fn a_closed_or_switched_off_app_says_so_and_nothing_else() {
        let request = || Request {
            v: VERSION,
            origin: "https://github.com".into(),
            want: vec![Want::Password],
            login: None,
            passkey: None,
            save: None,
            create: None,
            details: None,
        };
        assert_eq!(Browser::check(request(), true, false).unwrap_err().code, "locked");
        assert_eq!(Browser::check(request(), false, true).unwrap_err().code, "disabled");
        let newer = Request { v: 2, ..request() };
        assert_eq!(Browser::check(newer, true, true).unwrap_err().code, "bad_request");
    }

    #[test]
    fn a_request_is_about_fields_or_about_a_passkey() {
        let ask = |text: &str, unlocked| Browser::check(serde_json::from_str(text).unwrap(), true, unlocked);
        let get = r#"{"v":1,"origin":"https://a.example","passkey":{"kind":"get","challenge":"AQID"}}"#;
        assert_eq!(ask(get, true).unwrap().passkey.unwrap().rp_id, "a.example");
        assert_eq!(ask(get, false).unwrap_err().code, "locked");
        let both = get.replace(r#""passkey""#, r#""want":["password"],"passkey""#);
        assert_eq!(ask(&both, true).unwrap_err().code, "bad_request");
        let ready = r#"{"v":1,"origin":"https://a.example","passkey":{"kind":"ready"}}"#;
        let yes = ask(ready, true).unwrap_err();
        assert!(yes.ok && yes.code.is_empty());
        assert_eq!(ask(ready, false).unwrap_err().code, "locked");
    }

    #[test]
    fn a_login_to_save_comes_alone_and_its_password_is_never_written_out() {
        let ask = |save: &str, more: &str, unlocked| {
            let text = format!(r#"{{"v":1,"origin":"https://a.example","save":{save}{more}}}"#);
            Browser::check(serde_json::from_str(&text).unwrap(), true, unlocked)
        };
        let login = r#"{"username":" anna\u200b ","password":" s3cret "}"#;
        let q = ask(login, "", true).unwrap();
        let Some(Keep::Typed(typed)) = &q.keep else {
            panic!("a login typed in the page")
        };
        assert_eq!((typed.username.as_str(), typed.password.as_str()), ("anna", " s3cret "));
        assert!(!format!("{q:?}").contains("s3cret"));
        assert_eq!(ask(login, "", false).unwrap_err().code, "locked");
        for more in [
            r#","want":["password"]"#,
            r#","passkey":{"kind":"ready"}"#,
            r#","create":{}"#,
        ] {
            assert_eq!(ask(login, more, true).unwrap_err().code, "bad_request");
        }
        let long = "x".repeat(5000);
        for wrong in [
            r#"{"username":"anna","password":""}"#.to_string(),
            format!(r#"{{"password":"{long}"}}"#),
            format!(r#"{{"username":"{long}","password":"a"}}"#),
        ] {
            assert_eq!(ask(&wrong, "", true).unwrap_err().code, "bad_request");
        }
    }

    #[test]
    fn a_password_is_wanted_for_a_field_long_enough() {
        let ask = |create: &str| {
            let text = format!(r#"{{"v":1,"origin":"https://a.example","create":{create}}}"#);
            Browser::check(serde_json::from_str(&text).unwrap(), true, true).map(|q| q.keep)
        };
        let wanted = |username: &str, change, max| {
            Some(Keep::Wanted(Wanted {
                username: username.into(),
                change,
                current: change,
                max,
            }))
        };
        assert_eq!(ask("{}").unwrap(), wanted("", false, None));
        let all = r#"{"username":" anna ","change":true,"current":true,"max":16}"#;
        assert_eq!(ask(all).unwrap(), wanted("anna", true, Some(16)));
        assert_eq!(ask(r#"{"max":4}"#).unwrap_err().code, "bad_request");
    }

    #[test]
    fn details_come_alone_and_name_what_the_page_has() {
        let ask = |details: &str, more: &str, unlocked| {
            let text = format!(r#"{{"v":1,"origin":"https://a.example","details":{details}{more}}}"#);
            Browser::check(serde_json::from_str(&text).unwrap(), true, unlocked)
        };
        let card = r#"{"kinds":["code","number","code"],"part":"billing"}"#;
        let details = ask(card, "", true).unwrap().details.unwrap();
        assert_eq!(details.kinds, [Detail::Number, Detail::Code]);
        assert_eq!((details.part, details.framed), (Some(Part::Billing), false));
        assert_eq!(ask(card, "", false).unwrap_err().code, "locked");
        assert_eq!(ask(r#"{"kinds":[]}"#, "", true).unwrap_err().code, "bad_request");
        for more in [
            r#","want":["password"]"#,
            r#","create":{}"#,
            r#","passkey":{"kind":"ready"}"#,
        ] {
            assert_eq!(ask(card, more, true).unwrap_err().code, "bad_request", "{more}");
        }
        assert!(serde_json::from_str::<Details>(r#"{"kinds":["pin"]}"#).is_err());
    }

    #[test]
    fn only_the_systems_own_command_processor_is_looked_through() {
        let root = std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".into());
        assert!(is_command_processor(&format!(r"{root}\system32\CMD.EXE")));
        assert!(!is_command_processor(r"C:\Users\a\cmd.exe"));
        assert!(!is_command_processor("cmd.exe"));
    }
}
