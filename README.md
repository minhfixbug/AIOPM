# AIOPM: All-in-one password manager

A personal, local-only password manager for Windows. One encrypted vault is
shared by **Chrome and Edge**, so a login saved in one browser fills in the
other.

Version 0.1 can:

- **Fill logins.** Click into a username or password box and a small list of
  the accounts saved for that site appears under it. Click one (or use the
  arrow keys and Enter) to fill it.
- **Offer to save logins.** After you sign up or log in with a new password, a
  card asks: **Save**, **Not now** or **Never for this site**. If you log in
  with a different password than the saved one, it offers to **Update** it.
- **Suggest strong passwords.** On sign-up and "new password" boxes it offers a
  20-character random password and fills both the password and confirm boxes.
- **Import from Chrome and Edge.** Import the CSV files both browsers export.
  Logins already in the vault are skipped, so importing both files is safe.

---

## How it fits together

```
 Chrome ─┐                          ┌──────────────────────────────┐
         ├─ AIOPM extension ──►  aiopm-host.exe  ──► AIOPM desktop app │
 Edge  ──┘   (same code)       (small helper the     (holds the unlocked
                                browser starts)       vault, tray icon)
                                                     │
                                                     ▼
                                       %APPDATA%\AIOPM\vault.json (encrypted)
```

| Folder | What it is |
|---|---|
| `core/` | Rust library: encryption, the vault file, site matching, CSV import, generator. It has unit tests. |
| `desktop/` | The Tauri desktop app (Rust in `src-tauri/`, window UI in `src/`). |
| `native-host/` | `aiopm-host.exe`, the helper Chrome/Edge start to reach the app ("native messaging"). |
| `extension/` | The Manifest V3 browser extension (TypeScript). One build works in both browsers. |
| `scripts/` | PowerShell scripts that build everything and register the helper. |

### Security in brief

- **Encryption:** your master password goes through **Argon2id** (64 MiB of
  memory, 3 passes) to make a 256-bit key. The vault is encrypted with
  **XChaCha20-Poly1305**, which also detects tampering. Both come from the
  well-known RustCrypto libraries. None of the crypto is home-made.
- **Nothing leaves your PC.** There is no server and no sync. The vault is the
  single file `%APPDATA%\AIOPM\vault.json`. Every save rewrites it safely, and
  the previous copy is kept as `vault.json.bak`.
- **The master password is never stored.** When the vault locks (Lock button,
  tray menu, or after 15 idle minutes, which you can change), the key is wiped
  from memory.
- **A site only gets its own logins.** The extension takes the page address
  from the browser, not from the page. The app only gives out a password when
  the site matches (so `mail.google.com` can use a `google.com` login, but
  `evil.com` gets nothing).
- **The helper must prove it's allowed.** The app only listens on
  `127.0.0.1` and wants a random secret from `%APPDATA%\AIOPM\ipc.json` with
  every request. Only your Windows account can read that file.
- **If you forget the master password, the vault can't be recovered.** Write
  it down somewhere safe.

---

## Setup (step by step)

You do steps 1–3 once. They take about 30–45 minutes, mostly waiting for
downloads.

### 1. Install the tools

1. **Microsoft C++ Build Tools.** Download the installer directly from
   <https://aka.ms/vs/stable/vs_BuildTools.exe> (or find "Build Tools for
   Visual Studio" under "Tools for Visual Studio" on
   <https://visualstudio.microsoft.com/downloads/>). Run it, tick
   **"Desktop development with C++"**, and click Install (it is several GB).
2. **WebView2.** Windows 10 and 11 already have it. Nothing to do.
3. **Rust.** Download `rustup-init.exe` from
   <https://www.rust-lang.org/tools/install>, run it, and press **Enter** to
   accept the defaults. That installs the `x86_64-pc-windows-msvc` toolchain,
   which is the one you want.
4. **Node.js.** Download the **LTS** installer from <https://nodejs.org> and
   install it with the default options.
5. **Close every terminal window and open a new one** so it sees the new
   tools. Then check them (each command should print a version number):

   ```powershell
   rustc --version
   cargo --version
   node --version
   npm --version
   ```

### 2. Build everything

Open **PowerShell**, go to this folder, and run the build script:

```powershell
cd C:\Users\Admin\Documents\AIOPM
powershell -ExecutionPolicy Bypass -File scripts\build-all.ps1
```

The script:

1. runs the vault tests,
2. builds the extension into `extension\dist`,
3. builds the helper `aiopm-host.exe`,
4. builds the desktop app and its installer (the first build takes 5–15
   minutes),
5. registers the helper with Chrome and Edge. This writes two registry keys
   under your own account and doesn't need admin rights.

