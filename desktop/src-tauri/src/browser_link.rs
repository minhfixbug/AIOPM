//! Local connection used by the native messaging host (see core/src/ipc.rs).

use crate::{show_main_window, SharedState};
use aiopm_core::{
    crypto,
    ipc::{self, IpcInfo, IpcRequest, MAX_MESSAGE},
    paths,
    protocol::{self, BrowserRequest},
    Vault,
};
use serde_json::{json, Value};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::time::Duration;
use tauri::{AppHandle, Emitter};

pub fn start(app: AppHandle, shared: SharedState) -> std::io::Result<()> {
    let listener = TcpListener::bind(("127.0.0.1", 0))?;
    let info = IpcInfo {
        port: listener.local_addr()?.port(),
        token: crypto::random_hex(32),
        pid: std::process::id(),
        app_path: std::env::current_exe().ok().map(|p| p.to_string_lossy().into_owned()),
    };
    ipc::write_info(&info)?;
    let token = info.token;
    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let (app, shared, token) = (app.clone(), shared.clone(), token.clone());
            std::thread::spawn(move || {
                let _ = serve(stream, &app, &shared, &token);
            });
        }
    });
    Ok(())
}

fn serve(stream: TcpStream, app: &AppHandle, shared: &SharedState, token: &str) -> std::io::Result<()> {
    stream.set_read_timeout(Some(Duration::from_secs(5)))?;
    let mut line = String::new();
    BufReader::new(&stream).take(MAX_MESSAGE as u64).read_line(&mut line)?;
    let answer = answer(&line, app, shared, token);
    let mut out = serde_json::to_string(&answer).unwrap_or_else(|_| "{}".into());
    out.push('\n');
    (&stream).write_all(out.as_bytes())
}

fn answer(line: &str, app: &AppHandle, shared: &SharedState, token: &str) -> Value {
    let Ok(req) = serde_json::from_str::<IpcRequest>(line) else {
        return json!({ "ok": false, "error": "bad_request" });
    };
    if !crypto::constant_time_eq(req.token.as_bytes(), token.as_bytes()) {
        return json!({ "ok": false, "error": "unauthorized" });
    }
    let request: BrowserRequest = match serde_json::from_value(req.message) {
        Ok(r) => r,
        Err(e) => return json!({ "ok": false, "error": format!("bad_message: {e}") }),
    };
    let (is_show, changes_vault, is_user_action) = match &request {
        BrowserRequest::Show => (true, false, true),
        BrowserRequest::Save { .. } | BrowserRequest::Update { .. } | BrowserRequest::Never { .. }
        | BrowserRequest::Remove { .. }
        | BrowserRequest::Restore { .. } => (false, true, true),
        BrowserRequest::Fill { .. } => (false, false, true),
        _ => (false, false, false),
    };
    if is_show {
        let handle = app.clone();
        let _ = app.run_on_main_thread(move || show_main_window(&handle));
    }
    if is_user_action {
        shared.touch();
    }
    let mut guard = shared.vault.lock().unwrap();
    let result = protocol::handle(guard.as_mut(), Vault::exists(&paths::vault_path()), request);
    drop(guard);
    if changes_vault && result["ok"] == true {
        let _ = app.emit("vault-changed", ());
    }
    result
}
