//! agent.toml: which vault keys the agent offers, and in which order.

use super::{limits, types::AgentKey};
use crate::vault::{Category, VaultData};
use serde::Deserialize;
use ssh_key::PrivateKey;
use std::path::PathBuf;

pub fn config_path() -> PathBuf {
    crate::vault::data_dir().join("agent.toml")
}

/// The config written when there is none: every key in the first vault (the one the account starts with). It names
/// that vault as it is called now, so it works whatever language the account was created in.
pub fn default_config(data: &VaultData) -> String {
    let vault = data.vaults.first().map(|v| v.name.as_str()).unwrap_or("Personal");
    // a TOML basic string: the name is user text, so quotes and backslashes are escaped
    let quoted = toml_string(vault);
    tf!(
        r#"# This file controls Scrigno's SSH agent.
# Use it to:
# * offer keys from vaults other than {quoted}
# * choose the order in which keys are offered to SSH servers
#
# By default every key in the vault {quoted} is offered:
[[ssh-keys]]
vault = {quoted}

# Add more [[ssh-keys]] entries to offer other keys, for example:
#  [[ssh-keys]]
#  item = "My SSH key"
#  vault = "Work"
"#,
        r#"# Questo file controlla l'agente SSH di Scrigno.
# Puoi usarlo per:
# * abilitare chiavi di archivi diversi da {quoted}
# * scegliere l'ordine in cui le chiavi vengono offerte ai server SSH
#
# Per impostazione predefinita sono abilitate tutte le chiavi dell'archivio {quoted}:
[[ssh-keys]]
vault = {quoted}

# Aggiungi altre voci [[ssh-keys]] per abilitare altre chiavi, per esempio:
#  [[ssh-keys]]
#  item = "La mia chiave SSH"
#  vault = "Lavoro"
"#
    )
}

fn toml_string(s: &str) -> String {
    let mut out = String::from("\"");
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            c if c.is_control() => out.push_str(&format!("\\u{:04X}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

#[derive(Deserialize, Default)]
struct ConfigFile {
    #[serde(rename = "ssh-keys", default)]
    ssh_keys: Vec<ConfigEntry>,
}

#[derive(Deserialize, Default, Clone)]
struct ConfigEntry {
    item: Option<String>,
    vault: Option<String>,
}

pub fn read_config(data: &VaultData) -> String {
    std::fs::read_to_string(config_path()).unwrap_or_else(|_| default_config(data))
}

pub fn ensure_config(data: &VaultData) {
    let p = config_path();
    if !p.exists() {
        if let Some(d) = p.parent() {
            let _ = std::fs::create_dir_all(d);
        }
        let _ = std::fs::write(&p, default_config(data));
    }
}

/// Check the config parses; returns the error text when it doesn't.
pub fn validate_config(text: &str) -> Result<usize, String> {
    toml::from_str::<ConfigFile>(text)
        .map(|c| c.ssh_keys.len())
        .map_err(|e| e.to_string())
}

/// Which SSH key items the agent offers, in config order.
pub fn select_keys(data: &VaultData, config: &str) -> Vec<AgentKey> {
    let cfg: ConfigFile = toml::from_str(config).unwrap_or_default();
    let mut out: Vec<AgentKey> = Vec::new();
    for entry in &cfg.ssh_keys {
        for item in data
            .items
            .iter()
            .filter(|i| i.category == Category::SshKey && i.is_active())
        {
            let vname = data.vault_name(&item.vault);
            if let Some(v) = &entry.vault
                && !v.eq_ignore_ascii_case(&vname)
                && *v != item.vault
            {
                continue;
            }
            if let Some(t) = &entry.item
                && *t != item.title
                && *t != item.id
            {
                continue;
            }
            if entry.vault.is_none() && entry.item.is_none() {
                continue;
            }
            if out.iter().any(|k| k.item_id == item.id) {
                continue;
            }
            let Some(ssh) = &item.ssh else { continue };
            let Ok(key) = PrivateKey::from_openssh(&ssh.private_key) else {
                continue;
            };
            let blob = crate::ssh::keys::public_blob(&key);
            // the same key in two items is offered once, under the stricter rules of the two
            if let Some(same) = out.iter_mut().find(|k| k.blob == blob) {
                same.confirm_each_use |= ssh.confirm_each_use;
                same.servers = limits::both(same.servers.take(), limits::of(&ssh.servers));
                continue;
            }
            out.push(AgentKey {
                item_id: item.id.clone(),
                title: item.title.clone(),
                vault: vname,
                fingerprint: ssh.fingerprint.clone(),
                key,
                blob,
                confirm_each_use: ssh.confirm_each_use,
                servers: limits::of(&ssh.servers),
            });
        }
    }
    out
}