When it finishes it prints "All done." If something fails, see
[Troubleshooting](#troubleshooting).

### 3. Install and start the desktop app

1. Run the installer it built:
   `target\release\bundle\nsis\AIOPM_0.1.0_x64-setup.exe`.
   Windows SmartScreen may warn you because the app isn't signed. Click
   **More info → Run anyway** (it's your own build).
2. Start **AIOPM** from the Start menu.
3. Choose your **master password**. Use at least 10 characters; a short
   sentence works well.

Closing the window keeps AIOPM running in the **system tray** (near the clock),
so the browsers can still reach it. To quit, right-click the tray icon and
choose **Quit AIOPM**. If you want AIOPM to start with Windows, press `Win+R`,
type `shell:startup`, and put a shortcut to AIOPM in that folder.

### 4. Load the extension in Chrome

1. Open `chrome://extensions`.
2. Turn on **Developer mode** (top right).
3. Click **Load unpacked** and choose the folder
   `C:\Users\Admin\Documents\AIOPM\extension\dist`.
4. Click the puzzle-piece icon in the toolbar and pin **AIOPM**.

### 5. Load the extension in Edge

1. Open `edge://extensions`.
2. Turn on **Developer mode** (left side).
3. Click **Load unpacked** and choose the same `extension\dist` folder.

The extension ID is **`ocbchbpnlbcnlenmmmclbikfjejanldi`** in both browsers
(the `key` in the manifest fixes it). The helper only accepts that ID.

### 6. Import your existing passwords

1. **Chrome:** open `chrome://password-manager/settings` → **Export
   passwords** → save the file.
2. **Edge:** open `edge://wallet/passwords` → the **⋯** menu (or Settings) →
   **Export passwords** → save the file.
3. In AIOPM click **Import CSV**, pick the Chrome file, then do the same with
   the Edge file.
   - Logins already in the vault (same site, username and password) are
     skipped.
   - If Chrome and Edge have **different** passwords for the same login, both
     are kept and marked **Review**. Open each one, keep the right one, and
     delete the other.
4. **Delete both CSV files and empty the Recycle Bin.** They hold your
   passwords in plain text.

### 7. Turn off the browsers' own password saving

Otherwise both the browser and AIOPM will ask to save every password.

- Chrome: `chrome://password-manager/settings` → turn off **Offer to save
  passwords** and **Sign in automatically**.
- Edge: `edge://settings/autofill/passwords` (or Settings → Passwords) → turn
  off **Offer to save passwords** and **Autofill passwords**.

---

## Daily use

- **Log in:** click the username box and pick your account from the list.
- **Sign up:** click the password box and pick "Use a strong password". When
  you submit, choose **Save** on the card at the top right of the page. You
  can correct the username on the card before saving.
- **Changed a password:** log in with the new one and choose **Update**.
- **A saved login stopped working:** if you log in with a password AIOPM
  filled and the site says it's wrong, AIOPM asks whether to **Remove** it.
  Removed logins go to the **Trash** in the app (with **Undo** right away, and
  **Restore** for 30 days). If you then log in with the right password,
  AIOPM offers to save it.
- **AIOPM is locked:** the list under the field says so. Click it to open
  AIOPM, unlock, then click the field again.
- **Toolbar button:** shows whether AIOPM is unlocked and the logins for the
  current site (Fill / Copy password). It also has a password generator.
- **In the app:** search, add, edit, delete (to the Trash), see old passwords, copy. Copied
  passwords are cleared from the clipboard after 30 seconds. **Settings** has
  the auto-lock time, the "never save" sites list, and changing the master
  password.
- **Back up:** copy `%APPDATA%\AIOPM\vault.json` to a USB stick or cloud drive.
  It stays encrypted.

---

## Rebuilding after you change code

| You changed | Run | Then |
|---|---|---|
| `extension/` | `cd extension` then `npm run build` | Click the reload ↻ icon on the AIOPM card in `chrome://extensions` / `edge://extensions`, and refresh open tabs |
| `desktop/` or `core/` | `cd desktop` then `npm run tauri build` | Quit AIOPM from the tray and run the new installer |
| `native-host/` | `cargo build --release -p aiopm-host` | `powershell -ExecutionPolicy Bypass -File scripts\register-host.ps1` |

To try the desktop app without installing it, run `npm run tauri dev` in
`desktop/`. It opens the app with live reload of the window UI.

Run the vault tests with `cargo test -p aiopm-core`.

---

## Troubleshooting

**"The AIOPM helper is not registered"** in the browser: run
`powershell -ExecutionPolicy Bypass -File scripts\register-host.ps1`, then
fully close and reopen the browser. You can check
`%LOCALAPPDATA%\AIOPM\com.aiopm.host.json`. Its `path` should point to
`aiopm-host.exe`, and its `allowed_origins` should contain
`chrome-extension://ocbchbpnlbcnlenmmmclbikfjejanldi/`.

**"The AIOPM app is not running"**: start AIOPM from the Start menu, or click
the message, which starts it if it has run at least once.

**Nothing appears under the field**: the list only shows when you have saved
logins for that site. Check that the vault is unlocked, and refresh the page
after reloading the extension.

**`link.exe not found` or `MSVC` errors while building**: the C++ Build Tools
are missing the "Desktop development with C++" workload. Run the Visual Studio
Installer and add it, then open a new terminal.

**`cargo` or `npm` "is not recognized"**: open a new terminal after installing
Rust or Node.

**Script is blocked ("running scripts is disabled")**: use the
`powershell -ExecutionPolicy Bypass -File ...` form shown above.

**Forgot the master password**: the vault can't be opened. To start over,
quit AIOPM and delete `%APPDATA%\AIOPM\vault.json` (and `vault.json.bak`).

---

## Putting the code on GitHub

`.gitignore` already keeps out build output and anything with passwords in it
(`*.csv`, `vault.json`, keys). Your real vault lives in `%APPDATA%\AIOPM`,
outside this folder, so it is never part of the repository. Still, before your
first commit run `git status` and check the list has no CSV exports in it.

## Known limits of version 0.1

- Unlocking is by master password only (Windows Hello may come later).
- Logins in pages inside frames fill from the in-page list, but the toolbar
  popup's **Fill** button only fills the main page.
- Unusual login pages (several steps, custom widgets) may not be detected. The
  toolbar popup's Copy password always works.
- There is no sync between computers. Copy `vault.json` if you need the vault
  on another PC.
