//! Messages from the browser extension and how the vault answers them.
//!
//! Every request carries the URL of the page (the extension takes it from the
//! browser itself, not from the page). Passwords are only ever returned for
//! entries whose site matches that URL.

use crate::site::site_key;
use crate::vault::{Entry, EntryInput, Vault};
use serde::Deserialize;
use serde_json::{json, Value};
use uuid::Uuid;

#[derive(Debug, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum BrowserRequest {
    /// Is the app running, does a vault exist, is it unlocked?
    Status,
    /// Accounts saved for this page (no passwords).
    List { url: String },
    /// Username and password of one account, to fill into the page.
    Fill { id: Uuid, url: String },
    /// After a form was submitted: is this login new, unchanged or changed?
    Check { url: String, username: String, password: String },
    /// Save a new login (or update it, if this site and username already exist).
    Save { url: String, username: String, password: String },
    /// Replace the password of an existing login.
    Update { id: Uuid, url: String, password: String },
    /// Never offer to save passwords on this site.
    Never { url: String },
    /// Move a login that didn't work to the trash (it can be restored).
    Remove { id: Uuid, url: String },
    /// Undo `Remove`.
    Restore { id: Uuid },
    /// Bring the desktop window to the front (handled by the app itself).
    Show,
}

fn locked() -> Value {
    json!({ "ok": false, "error": "locked" })
}

fn err(msg: &str) -> Value {
    json!({ "ok": false, "error": msg })
}

fn account(e: &Entry) -> Value {
    json!({ "id": e.id, "username": e.username, "name": e.name })
}

