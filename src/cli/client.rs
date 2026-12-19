//! The `scrigno` command: `read`, `run` and `status`, talking to the running app.
//!
//! Secrets never appear on a command line: `read` prints to standard output, and `run` puts them in the
//! environment of the command it then becomes (`exec`), leaving no waiting parent process behind. Windows has no
//! `exec`: there `run` starts the command, forgets the secrets, waits for it and leaves with its exit status.

use super::protocol::{Code, MAX_PURPOSE, MAX_REFS, Request, Response, VERSION, read_message, write_message};
use super::reference::Reference;
use super::socket_path;
use std::io::{IsTerminal, Write};
use std::path::Path;
use std::time::Duration;
use zeroize::Zeroizing;

/// How long to wait for the app: a little more than the app waits for the person.
const WAIT: Duration = Duration::from_secs(75);

fn help() -> &'static str {
    t!(
        "\
scrigno: command-line access to secrets (needs Scrigno open and unlocked)

Usage:
  scrigno read <scrigno://vault/item/field>
      print a secret
  scrigno run [--env NAME=reference]... [--env-file FILE] -- command [arguments...]
      start a command with secrets in its environment: variables whose value is a
      scrigno:// reference (from the environment, the file or --env) are replaced by the secret
  scrigno status
      tell whether Scrigno is unlocked
  scrigno mcp
      serve AI agents over the Model Context Protocol (standard input and output): an agent can
      run commands with secrets, and reads their output with the secret values concealed

A reference has three parts, with %20 for spaces: scrigno://Personal/GitHub/password
Fields are password, username, url, notes, otp (the current code) or the label of a custom field.
Each item must first be enabled (\"Allow command-line access\") and every request is
approved in the Scrigno window. Turn it on in Settings → Command line.

Exit codes: 0 ok, 2 wrong usage, 3 Scrigno closed, locked or turned off,
4 refused or unanswered, 5 reference not found.
",
        "\
scrigno: accesso ai segreti da riga di comando (richiede Scrigno aperto e sbloccato)

Uso:
  scrigno read <scrigno://archivio/elemento/campo>
      stampa un segreto
  scrigno run [--env NOME=riferimento]... [--env-file FILE] -- comando [argomenti...]
      avvia un comando con i segreti nell'ambiente: le variabili il cui valore è un riferimento
      scrigno:// (dall'ambiente, dal file o da --env) vengono sostituite con il segreto
  scrigno status
      dice se Scrigno è sbloccato
  scrigno mcp
      serve gli agenti AI con il Model Context Protocol (input e output standard): un agente può
      eseguire comandi con dei segreti e ne legge l'output con i valori segreti nascosti

Un riferimento ha tre parti, con %20 per gli spazi: scrigno://Personale/GitHub/password
I campi sono password, username, url, notes, otp (il codice attuale) o l'etichetta di un campo personalizzato.
Ogni elemento va prima abilitato (\"Consenti l'accesso da riga di comando\") e ogni richiesta viene
approvata nella finestra di Scrigno. Attivalo in Impostazioni → Riga di comando.

Codici di uscita: 0 ok, 2 uso errato, 3 Scrigno chiuso, bloccato o disattivato,
4 rifiutato o senza risposta, 5 riferimento non trovato.
"
    )
}

/// Why a command failed: the message for the person and the exit status.
#[derive(Debug)]
pub struct Failure {
    pub status: i32,
    pub message: String,
}

fn fail(status: i32, message: impl Into<String>) -> Failure {
    Failure {
        status,
        message: message.into(),
    }
}

/// Send one request and read the reply.
pub(super) fn request(socket: &Path, req: &Request) -> Result<Response, Failure> {
    let mut stream = crate::ipc::connect(socket).map_err(|_| {
        fail(
            3,
            t!(
                "Scrigno is not running, or the command line is turned off (Settings → Command line)",
                "Scrigno non è in esecuzione, oppure la riga di comando è disattivata (Impostazioni → Riga di comando)"
            ),
        )
    })?;
    let _ = stream.set_read_timeout(Some(WAIT));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(5)));
    write_message(&mut stream, req).map_err(|e| fail(1, tf!("sending failed: {e}", "invio non riuscito: {e}")))?;
    read_message(&mut stream).map_err(|e| {
        fail(
            1,
            tf!(
                "no valid answer from Scrigno: {e}",
                "nessuna risposta valida da Scrigno: {e}"
            ),
        )
    })
}

