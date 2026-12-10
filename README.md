<p align="center">
  <img src="docs/images/banner.svg" alt="AIOPM: one encrypted vault for Chrome and Edge" width="100%">
</p>

<p align="center">
  <b>The all-in-one password manager that lives on <i>your</i> PC.</b><br>
  One encrypted vault, shared by Chrome <i>and</i> Edge. No account, no server, no subscription.
</p>

<p align="center">
  <img alt="Platform: Windows" src="https://img.shields.io/badge/platform-Windows-0078D4?logo=windows&logoColor=white">
  <img alt="Rust" src="https://img.shields.io/badge/Rust-core-000000?logo=rust&logoColor=white">
  <img alt="Tauri 2" src="https://img.shields.io/badge/Tauri-2-24C8DB?logo=tauri&logoColor=white">
  <img alt="TypeScript" src="https://img.shields.io/badge/TypeScript-extension-3178C6?logo=typescript&logoColor=white">
  <img alt="Manifest V3" src="https://img.shields.io/badge/Chrome%20%26%20Edge-Manifest%20V3-4285F4?logo=googlechrome&logoColor=white">
  <img alt="Local-first" src="https://img.shields.io/badge/data-100%25%20local-2ea44f">
  <a href="LICENSE"><img alt="License: MIT" src="https://img.shields.io/badge/license-MIT-yellow"></a>
</p>

<p align="center">
  <a href="#-features">Features</a> ·
  <a href="#-see-it-in-action">Screenshots</a> ·
  <a href="#-how-it-works">How it works</a> ·
  <a href="#-security">Security</a> ·
  <a href="#-quick-start">Quick start</a> ·
  <a href="#-roadmap">Roadmap</a>
</p>

---

## 🤔 Why AIOPM?

If you use **both Chrome and Edge**, your passwords end up split in two
places. One browser has your work logins, the other has the rest, and neither
knows about the other. Cloud password managers fix that, but they ask you to
hand your whole digital life to somebody else's server.

**AIOPM takes a different path.** A small desktop app keeps **one encrypted
vault on your own disk**. A lightweight extension connects **both browsers** to
it, so a login saved in Edge fills in Chrome a second later. Nothing is ever
uploaded anywhere.

## ✨ Features

| | |
|---|---|
| 🔁 **One vault, two browsers** | Chrome and Edge share the same logins, live. |
| ⚡ **Click-to-fill** | Focus a username box and your accounts for that site drop down. Type to filter, and use the arrow keys and Enter. |
| 💾 **Smart save prompts** | After a sign-up or a new login: **Save**, **Not now** or **Never for this site**. It works on classic forms *and* modern JavaScript logins. |
| 🔄 **Password change detection** | Logged in with a new password? AIOPM offers to **update** the saved one and keeps a history of old passwords. |
| 🎲 **Strong password generator** | On sign-up forms it suggests a 20-character random password and fills the confirm box too. |
| 🧹 **Self-cleaning vault** | If a filled login gets rejected ("wrong password"), AIOPM offers to remove it. Removed logins go to a **Trash** with **Undo**. |
| 📥 **Import from Chrome and Edge** | Bring in both browsers' CSV exports. Duplicates are skipped, and conflicting passwords are flagged for review. |
| 🚀 **Starts with Windows** | Waits quietly in the tray, locked, so the browsers can always reach it. You can turn it off in Settings. |
| 🔒 **Auto-lock** | Locks after 15 idle minutes (you can change this) and wipes the key from memory. |
| 🧭 **Two-step logins** | Handles "email first, password next" flows like Google and Microsoft. |
| 🌙 **Dark mode** | Follows your Windows theme, in the app and in the page popups. |

## 📸 See it in action

<table>
  <tr>
    <td width="50%"><img src="docs/images/autofill.png" alt="Account list under the username field"><br><sub><b>Click-to-fill.</b> Your accounts for the site, right under the field.</sub></td>
    <td width="50%"><img src="docs/images/generator.png" alt="Strong password suggestion on a sign-up form"><br><sub><b>Generator.</b> A strong password on every sign-up form.</sub></td>
  </tr>
  <tr>
    <td width="50%"><img src="docs/images/save.png" alt="Save password prompt after signing up"><br><sub><b>Save prompt.</b> Appears after you sign up or log in with something new.</sub></td>
    <td width="50%"><img src="docs/images/remove.png" alt="Offer to remove a login that did not work"><br><sub><b>Self-cleaning.</b> Logins that stopped working can go to the Trash.</sub></td>
  </tr>
</table>

## 🧩 How it works

