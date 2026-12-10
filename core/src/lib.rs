//! Core logic for AIOPM: encryption, the vault file, site matching,
//! CSV import, the password generator and the browser protocol.
//!
//! This crate has no GUI code so it can be unit-tested on its own
//! (`cargo test -p aiopm-core`). The Tauri desktop app uses it.

pub mod crypto;
pub mod generator;
pub mod import;
pub mod ipc;
pub mod paths;
pub mod protocol;
pub mod site;
pub mod vault;

pub use vault::{Entry, EntryInput, Vault, VaultError};

/// Current time as Unix seconds.
pub fn now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}
