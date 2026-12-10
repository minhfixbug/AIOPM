// Content script: runs in every page. It finds login and sign-up forms,
// shows the account list / password generator under the right field, fills
// logins you pick, and notices submitted logins so AIOPM can offer to save them.
// Passwords are only fetched from the vault when you click an account.

import { Account, FailedView, NativeReply, PendingView, ToBackground, ToContent, explainError, generatePassword } from "./shared";

// ---------------------------------------------------------------- messaging
async function send<T = NativeReply>(msg: ToBackground): Promise<T | null> {
  try {
    return (await chrome.runtime.sendMessage(msg)) as T;
  } catch {
    return null; // extension was reloaded or updated: this page needs a refresh
  }
}

// ---------------------------------------------------------------- field detection
const TEXT_TYPES = new Set(["text", "email", "tel", ""]);
const USERNAME_HINT = /user|email|e-mail|login|identifier|account|phone|mobile/i;
const NEW_PW_HINT = /new|confirm|repeat|retype|again|verify|create|register|signup|sign-up/i;
const CURRENT_PW_HINT = /current|old|existing/i;
const SIGNUP_TEXT = /sign\s?up|register|create (an |your )?account|join now|get started/i;

function isVisible(el: HTMLElement): boolean {
  if (!el.isConnected) return false;
  const r = el.getBoundingClientRect();
  if (r.width < 2 || r.height < 2) return false;
  const s = getComputedStyle(el);
  return s.visibility !== "hidden" && s.display !== "none" && s.opacity !== "0";
}

function hints(el: HTMLInputElement): string {
  return [el.name, el.id, el.placeholder, el.getAttribute("aria-label"), el.autocomplete].join(" ");
}

function isTextField(el: HTMLInputElement): boolean {
  return TEXT_TYPES.has(el.type) && !el.disabled && !el.readOnly;
}

/** The form a field belongs to, or a nearby container when the site uses no <form>. */
function containerOf(el: Element): HTMLElement {
  const form = (el as HTMLInputElement).form ?? el.closest("form");
  if (form) return form;
  let node: HTMLElement | null = el.parentElement;
  for (let i = 0; node && i < 6; i++, node = node.parentElement) {
    if (node.querySelectorAll("input").length >= 2) return node;
  }
  return el.parentElement ?? document.body;
}

function inputsIn(container: HTMLElement): HTMLInputElement[] {
  return Array.from(container.querySelectorAll("input"));
}

function passwordFields(container: HTMLElement, visibleOnly = true): HTMLInputElement[] {
  return inputsIn(container).filter(i => i.type === "password" && (!visibleOnly || isVisible(i)));
}

function isSignupContext(container: HTMLElement): boolean {
  if (SIGNUP_TEXT.test(location.pathname)) return true;
  const buttons = container.querySelectorAll("button, input[type=submit], [role=button]");
  for (const b of Array.from(buttons)) {
    const text = (b as HTMLInputElement).value || b.textContent || "";
    if (SIGNUP_TEXT.test(text)) return true;
  }
  const heading = container.querySelector("h1, h2, h3, legend");
  return !!heading && SIGNUP_TEXT.test(heading.textContent ?? "");
}

/** Is this password box asking for a NEW password (sign-up or password change)? */
function isNewPassword(pw: HTMLInputElement, container: HTMLElement): boolean {
  const ac = pw.autocomplete.toLowerCase();
  if (ac.includes("new-password")) return true;
  if (ac.includes("current-password")) return false;
  const h = hints(pw);
  if (CURRENT_PW_HINT.test(h)) return false;
  if (NEW_PW_HINT.test(h)) return true;
  const all = passwordFields(container);
  if (all.length === 3) return all.indexOf(pw) > 0; // current, new, confirm
  if (all.length === 2) return true; // password + confirm
  return isSignupContext(container);
}

/** The username/email box that goes with a form. */
function findUsername(container: HTMLElement, beforeEl?: HTMLElement): HTMLInputElement | null {
  const candidates = inputsIn(container).filter(i => isTextField(i) && isVisible(i));
  const before = beforeEl
    ? candidates.filter(i => i.compareDocumentPosition(beforeEl) & Node.DOCUMENT_POSITION_FOLLOWING)
    : candidates;
  const pool = before.length ? before : candidates;
  return (
    pool.find(i => /username|email/i.test(i.autocomplete)) ??
    pool.find(i => i.type === "email") ??
    pool.filter(i => USERNAME_HINT.test(hints(i))).pop() ??
    pool[pool.length - 1] ??
    null
  );
}