/// Read the secrets named by `refs`, in order. All or nothing.
/// The purpose is what the person approves, and a standing approval is tied to it: one too long to show whole is
/// refused here rather than cut, so the window never shows part of a command as if it were all of it.
pub(super) fn read_values(socket: &Path, refs: &[String], purpose: &str) -> Result<Vec<Zeroizing<String>>, Failure> {
    if purpose.chars().count() > MAX_PURPOSE {
        return Err(fail(
            2,
            tf!(
                "the command is too long to show in the approval window (over {MAX_PURPOSE} characters): put it in a script file and run that",
                "il comando è troppo lungo da mostrare nella finestra di approvazione (oltre {MAX_PURPOSE} caratteri): mettilo in un file di script ed esegui quello"
            ),
        ));
    }
    let req = Request {
        v: VERSION,
        op: "read".into(),
        refs: refs.to_vec(),
        purpose: purpose.to_string(),
    };
    let reply = request(socket, &req)?;
    if !reply.ok {
        let status = Code::from_name(&reply.code).map_or(1, Code::exit_status);
        return Err(fail(status, reply.message.clone()));
    }
    if reply.values.len() != refs.len() {
        return Err(fail(
            1,
            t!("inconsistent answer from Scrigno", "risposta di Scrigno incoerente"),
        ));
    }
    Ok(reply.values.iter().map(|v| Zeroizing::new(v.clone())).collect())
}

/// Entry point for `scrigno <command> ...`; `args` excludes the program name. Returns the exit status.
pub fn main(args: &[String]) -> i32 {
    let result = match args.first().map(String::as_str) {
        Some("read") => read(&args[1..]),
        Some("run") => run(&args[1..]),
        Some("status") => status(),
        Some("mcp") => super::mcp::main(&args[1..]),
        Some("help" | "--help" | "-h") | None => {
            print!("{}", help());
            return 0;
        }
        Some("--version" | "-V") => {
            println!("scrigno {}", env!("CARGO_PKG_VERSION"));
            return 0;
        }
        Some(other) => Err(fail(
            2,
            tf!(
                "unknown command “{other}”: try “scrigno help”",
                "comando sconosciuto «{other}»: prova «scrigno help»"
            ),
        )),
    };
    match result {
        Ok(()) => 0,
        Err(f) => {
            eprintln!("scrigno: {}", f.message);
            f.status
        }
    }
}

fn status() -> Result<(), Failure> {
    let req = Request {
        v: VERSION,
        op: "status".into(),
        refs: vec![],
        purpose: String::new(),
    };
    let reply = request(&socket_path(), &req)?;
    match reply.code.as_str() {
        "unlocked" => {
            println!("{}", t!("Scrigno is unlocked", "Scrigno è sbloccato"));
            Ok(())
        }
        _ => Err(fail(3, t!("Scrigno is locked", "Scrigno è bloccato"))),
    }
}

fn read(args: &[String]) -> Result<(), Failure> {
    let [reference] = args else {
        return Err(fail(
            2,
            t!(
                "usage: scrigno read <scrigno://vault/item/field>",
                "uso: scrigno read <scrigno://archivio/elemento/campo>"
            ),
        ));
    };
    Reference::parse(reference).map_err(|e| fail(2, e))?;
    let values = read_values(&socket_path(), std::slice::from_ref(reference), "scrigno read")?;
    let mut out = std::io::stdout().lock();
    // a trailing newline only on a terminal, so `$(scrigno read ...)` and pipes get the secret exactly
    let newline = if out.is_terminal() { "\n" } else { "" };
    write!(out, "{}{newline}", values[0].as_str()).map_err(|e| fail(1, e.to_string()))?;
    out.flush().map_err(|e| fail(1, e.to_string()))
}

