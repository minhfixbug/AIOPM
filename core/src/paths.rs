//! Where AIOPM keeps its files. On Windows this is %APPDATA%\AIOPM.
//! Set the AIOPM_DATA_DIR environment variable to use another folder.

use std::path::PathBuf;

pub fn data_dir() -> PathBuf {
    if let Some(dir) = std::env::var_os("AIOPM_DATA_DIR") {
        return PathBuf::from(dir);
    }
    dirs::data_dir().unwrap_or_else(std::env::temp_dir).join("AIOPM")
}

pub fn vault_path() -> PathBuf {
    data_dir().join("vault.json")
}

pub fn ipc_info_path() -> PathBuf {
    data_dir().join("ipc.json")
}
