// AIOPM vault window. Plain TypeScript, no framework.
// All data comes from the Rust side through invoke(); the vault is never
// stored in this window beyond what is on screen.

import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";

// ---------- types (match the Rust side) ----------
type Status = { hasVault: boolean; unlocked: boolean; autoLockMinutes: number; vaultPath: string; minMasterLen: number };
type Summary = { id: string; name: string; url: string; site: string; username: string; updated: number; needsReview: boolean };
type Entry = {
  id: string; name: string; url: string; site: string; username: string; password: string; notes: string;
  created: number; updated: number; last_used: number | null;
  password_history: { password: string; changed: number }[]; needs_review: boolean;
};
type EntryInput = { name: string; url: string; username: string; password: string; notes: string };
type ImportReport = { rows: number; added: number; duplicates: number; conflicts: number; skipped: number };
type TrashItem = { id: string; name: string; username: string; site: string; deleted: number; reason: string };
type GenOptions = { length: number; lowercase: boolean; uppercase: boolean; digits: boolean; symbols: boolean; avoid_ambiguous: boolean };

// ---------- tiny DOM helper (never uses innerHTML, so saved data can't inject HTML) ----------
type Attrs = Record<string, string | boolean | ((e: any) => void)>;
function h<K extends keyof HTMLElementTagNameMap>(tag: K, attrs: Attrs = {}, ...kids: (Node | string | null | false)[]): HTMLElementTagNameMap[K] {
  const el = document.createElement(tag);
  for (const [k, v] of Object.entries(attrs)) {
    if (typeof v === "function") el.addEventListener(k.replace(/^on/, ""), v as EventListener);
    else if (typeof v === "boolean") { if (v) el.setAttribute(k, ""); }
    else if (k === "value") (el as HTMLInputElement).value = v;
    else el.setAttribute(k, v);
  }
  for (const kid of kids) if (kid !== null && kid !== false) el.append(kid);
  return el;
}

const app = document.getElementById("app")!;
let status: Status;
let entries: Summary[] = [];
let selectedId: string | null = null;
let search = "";

function errText(e: unknown): string {
  return typeof e === "string" ? e : e instanceof Error ? e.message : JSON.stringify(e);
}

function toast(msg: string) {
  const t = h("div", { class: "toast" }, msg);
  document.body.append(t);
  setTimeout(() => t.remove(), 2200);
}

/** Copies text and clears the clipboard again after 30 seconds. */
async function copy(text: string, what: string) {
  await navigator.clipboard.writeText(text);
  toast(`${what} copied. The clipboard is cleared in 30 seconds.`);
  setTimeout(() => navigator.clipboard.writeText("").catch(() => {}), 30_000);
}

function fmtDate(secs: number | null): string {
  return secs ? new Date(secs * 1000).toLocaleString() : "never";
}

// ---------- screens ----------
async function render() {
  status = await invoke<Status>("app_status");
  if (!status.hasVault) return renderCreate();
  if (!status.unlocked) return renderUnlock();
  await loadEntries();
  renderMain();
}

function renderCreate() {
  const pw = h("input", { type: "password", autocomplete: "new-password" });
  const pw2 = h("input", { type: "password", autocomplete: "new-password" });
  const err = h("div", { class: "error" });
  const btn = h("button", { class: "primary", type: "submit" }, "Create vault");
  const form = h("form", {
    onsubmit: async (e: Event) => {
      e.preventDefault();
      err.textContent = "";
      if (pw.value.length < status.minMasterLen) return void (err.textContent = `Use at least ${status.minMasterLen} characters. A short sentence works well.`);
      if (pw.value !== pw2.value) return void (err.textContent = "The two passwords don't match.");
      btn.disabled = true; btn.textContent = "Creating…";
      try { await invoke("create_vault", { master: pw.value }); await render(); }
      catch (x) { err.textContent = errText(x); btn.disabled = false; btn.textContent = "Create vault"; }
    },
  },
    h("h1", {}, "Welcome to AIOPM"),
    h("p", { class: "muted" }, "Choose a master password. It encrypts all your logins and is never stored anywhere. If you forget it, your vault cannot be recovered."),
    h("label", {}, "Master password"), pw,
    h("label", {}, "Type it again"), pw2,
    err, btn,
  );
  app.replaceChildren(h("div", { class: "center" }, h("div", { class: "card" }, form)));
  pw.focus();
}