```mermaid
flowchart LR
    C["Chrome<br/>AIOPM extension"] -- native messaging --> H["aiopm-host.exe<br/>(tiny relay)"]
    E["Edge<br/>AIOPM extension"] -- native messaging --> H
    H -- "127.0.0.1 + secret token" --> A["AIOPM desktop app<br/>(Tauri · Rust)"]
    A <--> V[("vault.json<br/>encrypted, on your disk")]
```

- **Extension (TypeScript, Manifest V3).** One build works in both browsers.
  It finds login and sign-up forms, shows the popups, and fills fields. It
  never stores passwords.
- **Native host (Rust).** A tiny program the browser starts to pass messages
  to the app.
- **Desktop app (Tauri + Rust).** Holds the unlocked vault in memory, runs in
  the system tray, and has a window for browsing, editing, importing and the
  Trash.
- **Core library (Rust).** Encryption, the vault format, site matching, CSV
  import and the generator, all unit-tested.

## 🛡️ Security

| | |
|---|---|
| **Key derivation** | **Argon2id** (64 MiB memory, 3 passes) turns your master password into a 256-bit key. |
| **Encryption** | **XChaCha20-Poly1305** authenticated encryption, with a fresh random nonce on every save. The header is bound to the ciphertext. |
| **Libraries** | Well-known [RustCrypto](https://github.com/RustCrypto) crates. No home-made crypto. |
| **Storage** | A single file, `%APPDATA%\AIOPM\vault.json`. Writes are atomic, with an automatic `.bak`. |
| **Master password** | Never stored. If you lose it, the vault can't be opened, by design. |
| **Site isolation** | Page addresses come from the browser, not the page, so a site only ever gets **its own** logins. |
| **Local link** | The app listens on `127.0.0.1` only and requires a random secret token that only your Windows account can read. |
| **Clipboard** | Copied passwords are cleared after 30 seconds. |

> ⚠️ AIOPM is a personal project and hasn't had a professional security
> audit. Read the code (it's small!) and decide for yourself.

## 🚀 Quick start

**Needs:** Windows 10/11, [Rust](https://www.rust-lang.org/tools/install),
[Node.js LTS](https://nodejs.org) and the
[C++ Build Tools](https://aka.ms/vs/stable/vs_BuildTools.exe) ("Desktop
development with C++").

```powershell
git clone https://github.com/minhfixbug/AIOPM.git
cd AIOPM
powershell -ExecutionPolicy Bypass -File scripts\build-all.ps1
```

Then:

1. Install the app from `target\release\bundle\nsis\` and create your master
   password.
2. Open `chrome://extensions` and `edge://extensions`, turn on **Developer
   mode**, click **Load unpacked**, and choose `extension\dist`.
3. *(Optional)* Import your Chrome and Edge passwords with **Import CSV** in
   the app.

📖 **New to all this?** The [step-by-step setup guide](docs/SETUP.md) walks
through every click, from installing the tools to troubleshooting.

## 🗂️ Project layout

```
AIOPM/
├── core/          Rust library: crypto, vault, site matching, import, generator (+ tests)
├── desktop/       Tauri app: Rust backend (src-tauri/) + TypeScript UI (src/)
├── native-host/   aiopm-host.exe: browser ⇄ app relay
├── extension/     Chrome/Edge Manifest V3 extension (TypeScript, esbuild)
├── scripts/       build-all.ps1, register-host.ps1, unregister-host.ps1
└── docs/          Setup guide and screenshots
```

Run the tests with `cargo test -p aiopm-core`.

## 🗺️ Roadmap

- [x] Encrypted local vault (Argon2id + XChaCha20-Poly1305)
- [x] Chrome and Edge extension with click-to-fill
- [x] Save, update and "never for this site" prompts
- [x] Password generator
- [x] Chrome/Edge CSV import with dedupe
- [x] Failed-login cleanup with Trash and Undo
- [ ] Windows Hello unlock
- [x] Start with Windows (waits locked in the tray)
- [ ] Password health report (weak, reused or old passwords)
- [ ] TOTP / 2FA codes
- [ ] Encrypted backup and restore
- [ ] Firefox support

## 🤝 Contributing

Ideas, bug reports and pull requests are welcome. Please open an issue first
for bigger changes. If you find a security problem, please report it privately
instead of opening a public issue.

## 📄 License

[MIT](LICENSE): free to use, change and share. Just keep the copyright notice.

<p align="center"><sub>Made with 🦀 Rust and ☕ by <a href="https://github.com/minhfixbug">minhfixbug</a></sub></p>