/** A lone username box on the first step of a two-step login (Google, Microsoft, ...). */
function isUsernameOnlyField(el: HTMLInputElement): boolean {
  if (!isTextField(el) || !isVisible(el)) return false;
  if (!(/username|email/i.test(el.autocomplete) || el.type === "email" || USERNAME_HINT.test(hints(el)))) return false;
  if (/search|query|newsletter|subscribe/i.test(hints(el))) return false;
  return passwordFields(containerOf(el), false).length === 0 && !isSignupContext(containerOf(el));
}

// ---------------------------------------------------------------- filling
let filling = false;
const valueSetter = Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value")!.set!;

/** Sets a value in a way that sites built with React/Vue/Angular also notice. */
function setValue(input: HTMLInputElement, value: string) {
  input.focus();
  valueSetter.call(input, value);
  input.dispatchEvent(new Event("input", { bubbles: true }));
  input.dispatchEvent(new Event("change", { bubbles: true }));
}

function fillLogin(container: HTMLElement, username: string, password: string) {
  filling = true;
  try {
    const pws = passwordFields(container).filter(p => !isNewPassword(p, container));
    const user = findUsername(container, pws[0]);
    if (user && username) setValue(user, username);
    for (const pw of pws.length ? pws : passwordFields(container).slice(0, 1)) setValue(pw, password);
    (pws[0] ?? user)?.focus();
  } finally {
    setTimeout(() => (filling = false), 50);
  }
}

// ---------------------------------------------------------------- dropdown UI
const host = document.createElement("aiopm-ui");
const shadow = host.attachShadow({ mode: "closed" });
shadow.innerHTML = `<style>
  :host { all: initial; }
  .panel { position: fixed; z-index: 2147483647; min-width: 240px; max-width: 360px; background: #fff; color: #1d2330;
    border: 1px solid #d5d9e2; border-radius: 8px; box-shadow: 0 6px 24px rgba(0,0,0,.18); font: 13px "Segoe UI", system-ui, sans-serif; overflow: hidden;
    display: flex; flex-direction: column; }
  .list { overflow-y: auto; overscroll-behavior: contain; max-height: 320px; }
  .empty { padding: 8px 12px; color: #6b7385; }
  .item { padding: 8px 12px; cursor: pointer; display: block; }
  .item:hover, .item.active { background: #eaf0fe; }
  .user { font-weight: 600; } .sub { color: #6b7385; font-size: 12px; }
  .mono { font-family: Consolas, monospace; font-size: 13px; word-break: break-all; }
  .foot { padding: 5px 12px; font-size: 11px; color: #6b7385; border-top: 1px solid #eceef3; background: #f8f9fb; }
  .bar { position: fixed; top: 14px; right: 14px; z-index: 2147483647; width: 330px; background: #fff; color: #1d2330; border: 1px solid #d5d9e2;
    border-radius: 10px; box-shadow: 0 8px 30px rgba(0,0,0,.2); padding: 14px; font: 13px "Segoe UI", system-ui, sans-serif; }
  .bar .title { font-weight: 600; margin-bottom: 8px; } .bar .note { color: #6b7385; margin-top: 8px; } .bar .note:empty { display: none; }
  .bar input { width: 100%; box-sizing: border-box; padding: 6px 8px; border: 1px solid #d5d9e2; border-radius: 6px; font: inherit; margin-bottom: 8px; }
  .bar .buttons { display: flex; gap: 6px; flex-wrap: wrap; }
  .bar button { font: inherit; padding: 5px 10px; border-radius: 6px; border: 1px solid #d5d9e2; background: #fff; cursor: pointer; color: #1d2330; }
  .bar button.primary { background: #2f6fed; border-color: #2f6fed; color: #fff; }
  @media (prefers-color-scheme: dark) {
    .panel, .bar { background: #1e222a; color: #e8ebf1; border-color: #333a46; }
    .item:hover, .item.active { background: #2a3550; } .foot { background: #191c23; border-color: #2e3440; }
    .bar input, .bar button { background: #15181e; color: #e8ebf1; border-color: #333a46; }
  }
</style>`;
let hostAttached = false;
function ensureHost() {
  if (!hostAttached || !host.isConnected) {
    document.documentElement.append(host);
    hostAttached = true;
  }
}

