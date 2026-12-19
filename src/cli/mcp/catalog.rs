//! What the server says about itself: the answer to `initialize` and the list of tools with their input schemas.

use super::PROTOCOL_VERSIONS;
use super::request::{DEFAULT_TIMEOUT, MAX_ARGS, MAX_TIMEOUT};
use crate::cli::protocol::MAX_REFS;
use serde_json::{Value, json};

pub fn initialize(params: &Value) -> Value {
    let asked = params.get("protocolVersion").and_then(Value::as_str);
    let version = PROTOCOL_VERSIONS
        .iter()
        .find(|v| Some(**v) == asked)
        .unwrap_or(&PROTOCOL_VERSIONS[0]);
    json!({
        "protocolVersion": version,
        "capabilities": { "tools": { "listChanged": false } },
        "serverInfo": { "name": "scrigno", "title": "Scrigno", "version": env!("CARGO_PKG_VERSION") },
        "instructions": t!(
            "Scrigno keeps the person's passwords and keys. To use a secret, call scrigno_run with the command and \
             the environment variables to set from scrigno://vault/item/field references: the person approves in the \
             Scrigno window and the output comes back with secret values concealed. No tool returns a secret's value, \
             by design: do not try to print or transform one.",
            "Scrigno custodisce le password e le chiavi della persona. Per usare un segreto chiama scrigno_run con il \
             comando e le variabili d'ambiente da impostare da riferimenti scrigno://archivio/elemento/campo: la \
             persona approva nella finestra di Scrigno e l'output torna con i valori segreti nascosti. Nessuno \
             strumento restituisce il valore di un segreto, di proposito: non cercare di stamparlo o trasformarlo."
        ),
    })
}

pub fn tools() -> Value {
    json!([
        {
            "name": "scrigno_status",
            "title": t!("Is Scrigno unlocked?", "Scrigno è sbloccato?"),
            "description": t!(
                "Tell whether Scrigno is running and unlocked, so secrets can be asked for.",
                "Dice se Scrigno è in esecuzione e sbloccato, quindi se si possono chiedere segreti."
            ),
            "inputSchema": { "type": "object", "properties": {}, "additionalProperties": false },
            "annotations": { "readOnlyHint": true, "openWorldHint": false },
        },
        {
            "name": "scrigno_run",
            "title": t!("Run a command with secrets", "Esegui un comando con dei segreti"),
            "description": t!(
                "Run a command with secrets from Scrigno in its environment. The person approves each request in the \
                 Scrigno window, seeing the command. The output (stdout and stderr, 32 KiB each) is returned with \
                 every secret value replaced by <concealed by Scrigno>. The command runs directly, not in a shell: \
                 for shell syntax run the shell, and refer to the secrets as environment variables.",
                "Esegue un comando con dei segreti di Scrigno nell'ambiente. La persona approva ogni richiesta nella \
                 finestra di Scrigno, vedendo il comando. L'output (stdout e stderr, 32 KiB ciascuno) torna con ogni \
                 valore segreto sostituito da <concealed by Scrigno>. Il comando parte direttamente, non in una shell: \
                 per la sintassi della shell esegui la shell e richiama i segreti come variabili d'ambiente."
            ),
            "inputSchema": {
                "type": "object",
                "properties": {
                    "command": {
                        "type": "array", "items": { "type": "string" }, "minItems": 1, "maxItems": MAX_ARGS,
                        "description": shell_example(),
                    },
                    "env": {
                        "type": "object", "additionalProperties": { "type": "string" },
                        "minProperties": 1, "maxProperties": MAX_REFS,
                        "description": t!(
                            "Environment variables to set, each to a reference such as scrigno://Personal/GitHub/password \
                             (fields: password, username, url, notes, otp, or a custom field's label; %20 for spaces).",
                            "Variabili d'ambiente da impostare, ciascuna a un riferimento come scrigno://Personale/GitHub/password \
                             (campi: password, username, url, notes, otp o l'etichetta di un campo personalizzato; %20 per gli spazi)."
                        ),
                    },
                    "cwd": {
                        "type": "string",
                        "description": t!("Working directory (default: the server's).", "Cartella di lavoro (predefinita: quella del server)."),
                    },
                    "timeout_seconds": {
                        "type": "integer", "minimum": 1, "maximum": MAX_TIMEOUT, "default": DEFAULT_TIMEOUT,
                        "description": t!(
                            "Stop the command after this many seconds (the wait for approval does not count).",
                            "Ferma il comando dopo questi secondi (l'attesa dell'approvazione non conta)."
                        ),
                    },
                },
                "required": ["command", "env"],
                "additionalProperties": false,
            },
            "annotations": { "readOnlyHint": false, "destructiveHint": true, "openWorldHint": true },
        },
    ])
}

/// How to reach the shell on this system, for the `command` argument.
fn shell_example() -> &'static str {
    if cfg!(windows) {
        t!(
            "The program, then its arguments, e.g. [\"cmd\", \"/C\", \"echo %TOKEN%\"].",
            "Il programma, poi i suoi argomenti, ad esempio [\"cmd\", \"/C\", \"echo %TOKEN%\"]."
        )
    } else {
        t!(
            "The program, then its arguments, e.g. [\"sh\", \"-c\", \"curl -H \\\"Authorization: Bearer $TOKEN\\\" https://api.example.com\"].",
            "Il programma, poi i suoi argomenti, ad esempio [\"sh\", \"-c\", \"curl -H \\\"Authorization: Bearer $TOKEN\\\" https://api.example.com\"]."
        )
    }
}
