//! What the extension asks, through the local program, and what the app answers. The app side is a service of `hub`.

use super::address::Address;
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
    pub want: Vec<Want>,
    /// The login the person picked, when there were several.
    #[serde(default)]
    pub login: Option<String>,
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
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub logins: Vec<Login>,
}

/// A well-formed request.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Question {
    pub page: Address,
    pub want: Vec<Want>,
    pub login: Option<String>,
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
        let page = Address::page(&req.origin).filter(|_| req.v == VERSION && (1..=3).contains(&want.len()));
        match page {
            None => no(Code::BadRequest),
            Some(_) if !enabled => no(Code::Disabled),
            Some(_) if !unlocked => no(Code::Locked),
            Some(page) => Ok(Question {
                page,
                want,
                login: req.login,
            }),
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
        };
        assert_eq!(Browser::check(request(), true, false).unwrap_err().code, "locked");
        assert_eq!(Browser::check(request(), false, true).unwrap_err().code, "disabled");
        let newer = Request { v: 2, ..request() };
        assert_eq!(Browser::check(newer, true, true).unwrap_err().code, "bad_request");
    }

    #[test]
    fn only_the_systems_own_command_processor_is_looked_through() {
        let root = std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".into());
        assert!(is_command_processor(&format!(r"{root}\system32\CMD.EXE")));
        assert!(!is_command_processor(r"C:\Users\a\cmd.exe"));
        assert!(!is_command_processor("cmd.exe"));
    }
}