function el(tag: string, cls: string, text?: string): HTMLElement {
  const e = document.createElement(tag);
  if (cls) e.className = cls;
  if (text !== undefined) e.textContent = text; // textContent: page data can never become HTML
  return e;
}

let panel: HTMLElement | null = null;
let panelField: HTMLInputElement | null = null;
let panelList: HTMLElement | null = null;
let panelItems: { node: HTMLElement; run: () => void }[] = [];
let activeIndex = -1;
/** Set while the account list is open: re-filters it as the user types. */
let panelFilter: ((query: string) => void) | null = null;

function hidePanel() {
  panel?.remove();
  panel = panelField = panelList = null;
  panelFilter = null;
  panelItems = [];
  activeIndex = -1;
}

function placePanel() {
  if (!panel || !panelField) return;
  const r = panelField.getBoundingClientRect();
  if (r.bottom < 0 || r.top > innerHeight) return hidePanel();
  // Let the list scroll inside whichever side of the field has more room.
  const room = Math.max(innerHeight - r.bottom, r.top) - 50;
  if (panelList) panelList.style.maxHeight = `${Math.max(120, Math.min(320, room))}px`;
  panel.style.left = `${Math.max(4, Math.min(r.left, innerWidth - panel.offsetWidth - 4))}px`;
  const below = r.bottom + 4;
  panel.style.top = below + panel.offsetHeight > innerHeight && r.top > panel.offsetHeight ? `${r.top - panel.offsetHeight - 4}px` : `${below}px`;
  panel.style.minWidth = `${Math.max(240, r.width)}px`;
}

type PanelItem = { node: HTMLElement; run: () => void };

function showPanel(field: HTMLInputElement, items: PanelItem[], footer: string) {
  hidePanel();
  ensureHost();
  panel = el("div", "panel");
  // mousedown + preventDefault keeps focus in the page's field, so clicking
  // or dragging the scrollbar doesn't close the list.
  panel.addEventListener("mousedown", e => { e.preventDefault(); e.stopPropagation(); });
  panelList = el("div", "list");
  panel.append(panelList, el("div", "foot", footer));
  shadow.append(panel);
  panelField = field;
  setPanelItems(items);
}

function setPanelItems(items: PanelItem[]) {
  if (!panelList) return;
  panelList.replaceChildren();
  for (const it of items) {
    it.node.classList.add("item");
    it.node.onclick = () => it.run();
    panelList.append(it.node);
  }
  if (!items.length) panelList.append(el("div", "empty", "No matching accounts"));
  panelList.scrollTop = 0;
  panelItems = items;
  activeIndex = -1;
  placePanel();
}

function setActive(i: number) {
  panelItems.forEach((it, j) => it.node.classList.toggle("active", j === i));
  activeIndex = i;
  panelItems[i]?.node.scrollIntoView({ block: "nearest" });
}

// ---------------------------------------------------------------- account list
let cache: { at: number; reply: NativeReply } | null = null;
async function listAccounts(): Promise<NativeReply | null> {
  if (cache && Date.now() - cache.at < 20_000) return cache.reply;
  const reply = await send({ kind: "list" });
  if (reply?.ok) cache = { at: Date.now(), reply };
  return reply;
}

async function showAccounts(field: HTMLInputElement) {
  const reply = await listAccounts();
  if (!reply || document.activeElement !== field || filling) return;
  if (!reply.ok) {
    if (!["locked", "app_not_running", "host_missing"].includes(reply.error ?? "")) return;
    const node = el("div", "", explainError(reply.error));
    showPanel(field, [{ node, run: () => { send({ kind: "show" }); hidePanel(); } }], "AIOPM");
    return;
  }
  const accounts = (reply.accounts as Account[]) ?? [];
  if (!accounts.length) return;
  const container = containerOf(field);
  const all = accounts.map(a => {
    const node = el("div", "");
    node.append(el("div", "user", a.username || "(no username)"), el("div", "sub", a.name));
    return {
      node,
      run: async () => {
        hidePanel();
        const r = await send({ kind: "fill", id: a.id });
        if (r?.ok) {
          rememberFill(a.id, r.username as string, r.password as string);
          fillLogin(container, r.username as string, r.password as string);
          if (!passwordFields(container).length) send({ kind: "rememberUsername", username: r.username as string });
        }
      },
      match: `${a.username} ${a.name}`.toLowerCase(),
    };
  });
  showPanel(field, all, "AIOPM · click to fill");
  // Typing in the username box narrows the list.
  if (field.type !== "password") {
    panelFilter = q => setPanelItems(all.filter(it => it.match.includes(q.trim().toLowerCase())));
    if (field.value) panelFilter(field.value);
  }
}

