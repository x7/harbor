use std::io::Write;
use std::path::Path;

use anyhow::{Context, Result, anyhow};
use base64::Engine;
use base64::engine::general_purpose::STANDARD as B64;
use chacha20poly1305::aead::Aead;
use chacha20poly1305::{KeyInit, XChaCha20Poly1305, XNonce};
use serde::{Deserialize, Serialize};

const NONCE: usize = 24;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Sealed(String);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Place {
    Keychain,
    File,
}

pub struct Vault {
    keys: Vec<XChaCha20Poly1305>,
    pub place: Place,
}

fn fresh<const N: usize>() -> Result<[u8; N]> {
    let mut buf = [0; N];
    getrandom::fill(&mut buf).map_err(|e| anyhow!("No random numbers available: {e}"))?;

    Ok(buf)
}

fn decode_key(text: &str) -> Result<[u8; 32]> {
    let raw = B64.decode(text.trim())?;

    raw.try_into().map_err(|_| anyhow!("The password key is damaged"))
}

fn write_private(path: &Path, text: &str) -> Result<()> {
    let mut opts = std::fs::OpenOptions::new();
    opts.write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut opts, 0o600);
    let mut file = opts.open(path)?;
    file.write_all(text.as_bytes())?;
    file.sync_all()?;

    Ok(())
}

fn file_key(path: &Path) -> Result<[u8; 32]> {
    if path.exists() {
        return decode_key(&std::fs::read_to_string(path)?);
    }

    let key = fresh()?;
    write_private(path, &B64.encode(key))?;

    Ok(key)
}

fn keychain_key(account: &str, create: bool) -> Result<Option<[u8; 32]>> {
    let entry = keyring::Entry::new("Harbor", account)?;
    match entry.get_password() {
        Ok(text) => return decode_key(&text).map(Some),
        Err(keyring::Error::NoEntry) if create => {}
        Err(keyring::Error::NoEntry) => return Ok(None),
        Err(e) => return Err(e.into()),
    }

    let key = fresh()?;
    entry.set_password(&B64.encode(key))?;

    Ok(Some(key))
}

impl Vault {
    pub fn open(home: &Path) -> Result<Self> {
        let path = home.join("key");
        let has_file = path.exists();
        let only_file = std::env::var("HARBOR_SECRETS").is_ok_and(|v| v == "file");
        let account = home.display().to_string();
        let keychain = match only_file {
            true => None,
            false => keychain_key(&account, !has_file).unwrap_or(None),
        };
        if let Some(key) = keychain.filter(|_| !has_file) {
            return Ok(Self::with(&[key], Place::Keychain));
        }

        let file = file_key(&path).context("Could not read the password key")?;
        let keys: Vec<_> = std::iter::once(file).chain(keychain).collect();

        Ok(Self::with(&keys, Place::File))
    }

    fn with(keys: &[[u8; 32]], place: Place) -> Self {
        Self { keys: keys.iter().map(|k| XChaCha20Poly1305::new(k.into())).collect(), place }
    }

    pub fn seal(&self, plain: &str) -> Result<Sealed> {
        let nonce: [u8; NONCE] = fresh()?;
        let body = self.keys[0].encrypt(XNonce::from_slice(&nonce), plain.as_bytes()).map_err(|_| anyhow!("Could not encrypt the password"))?;

        Ok(Sealed(B64.encode([nonce.as_slice(), &body].concat())))
    }

    pub fn open_secret(&self, sealed: &Sealed) -> Result<String> {
        let raw = B64.decode(&sealed.0)?;
        if raw.len() < NONCE {
            return Err(anyhow!("The saved password is damaged"));
        }

        let (nonce, body) = raw.split_at(NONCE);
        let plain = self.keys.iter().find_map(|k| k.decrypt(XNonce::from_slice(nonce), body).ok()).ok_or_else(|| anyhow!("The saved password was encrypted on another computer or account"))?;

        Ok(String::from_utf8(plain)?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip() {
        let vault = Vault::with(&[[7; 32]], Place::File);
        let sealed = vault.seal("pässword").unwrap();
        assert_eq!(vault.open_secret(&sealed).unwrap(), "pässword");
        assert_ne!(sealed, vault.seal("pässword").unwrap());
        assert!(Vault::with(&[[8; 32]], Place::File).open_secret(&sealed).is_err());
    }

    #[test]
    fn older_key_still_opens() {
        let old = Vault::with(&[[7; 32]], Place::Keychain).seal("secret").unwrap();
        let vault = Vault::with(&[[8; 32], [7; 32]], Place::File);
        assert_eq!(vault.open_secret(&old).unwrap(), "secret");
        let new = vault.seal("secret").unwrap();
        assert_eq!(Vault::with(&[[8; 32]], Place::File).open_secret(&new).unwrap(), "secret");
    }
}