/// Answers one request. `vault` is None when the vault is locked.
pub fn handle(vault: Option<&mut Vault>, vault_exists: bool, req: BrowserRequest) -> Value {
    if let BrowserRequest::Status = req {
        return json!({ "ok": true, "hasVault": vault_exists, "locked": vault.is_none() });
    }
    if let BrowserRequest::Show = req {
        return json!({ "ok": true });
    }
    let Some(v) = vault else { return locked() };

    match req {
        BrowserRequest::Status | BrowserRequest::Show => unreachable!(),

        BrowserRequest::List { url } => {
            let accounts: Vec<Value> = v.for_url(&url).into_iter().map(account).collect();
            json!({ "ok": true, "accounts": accounts })
        }

        BrowserRequest::Fill { id, url } => {
            let site = site_key(&url);
            let Some(e) = v.get_mut(id) else { return err("not_found") };
            if site.as_deref() != Some(e.site.as_str()) {
                return err("site_mismatch");
            }
            e.last_used = Some(crate::now());
            let out = json!({ "ok": true, "username": e.username, "password": e.password });
            let _ = v.save();
            out
        }

        BrowserRequest::Check { url, username, password } => {
            let Some(site) = site_key(&url) else { return json!({ "ok": true, "result": "ignore" }) };
            if password.is_empty() {
                return json!({ "ok": true, "result": "ignore" });
            }
            if v.data.never_save.contains(&site) {
                return json!({ "ok": true, "result": "never" });
            }
            let candidates = v.for_url(&url);
            if candidates.iter().any(|e| e.password == password && (username.is_empty() || e.username.eq_ignore_ascii_case(&username))) {
                return json!({ "ok": true, "result": "same" });
            }
            let target = if username.is_empty() {
                // A "change password" form often has no username field.
                if candidates.len() == 1 { Some(candidates[0]) } else { None }
            } else {
                candidates.iter().copied().find(|e| e.username.eq_ignore_ascii_case(&username))
            };
            match target {
                Some(e) => json!({ "ok": true, "result": "changed", "id": e.id, "username": e.username }),
                None => json!({ "ok": true, "result": "new", "site": site }),
            }
        }

        BrowserRequest::Save { url, username, password } => {
            if password.is_empty() {
                return err("empty_password");
            }
            let existing = v.for_url(&url).into_iter().find(|e| e.username.eq_ignore_ascii_case(&username)).map(|e| e.id);
            if let Some(id) = existing {
                let e = v.get_mut(id).unwrap();
                e.set_password(password);
                return match v.save() {
                    Ok(()) => json!({ "ok": true, "id": id, "updated": true }),
                    Err(e) => err(&e.to_string()),
                };
            }
            let origin = url::Url::parse(&url).map(|u| u.origin().ascii_serialization()).unwrap_or(url);
            match v.add(EntryInput { name: String::new(), url: origin, username, password, notes: String::new() }) {
                Ok(e) => json!({ "ok": true, "id": e.id }),
                Err(e) => err(&e.to_string()),
            }
        }

        BrowserRequest::Update { id, url, password } => {
            let site = site_key(&url);
            let Some(e) = v.get_mut(id) else { return err("not_found") };
            if site.as_deref() != Some(e.site.as_str()) {
                return err("site_mismatch");
            }
            e.set_password(password);
            match v.save() {
                Ok(()) => json!({ "ok": true }),
                Err(e) => err(&e.to_string()),
            }
        }

        BrowserRequest::Remove { id, url } => {
            let site = site_key(&url);
            let Some(e) = v.get(id) else { return err("not_found") };
            if site.as_deref() != Some(e.site.as_str()) {
                return err("site_mismatch");
            }
            let reason = format!("login failed on {}", e.site);
            match v.trash(id, &reason) {
                Ok(()) => json!({ "ok": true }),
                Err(e) => err(&e.to_string()),
            }
        }

        BrowserRequest::Restore { id } => match v.restore(id) {
            Ok(_) => json!({ "ok": true }),
            Err(e) => err(&e.to_string()),
        },

        BrowserRequest::Never { url } => {
            let Some(site) = site_key(&url) else { return err("bad_url") };
            if !v.data.never_save.contains(&site) {
                v.data.never_save.push(site);
            }
            match v.save() {
                Ok(()) => json!({ "ok": true }),
                Err(e) => err(&e.to_string()),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn req(v: Value) -> BrowserRequest {
        serde_json::from_value(v).unwrap()
    }

    #[test]
    fn save_check_fill_flow() {
        let dir = tempfile::tempdir().unwrap();
        let mut v = crate::vault::test_vault(dir.path());
        let url = "https://www.example.com/signup";

        assert_eq!(handle(None, true, req(json!({"type":"list","url":url})))["error"], "locked");

        let r = handle(Some(&mut v), true, req(json!({"type":"check","url":url,"username":"bob","password":"p1"})));
        assert_eq!(r["result"], "new");
        let r = handle(Some(&mut v), true, req(json!({"type":"save","url":url,"username":"bob","password":"p1"})));
        let id = r["id"].as_str().unwrap().to_string();
        assert_eq!(v.data.entries[0].url, "https://www.example.com");

        let r = handle(Some(&mut v), true, req(json!({"type":"check","url":"https://example.com/login","username":"bob","password":"p1"})));
        assert_eq!(r["result"], "same");
        let r = handle(Some(&mut v), true, req(json!({"type":"check","url":url,"username":"","password":"p2"})));
        assert_eq!(r["result"], "changed");
        assert_eq!(r["id"], id.as_str());

        let r = handle(Some(&mut v), true, req(json!({"type":"list","url":"https://login.example.com/"})));
        assert_eq!(r["accounts"][0]["username"], "bob");
        assert!(r["accounts"][0].get("password").is_none());

        let r = handle(Some(&mut v), true, req(json!({"type":"fill","id":id,"url":"https://example.com/"})));
        assert_eq!(r["password"], "p1");
        let r = handle(Some(&mut v), true, req(json!({"type":"fill","id":id,"url":"https://evil.com/"})));
        assert_eq!(r["error"], "site_mismatch");

        let r = handle(Some(&mut v), true, req(json!({"type":"remove","id":id,"url":"https://evil.com/"})));
        assert_eq!(r["error"], "site_mismatch");
        let r = handle(Some(&mut v), true, req(json!({"type":"remove","id":id,"url":"https://example.com/login"})));
        assert_eq!(r["ok"], true);
        assert!(v.data.entries.is_empty());
        handle(Some(&mut v), true, req(json!({"type":"restore","id":id})));
        assert_eq!(v.data.entries.len(), 1);

        handle(Some(&mut v), true, req(json!({"type":"never","url":"https://other.net/"})));
        let r = handle(Some(&mut v), true, req(json!({"type":"check","url":"https://a.other.net/","username":"x","password":"y"})));
        assert_eq!(r["result"], "never");
    }
}