// ---------------------------------------------------------------- generator
function showGenerator(field: HTMLInputElement) {
  if (filling) return;
  const container = containerOf(field);
  const password = generatePassword(20);
  const node = el("div", "");
  node.append(el("div", "user", "Use a strong password"), el("div", "mono", password));
  showPanel(field, [{
    node,
    run: () => {
      hidePanel();
      filling = true;
      try {
        for (const pw of passwordFields(container)) if (isNewPassword(pw, container)) setValue(pw, password);
      } finally {
        setTimeout(() => (filling = false), 50);
      }
    },
  }], "AIOPM will offer to save it when you submit");
}

// ---------------------------------------------------------------- watching fields
const watched = new WeakSet<HTMLInputElement>();

function onFocus(e: FocusEvent) {
  const field = e.target as HTMLInputElement;
  if (filling || field === panelField) return;
  if (field.type === "password") {
    const c = containerOf(field);
    if (isNewPassword(field, c)) return showGenerator(field);
    return void showAccounts(field);
  }
  const c = containerOf(field);
  const pws = passwordFields(c);
  if (pws.length) {
    if (pws.every(p => isNewPassword(p, c))) return; // sign-up form: nothing to fill
    if (findUsername(c, pws[0]) === field) void showAccounts(field);
  } else if (isUsernameOnlyField(field)) {
    void showAccounts(field);
  }
}

function onKey(e: KeyboardEvent) {
  const field = e.target as HTMLInputElement;
  if (panel && field === panelField) {
    if (e.key === "ArrowDown" || e.key === "ArrowUp") {
      e.preventDefault();
      const n = panelItems.length;
      setActive(((activeIndex + (e.key === "ArrowDown" ? 1 : -1)) % n + n) % n);
      return;
    }
    if (e.key === "Enter" && activeIndex >= 0) {
      e.preventDefault();
      e.stopPropagation();
      panelItems[activeIndex].run();
      return;
    }
    if (e.key === "Escape") return hidePanel();
  }
  if (e.key === "Enter") capture(containerOf(field));
}

function watch(input: HTMLInputElement) {
  if (watched.has(input)) return;
  watched.add(input);
  input.addEventListener("focus", onFocus);
  input.addEventListener("keydown", onKey, true);
  input.addEventListener("blur", () => setTimeout(() => { if (panelField === input && document.activeElement !== input) hidePanel(); }, 150));
  input.addEventListener("input", () => {
    takeSnapshot(input);
    if (panelField !== input || filling) return;
    if (panelFilter) panelFilter(input.value);
    else if (input.type === "password") hidePanel();
  });
  if (document.activeElement === input) onFocus({ target: input } as unknown as FocusEvent);
}

function scan() {
  for (const input of Array.from(document.querySelectorAll("input"))) {
    if (input.type === "password" || (isTextField(input) && USERNAME_HINT.test(hints(input) + " " + input.type))) watch(input);
    else if (isTextField(input) && passwordFields(containerOf(input), false).length) watch(input);
  }
}

// ---------------------------------------------------------------- capturing submitted logins
type Login = { username: string; password: string };
let lastCapture = { key: "", at: 0 };

/** Reads the username and password currently typed into a form, if any. */
function readLogin(container: HTMLElement): Login | null {
  const pws = passwordFields(container, false).filter(p => p.value);
  if (!pws.length) return null;
  const fresh = pws.filter(p => isNewPassword(p, container));
  const password = (fresh[0] ?? pws[0]).value;
  const username = findUsername(container, pws[0])?.value.trim() ?? "";
  return { username, password };
}

function sendLogin(login: Login) {
  snapshot = null;
  if (filled && login.password === filled.password && Date.now() - filled.at < 10 * 60_000) {
    // You're logging in with a password AIOPM filled: watch whether the site accepts it.
    send({ kind: "attempt", id: filled.id, username: filled.username });
    watchForFailure();
  }
  const key = `${login.username}\n${login.password}`;
  if (key === lastCapture.key && Date.now() - lastCapture.at < 5000) return;
  lastCapture = { key, at: Date.now() };
  send({ kind: "captured", ...login });
}