function renderUnlock() {
  const pw = h("input", { type: "password", autocomplete: "current-password" });
  const err = h("div", { class: "error" });
  const btn = h("button", { class: "primary", type: "submit" }, "Unlock");
  const form = h("form", {
    onsubmit: async (e: Event) => {
      e.preventDefault();
      btn.disabled = true; btn.textContent = "Unlocking…"; err.textContent = "";
      try { await invoke("unlock", { master: pw.value }); pw.value = ""; await render(); }
      catch (x) { err.textContent = errText(x); btn.disabled = false; btn.textContent = "Unlock"; pw.select(); }
    },
  },
    h("h1", {}, "AIOPM is locked"),
    h("p", { class: "muted" }, "Enter your master password to unlock your vault."),
    h("label", {}, "Master password"), pw, err, btn,
  );
  app.replaceChildren(h("div", { class: "center" }, h("div", { class: "card" }, form)));
  pw.focus();
}

async function loadEntries() {
  entries = await invoke<Summary[]>("list_entries");
}

function renderMain() {
  const searchBox = h("input", { type: "search", placeholder: "Search sites and usernames", value: search });
  searchBox.addEventListener("input", () => { search = searchBox.value; drawList(); });
  const list = h("div", { class: "list" });
  const detail = h("div", { class: "detail" });

  const drawList = () => {
    const q = search.trim().toLowerCase();
    const shown = entries.filter(e => !q || `${e.name} ${e.username} ${e.site} ${e.url}`.toLowerCase().includes(q));
    list.replaceChildren(
      ...(shown.length ? shown.map(e => h("div", {
        class: "item" + (e.id === selectedId ? " selected" : ""),
        onclick: () => { selectedId = e.id; drawList(); drawDetail(); },
      },
        h("div", { class: "name" }, e.name || e.site || "(no name)", e.needsReview ? h("span", { class: "badge" }, "Review") : null),
        h("div", { class: "sub" }, e.username || "(no username)", " · ", e.site || e.url),
      )) : [h("div", { class: "empty" }, entries.length ? "Nothing matches your search." : "Your vault is empty. Add a login or import a CSV from Chrome or Edge.")]),
    );
  };

  const drawDetail = async () => {
    if (!selectedId) return void detail.replaceChildren(h("div", { class: "empty" }, `${entries.length} logins. Pick one to see it.`));
    let e: Entry;
    try { e = await invoke<Entry>("get_entry", { id: selectedId }); }
    catch { selectedId = null; return drawDetail(); }
    const pwSpan = h("code", {}, "••••••••••••");
    let shown = false;
    const field = (label: string, value: Node, ...buttons: Node[]) =>
      h("div", { class: "field" }, h("label", {}, label), h("div", { class: "value" }, value, ...buttons));
    detail.replaceChildren(...([
      h("h2", {}, e.name),
      h("p", { class: "muted" }, `Last changed ${fmtDate(e.updated)} · last filled ${fmtDate(e.last_used)}`),
      e.needs_review ? h("div", { class: "notice" }, "Chrome and Edge had different passwords for this login, so both were kept. Delete the one you no longer use, or edit it to clear this note.") : null,
      field("Username", h("span", {}, e.username || "(none)"), h("button", { onclick: () => copy(e.username, "Username") }, "Copy")),
      field("Password", pwSpan,
        h("button", { onclick: (ev: Event) => { shown = !shown; pwSpan.textContent = shown ? e.password : "••••••••••••"; (ev.target as HTMLButtonElement).textContent = shown ? "Hide" : "Show"; } }, "Show"),
        h("button", { onclick: () => copy(e.password, "Password") }, "Copy")),
      field("Website", h("span", {}, e.url || "(none)")),
      e.notes ? field("Notes", h("span", { style: "white-space: pre-wrap" }, e.notes)) : null,
      e.password_history.length ? h("details", {},
        h("summary", { class: "muted" }, `${e.password_history.length} older password(s)`),
        ...e.password_history.map(p => h("div", { class: "muted" }, `${fmtDate(p.changed)}: `, h("code", {}, p.password))),
      ) : null,
      h("div", { class: "row", style: "margin-top: 18px" },
        h("button", { class: "primary", onclick: () => editDialog(e) }, "Edit"),
        h("button", {
          class: "danger",
          onclick: async () => {
            if (!(await confirmDialog(`Move the login for ${e.username || e.name} to the Trash?`, "Move to Trash"))) return;
            await invoke("delete_entry", { id: e.id });
            selectedId = null; await refresh();
          },
        }, "Delete"),
      ),
    ].filter(Boolean) as Node[]));
  };

  app.replaceChildren(h("div", { class: "app" },
    h("div", { class: "toolbar" },
      h("span", { class: "brand" }, "AIOPM"), searchBox, h("span", { class: "grow" }),
      h("button", { class: "primary", onclick: () => editDialog(null) }, "Add login"),
      h("button", { onclick: importDialog }, "Import CSV"),
      h("button", { onclick: () => generatorDialog() }, "Generator"),
      h("button", { onclick: trashDialog }, "Trash"),
      h("button", { onclick: settingsDialog }, "Settings"),
      h("button", { onclick: async () => { await invoke("lock"); await render(); } }, "Lock"),
    ),
    h("div", { class: "main" }, list, detail),
  ));
  drawList();
  drawDetail();
}