fn run(args: &[String]) -> Result<(), Failure> {
    let usage = t!(
        "usage: scrigno run [--env NAME=reference]... [--env-file FILE] -- command [arguments...]",
        "uso: scrigno run [--env NOME=riferimento]... [--env-file FILE] -- comando [argomenti...]"
    );
    let mut vars: Vec<(String, String)> = Vec::new();
    let mut set = |name: String, value: String| {
        vars.retain(|(n, _)| *n != name);
        vars.push((name, value));
    };
    let mut rest = args.iter();
    loop {
        match rest.next().map(String::as_str) {
            Some("--") => break,
            Some("--env") => {
                let spec = rest.next().ok_or_else(|| fail(2, usage))?;
                let (name, value) = spec.split_once('=').filter(|(n, _)| valid_name(n)).ok_or_else(|| {
                    fail(
                        2,
                        tf!(
                            "--env wants NAME=value, not “{spec}”",
                            "--env vuole NOME=valore, non «{spec}»"
                        ),
                    )
                })?;
                set(name.into(), value.into());
            }
            Some("--env-file") => {
                let file = rest.next().ok_or_else(|| fail(2, usage))?;
                let text = std::fs::read_to_string(file).map_err(|e| fail(2, format!("{file}: {e}")))?;
                for (n, v) in parse_env_file(&text).map_err(|e| fail(2, format!("{file}: {e}")))? {
                    set(n, v);
                }
            }
            _ => return Err(fail(2, usage)),
        }
    }
    let command: Vec<&String> = rest.collect();
    let Some((program, program_args)) = command.split_first() else {
        return Err(fail(2, usage));
    };

    // the variables of the environment that hold references join the explicit ones, which win by name
    // (`vars_os`: `vars` panics on a variable that is not UTF-8, and such a value cannot be a reference anyway)
    let mut env: Vec<(String, String)> = std::env::vars_os()
        .filter_map(|(n, v)| Some((n.into_string().ok()?, v.into_string().ok()?)))
        .filter(|(n, v)| valid_name(n) && Reference::looks_like(v))
        .collect();
    for (n, v) in vars {
        env.retain(|(e, _)| *e != n);
        env.push((n, v));
    }
    let refs: Vec<(usize, String)> = env
        .iter()
        .enumerate()
        .filter(|(_, (_, v))| Reference::looks_like(v))
        .map(|(i, (_, v))| (i, v.clone()))
        .collect();
    if refs.is_empty() {
        return Err(fail(
            2,
            t!(
                "no scrigno:// reference to replace in the environment, the file or --env",
                "nessun riferimento scrigno:// da sostituire nell'ambiente, nel file o in --env"
            ),
        ));
    }
    if refs.len() > MAX_REFS {
        return Err(fail(
            2,
            tf!(
                "too many references: at most {MAX_REFS}",
                "troppi riferimenti: al massimo {MAX_REFS}"
            ),
        ));
    }
    for (_, r) in &refs {
        Reference::parse(r).map_err(|e| fail(2, e))?;
    }
    let mapping = refs.iter().map(|(i, r)| (env[*i].0.as_str(), r.as_str()));
    let words = std::iter::once(program.as_str()).chain(program_args.iter().map(|s| s.as_str()));
    let purpose = format!("scrigno run -- {}", shown_command(mapping, words));
    let texts: Vec<String> = refs.iter().map(|(_, r)| r.clone()).collect();
    let values = read_values(&socket_path(), &texts, &purpose)?;
    for ((i, _), value) in refs.iter().zip(&values) {
        env[*i].1 = value.as_str().to_string();
    }
    drop(values);
    start(program, program_args, env)
}

fn cannot_start(program: &str, err: &std::io::Error) -> Failure {
    fail(
        127,
        tf!(
            "cannot start “{program}”: {err}",
            "impossibile avviare «{program}»: {err}"
        ),
    )
}