function capture(container: HTMLElement) {
  const login = readLogin(container);
  if (login) return sendLogin(login);
  // First step of a two-step login: remember the username for the next page.
  const user = inputsIn(container).find(i => isUsernameOnlyField(i) && i.value);
  if (user) send({ kind: "rememberUsername", username: user.value.trim() });
}

// Many sites log in with JavaScript and no real form submit, or use a "button"
// we can't recognise. As a fallback, remember what was typed, and offer to save
// it when the password box disappears or the page is left.
let snapshot: { login: Login; field: HTMLInputElement } | null = null;

function takeSnapshot(field: HTMLInputElement) {
  if (filling) return;
  const container = containerOf(field);
  const login = readLogin(container);
  const pw = passwordFields(container, false).find(p => p.value);
  snapshot = login && pw ? { login, field: pw } : null;
}

function flushSnapshot(force: boolean) {
  if (snapshot && (force || !snapshot.field.isConnected || !isVisible(snapshot.field))) sendLogin(snapshot.login);
}

addEventListener("pagehide", () => flushSnapshot(true));

document.addEventListener("submit", e => capture(e.target as HTMLElement), true);
document.addEventListener("click", e => {
  const target = e.target as Element | null;
  const button = target?.closest?.("button, input[type=submit], input[type=button], input[type=image], [role=button]");
  if (!button || host.contains(button)) return;
  // Ignore "show password" eye buttons and similar.
  const label = `${button.textContent ?? ""} ${button.getAttribute("aria-label") ?? ""} ${button.className}`;
  if (/show|hide|reveal|toggle|visib|eye/i.test(label) && !/sign|log|continue|next|submit/i.test(label)) return;
  const container = containerOf(button);
  if (passwordFields(container, false).some(p => p.value) || inputsIn(container).some(i => isUsernameOnlyField(i) && i.value)) capture(container);
}, true);

// ---------------------------------------------------------------- did an AIOPM login fail?
// We only ask about removing a login when, after you submit a password AIOPM
// filled, the login form is still (or again) on screen AND a new error message
// like "wrong password" is showing. Removing only moves it to AIOPM's Trash.
let filled: { id: string; username: string; password: string; at: number } | null = null;

function rememberFill(id: string, username: string, password: string) {
  filled = { id, username, password, at: Date.now() };
}

const ERROR_TEXT = /incorrect|invalid|wrong|did ?n.t match|does ?n.t match|do not match|not recogni[sz]ed|could ?n.t (find|sign|log)|unable to (sign|log)|(login|sign[- ]?in|authentication) (failed|error)|try again|no account|not found|locked/i;
const ERROR_SELECTOR = [
  "[role=alert]", "[aria-live=assertive]", "[aria-live=polite]", ".error", ".errors", ".alert", ".alert-danger",
  ".invalid-feedback", "[class*=error i]", "[class*=invalid i]", "[id*=error i]", "[data-error]",
].join(",");

/** Visible text of error messages on the page ("" if none). */
function errorText(): string {
  const parts: string[] = [];
  for (const node of Array.from(document.querySelectorAll<HTMLElement>(ERROR_SELECTOR)).slice(0, 80)) {
    if (node instanceof HTMLInputElement || !isVisible(node)) continue;
    const text = (node.innerText || "").trim().slice(0, 300);
    if (text && ERROR_TEXT.test(text) && !parts.includes(text)) parts.push(text);
  }
  return parts.join(" | ");
}

/** A login form (not a sign-up form) is visible. */
function loginFormVisible(): HTMLInputElement | undefined {
  return passwordFields(document.body).find(p => !isNewPassword(p, containerOf(p)));
}

function checkFailure(errorBefore: string) {
  const pw = loginFormVisible();
  if (!pw) return false;
  const text = errorText();
  // A new message, or the same message but the site cleared the password box.
  if (!text || (text === errorBefore && pw.value)) return false;
  send({ kind: "attemptFailed" });
  return true;
}

/** Same-page logins (no navigation): look a few times while the site responds. */
function watchForFailure() {
  const before = errorText();
  let tries = 0;
  const timer = setInterval(() => {
    if (checkFailure(before) || ++tries >= 4) clearInterval(timer);
  }, 1500);
}