async function refresh() {
  if (!(await invoke<Status>("app_status")).unlocked) return render();
  await loadEntries();
  renderMain();
}

// ---------- dialogs ----------
function dialog(...content: (Node | null)[]): { close: () => void; box: HTMLElement } {
  const box = h("div", { class: "dialog" }, ...content);
  const back = h("div", { class: "backdrop" }, box);
  back.addEventListener("mousedown", e => { if (e.target === back) back.remove(); });
  document.body.append(back);
  return { close: () => back.remove(), box };
}

function confirmDialog(text: string, yes = "Delete"): Promise<boolean> {
  return new Promise(resolve => {
    const d = dialog(h("h3", {}, text), h("div", { class: "actions" },
      h("button", { onclick: () => { d.close(); resolve(false); } }, "Cancel"),
      h("button", { class: "primary", onclick: () => { d.close(); resolve(true); } }, yes),
    ));
  });
}

function editDialog(e: Entry | null) {
  const name = h("input", { value: e?.name ?? "" });
  const url = h("input", { value: e?.url ?? "", placeholder: "https://example.com" });
  const username = h("input", { value: e?.username ?? "" });
  const password = h("input", { type: "password", value: e?.password ?? "" });
  const notes = h("textarea", { rows: "3" });
  notes.value = e?.notes ?? "";
  const err = h("div", { class: "error" });
  const d = dialog(
    h("h3", {}, e ? "Edit login" : "Add login"),
    h("label", {}, "Website"), url,
    h("label", {}, "Name (optional)"), name,
    h("label", {}, "Username or email"), username,
    h("label", {}, "Password"),
    h("div", { class: "row" }, password,
      h("button", { onclick: () => { password.type = password.type === "password" ? "text" : "password"; } }, "Show"),
      h("button", { onclick: async () => { password.value = await invoke<string>("generate_password"); password.type = "text"; } }, "Generate")),
    h("label", {}, "Notes"), notes,
    err,
    h("div", { class: "actions" },
      h("button", { onclick: () => d.close() }, "Cancel"),
      h("button", {
        class: "primary",
        onclick: async () => {
          const input: EntryInput = { name: name.value, url: url.value, username: username.value, password: password.value, notes: notes.value };
          try {
            const saved = e ? await invoke<Entry>("update_entry", { id: e.id, input }) : await invoke<Entry>("add_entry", { input });
            selectedId = saved.id; d.close(); await refresh();
          } catch (x) { err.textContent = errText(x); }
        },
      }, "Save"),
    ),
  );
  url.focus();
}

