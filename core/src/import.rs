//! Imports the CSV files that Chrome and Edge export
//! (Settings > Passwords > Export passwords).
//!
//! Chrome: name,url,username,password,note
//! Edge:   name,url,username,password   (newer versions also add note)
//!
//! Duplicates are skipped: a row is a duplicate when the same site, username
//! and password are already in the vault. When the site and username match
//! but the password is different, both are kept and marked "needs review".

use crate::site::site_key;
use crate::vault::{Entry, EntryInput, Vault, VaultError};
use serde::Serialize;

#[derive(Debug, Default, Serialize, PartialEq)]
pub struct ImportReport {
    pub rows: usize,
    pub added: usize,
    pub duplicates: usize,
    pub conflicts: usize,
    pub skipped: usize,
}

struct Columns {
    name: Option<usize>,
    url: Option<usize>,
    username: Option<usize>,
    password: usize,
    note: Option<usize>,
}

fn find(headers: &[String], names: &[&str]) -> Option<usize> {
    headers.iter().position(|h| names.contains(&h.as_str()))
}

fn same_login(e: &Entry, site: &str, url: &str, username: &str) -> bool {
    let same_site = if site.is_empty() { e.url.eq_ignore_ascii_case(url) } else { e.site == site };
    same_site && e.username.eq_ignore_ascii_case(username)
}

pub fn import_csv(vault: &mut Vault, text: &str) -> Result<ImportReport, VaultError> {
    let text = text.trim_start_matches('\u{feff}');
    let mut reader = csv::ReaderBuilder::new().flexible(true).trim(csv::Trim::Headers).from_reader(text.as_bytes());
    let headers: Vec<String> = reader
        .headers()
        .map_err(|e| VaultError::Invalid(format!("could not read the CSV header: {e}")))?
        .iter()
        .map(|h| h.trim().to_ascii_lowercase())
        .collect();
    let cols = Columns {
        name: find(&headers, &["name", "title"]),
        url: find(&headers, &["url", "website", "login_uri", "origin"]),
        username: find(&headers, &["username", "user", "login", "login_username", "email"]),
        password: find(&headers, &["password", "login_password"]).ok_or_else(|| {
            VaultError::Invalid("this CSV has no 'password' column; export it from Chrome or Edge password settings".into())
        })?,
        note: find(&headers, &["note", "notes", "extra"]),
    };

    let mut report = ImportReport::default();
    for record in reader.records() {
        report.rows += 1;
        let Ok(record) = record else {
            report.skipped += 1;
            continue;
        };
        let get = |i: Option<usize>| i.and_then(|i| record.get(i)).unwrap_or("").to_string();
        let password = get(Some(cols.password));
        let url = get(cols.url).trim().to_string();
        let username = get(cols.username);
        if password.is_empty() || (url.is_empty() && get(cols.name).trim().is_empty()) {
            report.skipped += 1;
            continue;
        }
        let site = site_key(&url).unwrap_or_default();

        let matches: Vec<usize> = vault
            .data
            .entries
            .iter()
            .enumerate()
            .filter(|(_, e)| same_login(e, &site, &url, &username))
            .map(|(i, _)| i)
            .collect();
        if matches.iter().any(|&i| vault.data.entries[i].password == password) {
            report.duplicates += 1;
            continue;
        }
        let mut entry = Entry::new(EntryInput { name: get(cols.name), url, username, password, notes: get(cols.note) });
        if !matches.is_empty() {
            entry.needs_review = true;
            for &i in &matches {
                vault.data.entries[i].needs_review = true;
            }
            report.conflicts += 1;
        } else {
            report.added += 1;
        }
        vault.data.entries.push(entry);
    }
    if report.added + report.conflicts > 0 {
        vault.save()?;
    }
    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chrome_then_edge() {
        let dir = tempfile::tempdir().unwrap();
        let mut v = crate::vault::test_vault(dir.path());
        let chrome = "\u{feff}name,url,username,password,note\n\
            accounts.google.com,https://accounts.google.com/signin,me@gmail.com,pw1,\n\
            github.com,https://github.com/login,me,gh1,my note\n\
            github.com,https://github.com/session,me,gh1,\n\
            broken,https://x.com/,,,\n";
        let r = import_csv(&mut v, chrome).unwrap();
        assert_eq!(r, ImportReport { rows: 4, added: 2, duplicates: 1, conflicts: 0, skipped: 1 });

        let edge = "name,url,username,password\n\
            mail.google.com,https://mail.google.com/,ME@gmail.com,pw1\n\
            github.com,https://github.com/login,me,gh-NEW\n\
            example.org,https://example.org/,bob,b\n";
        let r = import_csv(&mut v, edge).unwrap();
        assert_eq!(r, ImportReport { rows: 3, added: 1, duplicates: 1, conflicts: 1, skipped: 0 });
        assert_eq!(v.data.entries.len(), 4);
        assert_eq!(v.data.entries.iter().filter(|e| e.needs_review).count(), 2);
        assert_eq!(v.data.entries.iter().find(|e| e.site == "github.com").unwrap().notes, "my note");

        // Importing the same file again changes nothing.
        let r = import_csv(&mut v, edge).unwrap();
        assert_eq!(r.duplicates, 3);
    }

    #[test]
    fn missing_password_column() {
        let dir = tempfile::tempdir().unwrap();
        let mut v = crate::vault::test_vault(dir.path());
        assert!(import_csv(&mut v, "a,b\n1,2\n").is_err());
    }
}