// ---------------------------------------------------------------- save / update bar (top frame only)
let bar: HTMLElement | null = null;
function showSaveBar(p: PendingView) {
  if (window !== window.top) return;
  bar?.remove();
  ensureHost();
  bar = el("div", "bar");
  const note = el("div", "note");
  const buttons = el("div", "buttons");
  const button = (text: string, primary: boolean, run: () => void) => {
    const b = el("button", primary ? "primary" : "", text);
    b.addEventListener("click", run);
    buttons.append(b);
  };
  const close = () => { bar?.remove(); bar = null; };
  const act = async (action: "save" | "update" | "notnow" | "never", username?: string) => {
    const r = await send({ kind: "saveAction", action, username });
    if (r?.ok || action === "notnow") {
      if (action === "save" || action === "update") { cache = null; note.textContent = "Saved in AIOPM ✓"; setTimeout(close, 1200); }
      else close();
    } else {
      note.textContent = explainError(r?.error);
      if (r?.error === "locked" || r?.error === "app_not_running") send({ kind: "show" });
    }
  };

  if (p.result === "changed") {
    bar.append(el("div", "title", `Update your ${p.site} password${p.username ? ` for ${p.username}` : ""}?`));
    button("Update", true, () => act("update"));
    button("Not now", false, () => act("notnow"));
  } else {
    bar.append(el("div", "title", `Save your password for ${p.site}?`));
    const user = document.createElement("input");
    user.value = p.username;
    user.placeholder = "Username or email";
    bar.append(user);
    button("Save", true, () => act("save", user.value.trim()));
    button("Not now", false, () => act("notnow"));
    button("Never for this site", false, () => act("never"));
    if (p.result === "locked") note.textContent = "AIOPM is locked. Clicking Save opens it; unlock, then click Save again.";
  }
  bar.append(buttons, note);
  shadow.append(bar);
  setTimeout(() => { if (bar && !bar.matches(":hover")) close(); }, 120_000);
}

function showRemoveBar(f: FailedView) {
  if (window !== window.top) return;
  bar?.remove();
  ensureHost();
  bar = el("div", "bar");
  const note = el("div", "note", "It goes to the Trash in the AIOPM app, so you can restore it later.");
  const buttons = el("div", "buttons");
  const close = () => { bar?.remove(); bar = null; };
  const button = (text: string, primary: boolean, run: () => void) => {
    const b = el("button", primary ? "primary" : "", text);
    b.addEventListener("click", run);
    buttons.append(b);
  };
  bar.append(el("div", "title", `That login didn't work. Remove ${f.username || "this account"} for ${f.site} from AIOPM?`));
  button("Remove", true, async () => {
    const r = await send({ kind: "removeAction", action: "remove" });
    if (!r?.ok) return void (note.textContent = explainError(r?.error));
    cache = null;
    buttons.replaceChildren();
    note.textContent = "Moved to the Trash.";
    button("Undo", false, async () => {
      const u = await send({ kind: "removeAction", action: "undo" });
      note.textContent = u?.ok ? "Restored." : explainError(u?.error);
      buttons.replaceChildren();
      setTimeout(close, 1500);
    });
    setTimeout(close, 10_000);
  });
  button("Keep", false, () => { send({ kind: "removeAction", action: "keep" }); close(); });
  bar.append(buttons, note);
  shadow.append(bar);
}

chrome.runtime.onMessage.addListener((msg: ToContent) => {
  if (msg.kind === "showSave") showSaveBar(msg.pending);
  if (msg.kind === "showRemove") showRemoveBar(msg.failed);
  if (msg.kind === "doFill" && window === window.top) {
    const target = document.querySelector<HTMLInputElement>("input[type=password]") ??
      Array.from(document.querySelectorAll("input")).find(isUsernameOnlyField);
    if (target) {
      rememberFill(msg.id, msg.username, msg.password);
      fillLogin(containerOf(target), msg.username, msg.password);
    }
  }
});

// ---------------------------------------------------------------- start
let scanTimer = 0;
new MutationObserver(() => {
  clearTimeout(scanTimer);
  scanTimer = window.setTimeout(() => { scan(); flushSnapshot(false); }, 300);
}).observe(document.documentElement, { childList: true, subtree: true, attributes: true, attributeFilter: ["type", "style", "class", "hidden"] });
addEventListener("scroll", placePanel, true);
addEventListener("resize", placePanel);
scan();
if (window === window.top) send<PendingView | null>({ kind: "getPending" }).then(p => p && showSaveBar(p));
// After a full page reload, the login page may be back with an error message.
setTimeout(() => { if (!checkFailure("")) setTimeout(() => checkFailure(""), 2500); }, 1500);