/// Become the command: the secrets then live only in its environment, and no parent waits around holding them.
#[cfg(unix)]
fn start(program: &str, args: &[&String], env: Vec<(String, String)>) -> Result<(), Failure> {
    use std::os::unix::process::CommandExt;
    let err = std::process::Command::new(program).args(args).envs(env).exec();
    Err(cannot_start(program, &err))
}

/// There is no `exec` here: start the command, let go of the secrets as soon as it has them, wait for it and leave with
/// its exit status.
#[cfg(windows)]
fn start(program: &str, args: &[&String], env: Vec<(String, String)>) -> Result<(), Failure> {
    let mut command = std::process::Command::new(program);
    command.args(args).envs(env);
    let child = command.spawn();
    // the copies of the secrets held by the command object are wiped now, not when the command ends
    drop(command);
    let mut child = child.map_err(|e| cannot_start(program, &e))?;
    let code = child.wait().ok().and_then(|status| status.code()).unwrap_or(1);
    std::process::exit(code)
}

/// A command as the person approves it, `env NAME=reference ... -- program arguments...`: which variable gets which
/// secret, then the words, each quoted (`quote`). A standing approval is tied to this text, so different requests must
/// never read the same: a mapping always holds `=` and is never `--`, so the first `--` is where the command begins.
pub(super) fn shown_command<'a>(
    mapping: impl Iterator<Item = (&'a str, &'a str)>,
    command: impl Iterator<Item = &'a str>,
) -> String {
    let mut words = vec!["env".to_string()];
    words.extend(mapping.map(|(name, reference)| quote(&format!("{name}={reference}"))));
    words.push("--".into());
    words.extend(command.map(quote));
    words.join(" ")
}

/// A word as a shell would need it written: as it is when it has nothing special, in single quotes when it has, and
/// with escapes (`$'a\nb'`, as bash and zsh read it) when it holds a character the approval window would not show as
/// itself. Different words always come out different, and nothing in the result is hidden by the window, so a standing
/// approval tied to this text cannot be reused by a command that only looks the same.
pub(super) fn quote(word: &str) -> String {
    let plain = |c: char| c.is_ascii_alphanumeric() || "@%+=:,./-_".contains(c);
    if !word.is_empty() && word.chars().all(plain) {
        return word.to_string();
    }
    if !word.chars().any(crate::textsafe::is_hidden) {
        return format!("'{}'", word.replace('\'', "'\\''"));
    }
    let mut out = String::from("$'");
    for c in word.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '\'' => out.push_str("\\'"),
            '\n' => out.push_str("\\n"),
            '\t' => out.push_str("\\t"),
            '\r' => out.push_str("\\r"),
            c if crate::textsafe::is_hidden(c) && (c as u32) <= 0xffff => out += &format!("\\u{:04X}", c as u32),
            c if crate::textsafe::is_hidden(c) => out += &format!("\\U{:08X}", c as u32),
            c => out.push(c),
        }
    }
    out.push('\'');
    out
}

pub(super) fn valid_name(name: &str) -> bool {
    let mut chars = name.chars();
    chars.next().is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
        && chars.all(|c| c.is_ascii_alphanumeric() || c == '_')
}

