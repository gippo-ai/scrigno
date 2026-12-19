//! The arguments of `scrigno_run`, checked before anything is asked of the person, and the text an agent reads back.

use super::run;
use crate::cli::client::valid_name;
use crate::cli::protocol::{MAX_PURPOSE, MAX_REFS};
use crate::cli::reference::Reference;
use serde_json::{Map, Value};
use std::path::PathBuf;
use std::time::Duration;

/// The most words in a command.
pub const MAX_ARGS: usize = 256;
pub const DEFAULT_TIMEOUT: u64 = 60;
pub const MAX_TIMEOUT: u64 = 600;

/// The arguments of `scrigno_run`, checked.
pub struct RunRequest {
    pub command: Vec<String>,
    /// Variable name and the reference it is set from.
    pub env: Vec<(String, String)>,
    pub cwd: Option<PathBuf>,
    pub timeout: Duration,
}

impl RunRequest {
    pub fn parse(args: &Value) -> Result<RunRequest, String> {
        let args = args.as_object().ok_or_else(|| {
            t!(
                "the arguments must be an object",
                "gli argomenti devono essere un oggetto"
            )
            .to_string()
        })?;
        if let Some(k) = args
            .keys()
            .find(|k| !["command", "env", "cwd", "timeout_seconds"].contains(&k.as_str()))
        {
            return Err(tf!("unknown argument “{k}”", "argomento sconosciuto «{k}»"));
        }
        let command: Vec<String> = args
            .get("command")
            .and_then(Value::as_array)
            .and_then(|a| a.iter().map(|w| w.as_str().map(str::to_string)).collect::<Option<_>>())
            .filter(|c: &Vec<String>| !c.is_empty() && c.len() <= MAX_ARGS && !c[0].is_empty())
            .ok_or_else(|| {
                tf!(
                    "“command” must be a list of 1 to {MAX_ARGS} strings: the program, then its arguments",
                    "«command» deve essere una lista da 1 a {MAX_ARGS} stringhe: il programma, poi i suoi argomenti"
                )
            })?;
        let env = parse_env(args.get("env"))?;
        let cwd = match args.get("cwd") {
            None | Some(Value::Null) => None,
            Some(Value::String(s)) if !s.is_empty() => Some(PathBuf::from(s)),
            Some(_) => return Err(t!("“cwd” must be a path", "«cwd» deve essere un percorso").into()),
        };
        let timeout = match args.get("timeout_seconds") {
            None | Some(Value::Null) => DEFAULT_TIMEOUT,
            Some(v) => v.as_u64().filter(|s| (1..=MAX_TIMEOUT).contains(s)).ok_or_else(|| {
                tf!(
                    "“timeout_seconds” must be a whole number from 1 to {MAX_TIMEOUT}",
                    "«timeout_seconds» deve essere un numero intero da 1 a {MAX_TIMEOUT}"
                )
            })?,
        };
        Ok(RunRequest {
            command,
            env,
            cwd,
            timeout: Duration::from_secs(timeout),
        })
    }

    /// What the person is shown as the request's purpose: the command, its words quoted the way a shell would need
    /// them (so where one word ends is plain), and the directory it runs in. Too long to show whole is refused.
    pub fn purpose(&self) -> Result<String, String> {
        let words: Vec<String> = self.command.iter().map(|w| quote(w)).collect();
        let dir = self
            .cwd
            .clone()
            .or_else(|| std::env::current_dir().ok())
            .map(|d| d.display().to_string())
            .unwrap_or_default();
        let purpose = format!("scrigno mcp -- {}    [in {}]", words.join(" "), quote(&dir));
        if purpose.chars().count() > MAX_PURPOSE {
            return Err(tf!(
                "the command is too long to show the person (over {MAX_PURPOSE} characters): put it in a script file and run that",
                "il comando è troppo lungo da mostrare alla persona (oltre {MAX_PURPOSE} caratteri): mettilo in un file di script ed esegui quello"
            ));
        }
        Ok(purpose)
    }
}

/// A word as a POSIX shell would need it written: as it is when it has nothing special, else in single quotes.
pub fn quote(word: &str) -> String {
    let plain = |c: char| c.is_ascii_alphanumeric() || "@%+=:,./-_".contains(c);
    if !word.is_empty() && word.chars().all(plain) {
        return word.to_string();
    }
    format!("'{}'", word.replace('\'', "'\\''"))
}

fn parse_env(env: Option<&Value>) -> Result<Vec<(String, String)>, String> {
    let shape = || {
        tf!(
            "“env” must map 1 to {MAX_REFS} variable names to scrigno://vault/item/field references",
            "«env» deve associare da 1 a {MAX_REFS} nomi di variabile a riferimenti scrigno://archivio/elemento/campo"
        )
    };
    let env: &Map<String, Value> = env.and_then(Value::as_object).ok_or_else(shape)?;
    if env.is_empty() || env.len() > MAX_REFS {
        return Err(shape());
    }
    env.iter()
        .map(|(name, value)| {
            if !valid_name(name) {
                return Err(tf!(
                    "“{name}” is not a valid variable name",
                    "«{name}» non è un nome di variabile valido"
                ));
            }
            let reference = value.as_str().ok_or_else(shape)?;
            Reference::parse(reference).map_err(|e| format!("{name}: {e}"))?;
            Ok((name.clone(), reference.to_string()))
        })
        .collect()
}

/// The text an agent reads back from `scrigno_run`.
pub fn report(o: &run::Outcome, timeout: Duration) -> String {
    let mut text = match (&o.ended, o.status) {
        (run::Ended::TimedOut, _) => tf!(
            "stopped after {} s: it ran out of time",
            "fermato dopo {} s: tempo scaduto",
            timeout.as_secs()
        ),
        (run::Ended::Stopped, _) => t!(
            "stopped: the request was cancelled",
            "fermato: la richiesta è stata annullata"
        )
        .into(),
        (run::Ended::ByItself, Some(code)) => tf!("exit status: {code}", "codice di uscita: {code}"),
        (run::Ended::ByItself, None) => t!("ended by a signal", "terminato da un segnale").into(),
    };
    text.push('\n');
    if o.concealed > 0 {
        let n = o.concealed;
        text += &tf!(
            "secret values concealed in the output: {n}\n",
            "valori segreti nascosti nell'output: {n}\n"
        );
    }
    if o.truncated {
        let kib = run::KEEP / 1024;
        text += &tf!(
            "output past {kib} KiB per stream was left out\n",
            "l'output oltre {kib} KiB per flusso è stato omesso\n"
        );
    }
    text += &format!("\nstdout:\n{}\nstderr:\n{}", o.stdout, o.stderr);
    text
}
