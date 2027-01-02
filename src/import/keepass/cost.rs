//! What makes a guess at the password slow. The file chooses how slow, and it is paid before anything can be checked, so
//! there is a limit to what it may ask for.

use super::{Bytes, damaged, unsupported};
use aes::Aes256;
use aes::cipher::{Array, BlockCipherEncrypt, KeyInit};
use argon2::{Algorithm, Argon2, Params, Version};
use sha2::{Digest, Sha256};
use zeroize::Zeroizing;

pub(super) enum Cost {
    /// AES-KDF: the key encrypted over and over.
    Aes { seed: [u8; 32], rounds: u64 },
    Argon2 {
        algorithm: Algorithm,
        version: Version,
        salt: Vec<u8>,
        memory_kib: u32,
        passes: u32,
        lanes: u32,
    },
}

const AES_3: u128 = 0xC9D9F39A_628A_4460_BF74_0D08C18A4FEA;
const AES_4: u128 = 0x7C02BB82_79A7_4AC0_927D_114A00648238;
const ARGON2D: u128 = 0xEF636DDF_8C29_444B_91F7_A9A403E30A0C;
const ARGON2ID: u128 = 0x9E298B19_56DB_4773_B23D_FC3EC6F0A1E6;

/// The most rounds of AES: some seconds on a computer with instructions for it, and ten times what the programs choose.
const MAX_ROUNDS: u64 = if cfg!(fuzzing) { 1000 } else { 1_000_000_000 };
/// The most memory for Argon2: 1 GiB, as for Scrigno's own vault.
const MAX_MEMORY_KIB: u64 = if cfg!(fuzzing) { 256 } else { 1024 * 1024 };
/// The most memory gone over in all its passes: 64 GiB, about a minute.
const MAX_WORK_KIB: u64 = if cfg!(fuzzing) { 1024 } else { 64 * 1024 * 1024 };
const MAX_LANES: u32 = 64;

fn too_slow() -> String {
    unsupported(t!(
        "its key asks for more work than Scrigno accepts (1 GiB of memory, 64 GiB in all its passes, or a thousand million \
         rounds of AES). Lower it in the database settings of the other program",
        "la sua chiave chiede più lavoro di quanto Scrigno accetti (1 GiB di memoria, 64 GiB in tutti i passaggi, o un \
         miliardo di cicli di AES). Abbassalo nelle impostazioni dell'archivio dell'altro programma"
    ))
}

impl Cost {
    pub fn aes(seed: Option<&[u8]>, rounds: Option<u64>) -> Result<Cost, String> {
        let seed = seed.and_then(|s| s.try_into().ok()).ok_or_else(damaged)?;
        let rounds = rounds.ok_or_else(damaged)?;
        if rounds > MAX_ROUNDS {
            return Err(too_slow());
        }
        Ok(Cost::Aes { seed, rounds })
    }

