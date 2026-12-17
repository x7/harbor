use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use anyhow::Result;
use sha2::{Digest, Sha256};

use crate::store::write_atomic;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Trust {
    Known,
    New,
    Changed,
}

pub struct Hosts {
    path: PathBuf,
    known: BTreeMap<String, String>,
}

pub fn fingerprint(cert: &[u8]) -> String {
    let hash = Sha256::digest(cert);

    hash.iter().map(|b| format!("{b:02X}")).collect::<Vec<_>>().join(":")
}

impl Hosts {
    pub fn load(home: &Path) -> Self {
        let path = home.join("certificates.json");
        let known = std::fs::read(&path).ok().and_then(|raw| serde_json::from_slice(&raw).ok()).unwrap_or_default();

        Self { path, known }
    }

    pub fn check(&self, host: &str, print: &str) -> Trust {
        match self.known.get(host) {
            Some(known) if known == print => Trust::Known,
            Some(_) => Trust::Changed,
            None => Trust::New,
        }
    }

    pub fn trust(&mut self, host: &str, print: &str) -> Result<()> {
        self.known.insert(host.to_string(), print.to_string());

        write_atomic(&self.path, &serde_json::to_vec_pretty(&self.known)?)
    }

    pub fn len(&self) -> usize {
        self.known.len()
    }

    pub fn is_empty(&self) -> bool {
        self.known.is_empty()
    }

    pub fn clear(&mut self) -> Result<()> {
        self.known.clear();

        write_atomic(&self.path, b"{}")
    }
}
