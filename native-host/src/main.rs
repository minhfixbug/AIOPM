//! AIOPM native messaging host.
//!
//! Chrome/Edge start this small program when the extension calls
//! `chrome.runtime.sendNativeMessage("com.aiopm.host", ...)`. It reads the
//! message from stdin (4-byte length + JSON, as browsers require), forwards it
//! to the running AIOPM desktop app over a local connection, and writes the
//! app's answer back to stdout. It never sees or stores the vault itself.

use aiopm_core::ipc::{self, IpcRequest, MAX_MESSAGE};
use serde_json::{json, Value};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::time::Duration;

fn read_message(input: &mut impl Read) -> std::io::Result<Option<Value>> {
    let mut len = [0u8; 4];
    match input.read_exact(&mut len) {
        Ok(()) => {}
        Err(e) if e.kind() == std::io::ErrorKind::UnexpectedEof => return Ok(None),
        Err(e) => return Err(e),
    }
    let len = u32::from_ne_bytes(len) as usize;
    if len > MAX_MESSAGE {
        return Err(std::io::Error::new(std::io::ErrorKind::InvalidData, "message too large"));
    }
    let mut buf = vec![0u8; len];
    input.read_exact(&mut buf)?;
    Ok(Some(serde_json::from_slice(&buf).unwrap_or(Value::Null)))
}

fn write_message(out: &mut impl Write, value: &Value) -> std::io::Result<()> {
    let bytes = serde_json::to_vec(value)?;
    out.write_all(&(bytes.len() as u32).to_ne_bytes())?;
    out.write_all(&bytes)?;
    out.flush()
}

/// Sends one message to the desktop app and returns its answer.
fn ask_app(origin: &str, message: Value) -> Value {
    let wants_show = message.get("type").and_then(Value::as_str) == Some("show");
    let Some(info) = ipc::read_info() else {
        return json!({ "ok": false, "error": "app_not_running", "launched": false });
    };
    let addr = SocketAddr::from(([127, 0, 0, 1], info.port));
    let stream = match TcpStream::connect_timeout(&addr, Duration::from_millis(800)) {
        Ok(s) => s,
        Err(_) => {
            // The app is closed. Start it only when the user clicked "Open AIOPM".
            let launched = wants_show && info.app_path.as_deref().map(launch_app).unwrap_or(false);
            return json!({ "ok": false, "error": "app_not_running", "launched": launched });
        }
    };
    let _ = stream.set_read_timeout(Some(Duration::from_secs(30)));
    let request = IpcRequest { token: info.token, origin: origin.to_string(), message };
    let mut line = match serde_json::to_string(&request) {
        Ok(s) => s,
        Err(_) => return json!({ "ok": false, "error": "bad_request" }),
    };
    line.push('\n');
    let mut writer = &stream;
    if writer.write_all(line.as_bytes()).is_err() {
        return json!({ "ok": false, "error": "app_not_running", "launched": false });
    }
    let mut reader = BufReader::new(&stream).take(MAX_MESSAGE as u64);
    let mut answer = String::new();
    match reader.read_line(&mut answer) {
        Ok(n) if n > 0 => serde_json::from_str(&answer).unwrap_or_else(|_| json!({ "ok": false, "error": "bad_answer" })),
        _ => json!({ "ok": false, "error": "no_answer" }),
    }
}

fn launch_app(path: &str) -> bool {
    let mut cmd = std::process::Command::new(path);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const DETACHED_PROCESS: u32 = 0x0000_0008;
        const CREATE_NEW_PROCESS_GROUP: u32 = 0x0000_0200;
        const CREATE_BREAKAWAY_FROM_JOB: u32 = 0x0100_0000;
        // Break away from the browser's job so the app keeps running after this host exits.
        if cmd.creation_flags(DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP | CREATE_BREAKAWAY_FROM_JOB).spawn().is_ok() {
            return true;
        }
        cmd = std::process::Command::new(path);
        cmd.creation_flags(DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP);
    }
    cmd.spawn().is_ok()
}

fn main() {
    // Browsers pass the caller's origin, e.g. "chrome-extension://<id>/", as the first argument.
    let origin = std::env::args().nth(1).unwrap_or_default();
    let stdin = std::io::stdin();
    let stdout = std::io::stdout();
    let mut input = stdin.lock();
    let mut output = stdout.lock();
    loop {
        match read_message(&mut input) {
            Ok(Some(message)) => {
                let answer = ask_app(&origin, message);
                if write_message(&mut output, &answer).is_err() {
                    break;
                }
            }
            Ok(None) | Err(_) => break,
        }
    }
}