function importDialog() {
  const file = h("input", { type: "file", accept: ".csv,text/csv" });
  const out = h("div", {});
  const err = h("div", { class: "error" });
  const go = h("button", {
    class: "primary",
    onclick: async () => {
      err.textContent = ""; out.replaceChildren();
      const f = file.files?.[0];
      if (!f) return void (err.textContent = "Choose a CSV file first.");
      try {
        const r = await invoke<ImportReport>("import_csv", { text: await f.text() });
        out.replaceChildren(
          h("p", {}, `Read ${r.rows} rows: ${r.added} added, ${r.duplicates} duplicates skipped, ${r.conflicts} conflicts kept for review, ${r.skipped} unusable rows skipped.`),
          h("p", { class: "notice" }, "Delete the CSV file now (and empty the Recycle Bin). It holds your passwords in plain text."),
        );
        // Redraw the list behind the dialog right away, and stop a second click
        // from re-importing the same file (which would only report duplicates).
        await refresh();
        file.value = "";
      } catch (x) { err.textContent = errText(x); }
    },
  }, "Import");
  const d = dialog(
    h("h3", {}, "Import from Chrome or Edge"),
    h("p", { class: "muted" }, "In Chrome open chrome://password-manager/settings, or in Edge open edge://wallet/passwords, and choose Export passwords. Then pick that file here. You can import both: logins that are already in the vault are skipped."),
    file, err, out,
    h("div", { class: "actions" }, h("button", { onclick: async () => { d.close(); await refresh(); } }, "Close"), go),
  );
}

function trashDialog() {
  const box = h("div", {});
  const draw = async () => {
    const items = await invoke<TrashItem[]>("list_trash");
    box.replaceChildren(...(items.length ? items.map(t => h("div", { class: "row", style: "margin: 8px 0" },
      h("div", { class: "grow" },
        h("div", {}, h("strong", {}, t.username || "(no username)"), " · ", t.site || t.name),
        h("div", { class: "muted" }, `Removed ${fmtDate(t.deleted)}${t.reason ? ` (${t.reason})` : ""}`)),
      h("button", { onclick: async () => { await invoke("restore_entry", { id: t.id }); toast("Restored"); draw(); await loadEntries(); } }, "Restore"),
      h("button", {
        class: "danger",
        onclick: async () => {
          if (!(await confirmDialog(`Delete ${t.username || t.name} forever? This can't be undone.`, "Delete forever"))) return;
          await invoke("purge_entry", { id: t.id }); draw();
        },
      }, "Delete forever"),
    )) : [h("div", { class: "muted" }, "The Trash is empty.")]));
  };
  draw();
  const d = dialog(
    h("h3", {}, "Trash"),
    h("p", { class: "muted" }, "Removed logins stay here for 30 days, then they are deleted for good."),
    box,
    h("div", { class: "actions" }, h("button", { onclick: async () => { d.close(); await refresh(); } }, "Close")),
  );
}

function generatorDialog() {
  const opts: GenOptions = { length: 20, lowercase: true, uppercase: true, digits: true, symbols: true, avoid_ambiguous: false };
  const out = h("div", { class: "genout" });
  const lenLabel = h("span", {}, "20");
  const regen = async () => { out.textContent = await invoke<string>("generate_password", { options: opts }); };
  const len = h("input", { type: "range", min: "8", max: "64", value: "20" });
  len.addEventListener("input", () => { opts.length = +len.value; lenLabel.textContent = len.value; regen(); });
  const check = (key: keyof GenOptions, text: string) => {
    const box = h("input", { type: "checkbox" });
    box.checked = opts[key] as boolean;
    box.addEventListener("change", () => { (opts as any)[key] = box.checked; regen(); });
    return h("label", {}, box, text);
  };
  const d = dialog(
    h("h3", {}, "Password generator"), out,
    h("label", {}, "Length: ", lenLabel), len,
    h("div", { class: "checks" }, check("lowercase", "a-z"), check("uppercase", "A-Z"), check("digits", "0-9"), check("symbols", "Symbols !@#…"), check("avoid_ambiguous", "Avoid look-alikes (l, 1, O, 0)")),
    h("div", { class: "actions" },
      h("button", { onclick: () => d.close() }, "Close"),
      h("button", { onclick: regen }, "New one"),
      h("button", { class: "primary", onclick: () => copy(out.textContent ?? "", "Password") }, "Copy"),
    ),
  );
  regen();
}