/// `NAME=value` lines; blank lines and `#` comments are skipped, `export ` is allowed, and one pair of matching
/// quotes around a value is removed.
pub(super) fn parse_env_file(text: &str) -> Result<Vec<(String, String)>, String> {
    let mut out = Vec::new();
    for (n, line) in text.lines().enumerate() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let line = line.strip_prefix("export ").unwrap_or(line).trim_start();
        let (name, value) = line
            .split_once('=')
            .filter(|(name, _)| valid_name(name.trim()))
            .ok_or_else(|| tf!("line {}: NAME=value expected", "riga {}: serve NOME=valore", n + 1))?;
        let value = value.trim();
        let unquoted = [('"', '"'), ('\'', '\'')]
            .iter()
            .find_map(|(o, c)| value.strip_prefix(*o).and_then(|v| v.strip_suffix(*c)))
            .unwrap_or(value);
        out.push((name.trim().to_string(), unquoted.to_string()));
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quoting_keeps_different_commands_apart() {
        let shown = |words: &[&str]| words.iter().map(|w| quote(w)).collect::<Vec<_>>().join(" ");
        assert_ne!(shown(&["sh", "-c", "a b"]), shown(&["sh", "-c", "a", "b"]));
        assert_eq!(shown(&["sh", "-c", "a b"]), "sh -c 'a b'");
        assert_eq!(quote(""), "''");
        assert_eq!(quote("it's"), "'it'\\''s'");
        assert_eq!(
            quote("TOKEN=scrigno://Personal/GitHub/password"),
            "TOKEN=scrigno://Personal/GitHub/password"
        );
        // characters the window would replace with one and the same mark still read differently
        let looks_alike = ["a\nb", "a\u{200b}b", "a\u{fffd}b", "a\u{202e}b", "a\\u200Bb"];
        let shown: Vec<String> = looks_alike.iter().map(|w| quote(w)).collect();
        assert_eq!(shown[0], "$'a\\nb'");
        assert_eq!(shown[1], "$'a\\u200Bb'");
        for (i, a) in shown.iter().enumerate() {
            assert_eq!(
                &crate::textsafe::printable(a),
                a,
                "nothing in {a} is hidden by the window"
            );
            for b in &shown[i + 1..] {
                assert_ne!(a, b);
            }
        }
    }

    #[test]
    fn a_command_word_cannot_pass_for_a_variable() {
        let r = "scrigno://Personal/GitHub/password";
        // one variable and a command that starts with what looks like a second one, against two variables
        let fake = shown_command([("A", r)].into_iter(), ["B=x", "sh"].into_iter());
        let real = shown_command([("A", r), ("B", "x")].into_iter(), ["sh"].into_iter());
        assert_ne!(fake, real);
        assert_eq!(real, format!("env A={r} B=x -- sh"));
    }

    proptest::proptest! {
        #[test]
        fn a_quoted_word_is_shown_exactly_as_it_is_written(word in proptest::prelude::any::<String>()) {
            let q = quote(&word);
            proptest::prop_assert_eq!(crate::textsafe::printable(&q), q);
        }
    }

    #[test]
    fn env_files_are_read_the_usual_way() {
        let text = "# secrets\n\nexport TOKEN=\"scrigno://Lavoro/API/credenziale\"\nPLAIN=value\nSINGLE='a b'\n  SPACED = x  \n";
        assert_eq!(
            parse_env_file(text).unwrap(),
            vec![
                ("TOKEN".to_string(), "scrigno://Lavoro/API/credenziale".to_string()),
                ("PLAIN".to_string(), "value".to_string()),
                ("SINGLE".to_string(), "a b".to_string()),
                ("SPACED".to_string(), "x".to_string()),
            ]
        );
        assert!(parse_env_file("no equals sign").is_err());
        assert!(parse_env_file("1BAD=x").is_err());
        assert!(parse_env_file("A B=x").is_err());
    }

    #[test]
    fn variable_names_are_checked() {
        assert!(valid_name("API_KEY") && valid_name("_x1"));
        assert!(!valid_name("") && !valid_name("1x") && !valid_name("A-B") && !valid_name("A B"));
    }

    #[test]
    fn usage_errors_exit_with_2_and_a_missing_app_with_3() {
        assert_eq!(main(&["read".into()]), 2);
        assert_eq!(main(&["read".into(), "not-a-reference".into()]), 2);
        assert_eq!(main(&["run".into()]), 2);
        assert_eq!(main(&["run".into(), "--".into()]), 2);
        assert_eq!(main(&["frobnicate".into()]), 2);
        assert_eq!(main(&["help".into()]), 0);
        // nothing listens on a socket that does not exist
        let f = read_values(Path::new("/definitely/not/here.sock"), &["scrigno://a/b/c".into()], "t")
            .err()
            .unwrap();
        assert_eq!(f.status, 3);
    }
}