    /// Version 4: a list of named values.
    pub fn read(list: &[u8]) -> Result<Cost, String> {
        let list = Dictionary::read(list).ok_or_else(damaged)?;
        let id = list
            .get("$UUID")
            .and_then(|id| id.try_into().ok())
            .map(u128::from_be_bytes);
        let algorithm = match id {
            Some(AES_3 | AES_4) => return Cost::aes(list.get("S"), list.number("R")),
            Some(ARGON2D) => Algorithm::Argon2d,
            Some(ARGON2ID) => Algorithm::Argon2id,
            Some(_) => {
                return Err(unsupported(t!(
                    "the way it makes its key is not known",
                    "il modo in cui ricava la chiave non è conosciuto"
                )));
            }
            None => return Err(damaged()),
        };
        // a secret or a text besides the password: no program writes one
        if ["K", "A"].iter().any(|k| list.get(k).is_some_and(|v| !v.is_empty())) {
            return Err(unsupported(t!(
                "its key needs a second secret",
                "la sua chiave richiede un secondo segreto"
            )));
        }
        let version = match list.number("V") {
            Some(0x10) => Version::V0x10,
            Some(0x13) => Version::V0x13,
            _ => return Err(damaged()),
        };
        let number = |name| list.number(name).ok_or_else(damaged);
        let (memory, passes, lanes) = (number("M")? / 1024, number("I")?, number("P")?);
        if memory > MAX_MEMORY_KIB || memory.saturating_mul(passes) > MAX_WORK_KIB {
            return Err(too_slow());
        }
        // both fit: the work is at most 2^26, and a memory of nothing is refused here
        let small = |n: u64| u32::try_from(n).ok().filter(|n| *n > 0).ok_or_else(damaged);
        let cost = Cost::Argon2 {
            algorithm,
            version,
            salt: list.get("S").ok_or_else(damaged)?.to_vec(),
            memory_kib: small(memory)?,
            passes: small(passes)?,
            lanes: small(lanes).ok().filter(|n| *n <= MAX_LANES).ok_or_else(damaged)?,
        };
        Ok(cost)
    }
}

/// The key the contents are encrypted with, before the file's own seed goes in.
pub(super) fn derive(cost: &Cost, composite: &[u8; 32]) -> Result<Zeroizing<[u8; 32]>, String> {
    let mut key = Zeroizing::new(*composite);
    match cost {
        Cost::Aes { seed, rounds } => {
            let cipher = Aes256::new(&(*seed).into());
            let mut blocks = Zeroizing::new([[0; 16]; 2]);
            blocks.as_flattened_mut().copy_from_slice(&*key);
            let halves = Array::cast_slice_from_core_mut(&mut *blocks);
            for _ in 0..*rounds {
                cipher.encrypt_blocks(halves);
            }
            *key = Sha256::digest(blocks.as_flattened()).into();
        }
        Cost::Argon2 {
            algorithm,
            version,
            salt,
            memory_kib,
            passes,
            lanes,
        } => {
            let params = Params::new(*memory_kib, *passes, *lanes, Some(32)).map_err(|_| damaged())?;
            let mut blocks = Zeroizing::new(Vec::new());
            blocks.try_reserve_exact(params.block_count()).map_err(|_| {
                t!(
                    "Insufficient memory for key derivation",
                    "Memoria insufficiente per derivare la chiave"
                )
            })?;
            blocks.resize(params.block_count(), argon2::Block::default());
            Argon2::new(*algorithm, *version, params)
                .hash_password_into_with_memory(composite, salt, &mut *key, &mut *blocks)
                .map_err(|_| damaged())?;
        }
    }
    Ok(key)
}

/// KeePass's `VariantDictionary`: names and values, each with its kind and length.
struct Dictionary<'a>(Vec<(&'a [u8], &'a [u8])>);

impl<'a> Dictionary<'a> {
    fn read(bytes: &'a [u8]) -> Option<Self> {
        let mut bytes = Bytes(bytes);
        // the version; what is in its first byte only adds to the format
        if bytes.u16()? >> 8 != 1 {
            return None;
        }
        let mut all = Vec::new();
        loop {
            let [kind] = bytes.array()?;
            if kind == 0 {
                return Some(Dictionary(all));
            }
            let len = bytes.u32()? as usize;
            let name = bytes.take(len)?;
            let len = bytes.u32()? as usize;
            all.push((name, bytes.take(len)?));
        }
    }

    fn get(&self, name: &str) -> Option<&'a [u8]> {
        self.0.iter().find(|(n, _)| *n == name.as_bytes()).map(|(_, v)| *v)
    }

    /// A number of 32 or 64 bits.
    fn number(&self, name: &str) -> Option<u64> {
        let v = self.get(name)?;
        let long = v.try_into().ok().map(u64::from_le_bytes);
        long.or_else(|| v.try_into().ok().map(u32::from_le_bytes).map(u64::from))
    }
}