async function settingsDialog() {
  const minutes = h("select", {},
    ...[["1", "1 minute"], ["5", "5 minutes"], ["15", "15 minutes"], ["30", "30 minutes"], ["60", "1 hour"], ["240", "4 hours"], ["0", "Never"]]
      .map(([v, t]) => h("option", { value: v }, t)));
  minutes.value = String(status.autoLockMinutes);
  minutes.addEventListener("change", async () => { await invoke("set_auto_lock", { minutes: +minutes.value }); status.autoLockMinutes = +minutes.value; toast("Saved"); });

  const startup = h("input", { type: "checkbox" });
  invoke<boolean>("get_autostart").then(v => (startup.checked = v)).catch(() => (startup.disabled = true));
  startup.addEventListener("change", async () => {
    try { await invoke("set_autostart", { enabled: startup.checked }); toast(startup.checked ? "AIOPM will start with Windows" : "AIOPM won't start with Windows"); }
    catch (x) { toast(errText(x)); startup.checked = !startup.checked; }
  });

  const cur = h("input", { type: "password", autocomplete: "current-password" });
  const nw = h("input", { type: "password", autocomplete: "new-password" });
  const nw2 = h("input", { type: "password", autocomplete: "new-password" });
  const err = h("div", { class: "error" });
  const change = h("button", {
    onclick: async () => {
      err.textContent = "";
      if (nw.value !== nw2.value) return void (err.textContent = "The new passwords don't match.");
      try { await invoke("change_master", { current: cur.value, new: nw.value }); cur.value = nw.value = nw2.value = ""; toast("Master password changed"); }
      catch (x) { err.textContent = errText(x); }
    },
  }, "Change master password");

  const neverList = h("div", {});
  const drawNever = async () => {
    const sites = await invoke<string[]>("list_never_sites");
    neverList.replaceChildren(...(sites.length ? sites.map(s => h("div", { class: "row", style: "margin: 4px 0" },
      h("span", { class: "grow" }, s),
      h("button", { onclick: async () => { await invoke("remove_never_site", { site: s }); drawNever(); } }, "Remove"))) : [h("div", { class: "muted" }, "None")]));
  };
  drawNever();

  const d = dialog(
    h("h3", {}, "Settings"),
    h("div", { class: "checks" }, h("label", {}, startup, "Start AIOPM when Windows starts (it waits, locked, in the tray)")),
    h("label", {}, "Lock automatically after"), minutes,
    h("label", {}, "Sites where AIOPM never offers to save"), neverList,
    h("label", {}, "Current master password"), cur,
    h("label", {}, "New master password"), nw,
    h("label", {}, "New master password again"), nw2,
    err, change,
    h("p", { class: "muted" }, `Vault file: ${status.vaultPath}. Back it up by copying this file; it stays encrypted.`),
    h("div", { class: "actions" }, h("button", { onclick: () => d.close() }, "Close")),
  );
}

// ---------- events ----------
let lastTouch = 0;
for (const ev of ["mousedown", "keydown"]) {
  window.addEventListener(ev, () => {
    if (status?.unlocked && Date.now() - lastTouch > 20_000) { lastTouch = Date.now(); invoke("touch").catch(() => {}); }
  });
}
listen("vault-locked", () => { document.querySelectorAll(".backdrop").forEach(b => b.remove()); render(); });
listen("vault-changed", () => { if (status?.unlocked) refresh(); });

render();
