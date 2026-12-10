//! The encrypted vault file and the in-memory, unlocked vault.
//!
//! On disk (`vault.json`) only the header is readable: the key derivation
//! settings, a nonce and one ciphertext holding every entry. The whole
//! vault is re-encrypted with a fresh nonce on every save.

use crate::crypto::{self, CryptoError, Key, KdfParams};
use crate::site::site_key;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use uuid::Uuid;
use zeroize::Zeroizing;

const FORMAT: &str = "aiopm-vault";
const VERSION: u32 = 1;
const CIPHER: &str = "xchacha20poly1305";
pub const MIN_MASTER_LEN: usize = 10;

#[derive(Debug, thiserror::Error)]
pub enum VaultError {
    #[error("{0}")]
    Crypto(#[from] CryptoError),
    #[error("file error: {0}")]
    Io(#[from] std::io::Error),
    #[error("vault file is not valid: {0}")]
    Format(String),
    #[error("a vault already exists")]
    AlreadyExists,
    #[error("no vault has been created yet")]
    NoVault,
    #[error("entry not found")]
    NotFound,
    #[error("the master password must be at least {MIN_MASTER_LEN} characters")]
    WeakPassword,
    #[error("{0}")]
    Invalid(String),
}

/// What is written to disk.
#[derive(Debug, Serialize, Deserialize)]
struct VaultFile {
    format: String,
    version: u32,
    kdf: KdfParams,
    cipher: String,
    nonce: String,
    ciphertext: String,
}

/// Everything inside the encryption.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct VaultData {
    #[serde(default)]
    pub entries: Vec<Entry>,
    /// Sites the user answered "Never for this site" for.
    #[serde(default)]
    pub never_save: Vec<String>,
    #[serde(default)]
    pub settings: Settings,
    /// Removed entries, kept for `TRASH_DAYS` so a removal can be undone.
    #[serde(default)]
    pub trash: Vec<Trashed>,
}

pub const TRASH_DAYS: i64 = 30;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Trashed {
    pub entry: Entry,
    pub deleted: i64,
    /// Why it was removed, e.g. "login failed on example.com".
    #[serde(default)]
    pub reason: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Settings {
    pub auto_lock_minutes: u32,
}

impl Default for Settings {
    fn default() -> Self {
        Settings { auto_lock_minutes: 15 }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct OldPassword {
    pub password: String,
    pub changed: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Entry {
    pub id: Uuid,
    pub name: String,
    pub url: String,
    /// Site key used for matching (see `site::site_key`). Empty if the URL is unusable.
    pub site: String,
    pub username: String,
    pub password: String,
    #[serde(default)]
    pub notes: String,
    pub created: i64,
    pub updated: i64,
    #[serde(default)]
    pub last_used: Option<i64>,
    #[serde(default)]
    pub password_history: Vec<OldPassword>,
    /// Set by CSV import when two exports disagreed about the same login.
    #[serde(default)]
    pub needs_review: bool,
}

/// Fields the user can set when adding or editing an entry.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct EntryInput {
    #[serde(default)]
    pub name: String,
    pub url: String,
    pub username: String,
    pub password: String,
    #[serde(default)]
    pub notes: String,
}

impl Entry {
    pub fn new(input: EntryInput) -> Entry {
        let now = crate::now();
        let site = site_key(&input.url).unwrap_or_default();
        let name = if input.name.trim().is_empty() { site.clone() } else { input.name.trim().to_string() };
        Entry {
            id: Uuid::new_v4(),
            name,
            url: input.url.trim().to_string(),
            site,
            username: input.username,
            password: input.password,
            notes: input.notes,
            created: now,
            updated: now,
            last_used: None,
            password_history: vec![],
            needs_review: false,
        }
    }

    /// Changes the password, keeping the previous one in the history (last 10).
    pub fn set_password(&mut self, password: String) {
        if password == self.password {
            return;
        }
        let old = std::mem::replace(&mut self.password, password);
        if !old.is_empty() {
            self.password_history.insert(0, OldPassword { password: old, changed: crate::now() });
            self.password_history.truncate(10);
        }
        self.updated = crate::now();
    }
}

/// An unlocked vault. Dropping it forgets the key (the key is zeroed).
pub struct Vault {
    path: PathBuf,
    kdf: KdfParams,
    key: Key,
    pub data: VaultData,
}

impl std::fmt::Debug for Vault {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Vault").field("path", &self.path).field("entries", &self.data.entries.len()).finish()
    }
}

fn aad_for(kdf: &KdfParams) -> Vec<u8> {
    // Binds the readable header to the ciphertext so it cannot be swapped.
    format!(
        "{FORMAT}:{VERSION}:{CIPHER}:{}:{}:{}:{}:{}",
        kdf.algorithm, kdf.memory_kib, kdf.iterations, kdf.parallelism, kdf.salt
    )
    .into_bytes()
}

impl Vault {
    pub fn exists(path: &Path) -> bool {
        path.is_file()
    }

    /// Creates a new, empty vault protected by `master`.
    pub fn create(path: &Path, master: &str) -> Result<Vault, VaultError> {
        Self::create_with(path, master, KdfParams::new_random())
    }

    fn create_with(path: &Path, master: &str, kdf: KdfParams) -> Result<Vault, VaultError> {
        if Self::exists(path) {
            return Err(VaultError::AlreadyExists);
        }
        if master.chars().count() < MIN_MASTER_LEN {
            return Err(VaultError::WeakPassword);
        }
        let key = crypto::derive_key(master, &kdf)?;
        let vault = Vault { path: path.to_path_buf(), kdf, key, data: VaultData::default() };
        vault.save()?;
        Ok(vault)
    }

    /// Opens the vault with the master password.
    pub fn unlock(path: &Path, master: &str) -> Result<Vault, VaultError> {
        if !Self::exists(path) {
            return Err(VaultError::NoVault);
        }
        let text = std::fs::read_to_string(path)?;
        let file: VaultFile = serde_json::from_str(&text).map_err(|e| VaultError::Format(e.to_string()))?;
        if file.format != FORMAT || file.version != VERSION || file.cipher != CIPHER {
            return Err(VaultError::Format("unknown format, version or cipher".into()));
        }
        let key = crypto::derive_key(master, &file.kdf)?;
        let plain = crypto::decrypt(&key, &file.nonce, &file.ciphertext, &aad_for(&file.kdf))?;
        let mut data: VaultData = serde_json::from_slice(&plain).map_err(|e| VaultError::Format(e.to_string()))?;
        let cutoff = crate::now() - TRASH_DAYS * 24 * 3600;
        data.trash.retain(|t| t.deleted >= cutoff);
        Ok(Vault { path: path.to_path_buf(), kdf: file.kdf, key, data })
    }

    /// Encrypts and writes the vault. Writes to a temporary file first and keeps
    /// the previous version as `vault.json.bak`, so a crash never loses data.
    pub fn save(&self) -> Result<(), VaultError> {
        let plain = Zeroizing::new(serde_json::to_vec(&self.data).map_err(|e| VaultError::Format(e.to_string()))?);
        let (nonce, ciphertext) = crypto::encrypt(&self.key, &plain, &aad_for(&self.kdf));
        let file = VaultFile {
            format: FORMAT.into(),
            version: VERSION,
            kdf: self.kdf.clone(),
            cipher: CIPHER.into(),
            nonce,
            ciphertext,
        };
        let json = serde_json::to_string_pretty(&file).map_err(|e| VaultError::Format(e.to_string()))?;
        if let Some(dir) = self.path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let tmp = self.path.with_extension("json.tmp");
        std::fs::write(&tmp, json)?;
        if self.path.exists() {
            let _ = std::fs::copy(&self.path, self.path.with_extension("json.bak"));
        }
        std::fs::rename(&tmp, &self.path)?;
        Ok(())
    }

    /// Re-encrypts the vault under a new master password (and a new salt).
    pub fn change_master(&mut self, current: &str, new: &str) -> Result<(), VaultError> {
        let check = crypto::derive_key(current, &self.kdf)?;
        if !crypto::constant_time_eq(check.as_ref(), self.key.as_ref()) {
            return Err(VaultError::Crypto(CryptoError::Decrypt));
        }
        if new.chars().count() < MIN_MASTER_LEN {
            return Err(VaultError::WeakPassword);
        }
        let kdf = KdfParams { salt: KdfParams::new_random().salt, ..self.kdf.clone() };
        self.key = crypto::derive_key(new, &kdf)?;
        self.kdf = kdf;
        self.save()
    }

    // ----- entry helpers -----

    pub fn add(&mut self, input: EntryInput) -> Result<Entry, VaultError> {
        validate(&input)?;
        let entry = Entry::new(input);
        self.data.entries.push(entry.clone());
        self.save()?;
        Ok(entry)
    }

    pub fn update(&mut self, id: Uuid, input: EntryInput) -> Result<Entry, VaultError> {
        validate(&input)?;
        let e = self.data.entries.iter_mut().find(|e| e.id == id).ok_or(VaultError::NotFound)?;
        e.site = site_key(&input.url).unwrap_or_default();
        e.name = if input.name.trim().is_empty() { e.site.clone() } else { input.name.trim().to_string() };
        e.url = input.url.trim().to_string();
        e.username = input.username;
        e.notes = input.notes;
        e.set_password(input.password);
        e.updated = crate::now();
        e.needs_review = false;
        let out = e.clone();
        self.save()?;
        Ok(out)
    }

    /// Moves an entry to the trash (it can be restored for 30 days).
    pub fn delete(&mut self, id: Uuid) -> Result<(), VaultError> {
        self.trash(id, "")
    }

    pub fn trash(&mut self, id: Uuid, reason: &str) -> Result<(), VaultError> {
        let pos = self.data.entries.iter().position(|e| e.id == id).ok_or(VaultError::NotFound)?;
        let entry = self.data.entries.remove(pos);
        self.data.trash.insert(0, Trashed { entry, deleted: crate::now(), reason: reason.to_string() });
        self.save()
    }

    pub fn restore(&mut self, id: Uuid) -> Result<Entry, VaultError> {
        let pos = self.data.trash.iter().position(|t| t.entry.id == id).ok_or(VaultError::NotFound)?;
        let entry = self.data.trash.remove(pos).entry;
        self.data.entries.push(entry.clone());
        self.save()?;
        Ok(entry)
    }

    /// Deletes a trashed entry for good.
    pub fn purge(&mut self, id: Uuid) -> Result<(), VaultError> {
        let before = self.data.trash.len();
        self.data.trash.retain(|t| t.entry.id != id);
        if self.data.trash.len() == before {
            return Err(VaultError::NotFound);
        }
        self.save()
    }

    pub fn get(&self, id: Uuid) -> Option<&Entry> {
        self.data.entries.iter().find(|e| e.id == id)
    }

    pub fn get_mut(&mut self, id: Uuid) -> Option<&mut Entry> {
        self.data.entries.iter_mut().find(|e| e.id == id)
    }

    /// Entries whose site matches the given URL, most recently used first.
    pub fn for_url(&self, url: &str) -> Vec<&Entry> {
        let Some(site) = site_key(url) else { return vec![] };
        let mut v: Vec<&Entry> = self.data.entries.iter().filter(|e| e.site == site).collect();
        v.sort_by(|a, b| b.last_used.unwrap_or(0).cmp(&a.last_used.unwrap_or(0)).then(a.username.cmp(&b.username)));
        v
    }

    pub fn set_auto_lock(&mut self, minutes: u32) -> Result<(), VaultError> {
        self.data.settings.auto_lock_minutes = minutes.min(24 * 60);
        self.save()
    }
}

fn validate(input: &EntryInput) -> Result<(), VaultError> {
    if input.url.trim().is_empty() && input.name.trim().is_empty() {
        return Err(VaultError::Invalid("give the entry a website or a name".into()));
    }
    if input.password.is_empty() {
        return Err(VaultError::Invalid("the password is empty".into()));
    }
    Ok(())
}

#[cfg(test)]
pub(crate) fn test_vault(dir: &Path) -> Vault {
    Vault::create_with(&dir.join("vault.json"), "a long master password", KdfParams::new_for_tests()).unwrap()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn input(url: &str, user: &str, pw: &str) -> EntryInput {
        EntryInput { url: url.into(), username: user.into(), password: pw.into(), ..Default::default() }
    }

    #[test]
    fn create_save_unlock() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("vault.json");
        let mut v = test_vault(dir.path());
        v.add(input("https://login.example.com/", "me@x.com", "pw1")).unwrap();
        drop(v);

        let raw = std::fs::read_to_string(&path).unwrap();
        assert!(!raw.contains("pw1") && !raw.contains("me@x.com"), "vault file must not contain plaintext");

        assert!(Vault::unlock(&path, "wrong password!!").is_err());
        let v = Vault::unlock(&path, "a long master password").unwrap();
        assert_eq!(v.data.entries.len(), 1);
        assert_eq!(v.for_url("https://www.example.com/x").len(), 1);
        assert_eq!(v.for_url("https://example.org/").len(), 0);
    }

    #[test]
    fn change_master_password() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("vault.json");
        let mut v = test_vault(dir.path());
        assert!(v.change_master("not it", "another long password").is_err());
        v.change_master("a long master password", "another long password").unwrap();
        assert!(Vault::unlock(&path, "a long master password").is_err());
        assert!(Vault::unlock(&path, "another long password").is_ok());
    }

    #[test]
    fn trash_and_restore() {
        let dir = tempfile::tempdir().unwrap();
        let mut v = test_vault(dir.path());
        let id = v.add(input("a.com", "u", "pw")).unwrap().id;
        v.trash(id, "login failed").unwrap();
        assert!(v.data.entries.is_empty());
        assert_eq!(v.data.trash[0].reason, "login failed");
        v.restore(id).unwrap();
        assert_eq!(v.data.entries.len(), 1);
        v.delete(id).unwrap();
        v.purge(id).unwrap();
        assert!(v.data.trash.is_empty() && v.data.entries.is_empty());
    }

    #[test]
    fn password_history() {
        let mut e = Entry::new(input("a.com", "u", "one"));
        e.set_password("two".into());
        e.set_password("two".into());
        assert_eq!(e.password, "two");
        assert_eq!(e.password_history.len(), 1);
        assert_eq!(e.password_history[0].password, "one");
    }

    #[test]
    fn tampered_header_is_rejected() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("vault.json");
        drop(test_vault(dir.path()));
        let raw = std::fs::read_to_string(&path).unwrap();
        std::fs::write(&path, raw.replace("\"iterations\": 1", "\"iterations\": 2")).unwrap();
        assert!(Vault::unlock(&path, "a long master password").is_err());
    }
}
