//! How the native messaging host finds and talks to the running desktop app.
//!
//! The desktop app listens on 127.0.0.1 on a random port and writes the port
//! plus a random secret token to `%APPDATA%\AIOPM\ipc.json` (only your Windows
//! account can read that folder). The host must send the token with every
//! request, so other programs cannot simply connect and ask for passwords.
//!
//! Wire format: one JSON line in, one JSON line out:
//!   -> {"token": "...", "origin": "chrome-extension://.../", "message": {...}}
//!   <- {...response...}

use serde::{Deserialize, Serialize};

/// Largest message accepted in either direction (1 MiB, Chrome's limit to hosts).
pub const MAX_MESSAGE: usize = 1024 * 1024;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct IpcInfo {
    pub port: u16,
    pub token: String,
    pub pid: u32,
    /// Path of the desktop app, so the host can start it if it is not running.
    #[serde(default)]
    pub app_path: Option<String>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct IpcRequest {
    pub token: String,
    #[serde(default)]
    pub origin: String,
    pub message: serde_json::Value,
}

pub fn write_info(info: &IpcInfo) -> std::io::Result<()> {
    let path = crate::paths::ipc_info_path();
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    std::fs::write(path, serde_json::to_string_pretty(info)?)
}

pub fn read_info() -> Option<IpcInfo> {
    let text = std::fs::read_to_string(crate::paths::ipc_info_path()).ok()?;
    serde_json::from_str(&text).ok()
}
