// Background service worker: the only part of the extension that talks to
// the AIOPM app. Page URLs always come from the browser (sender.url / tab.url),
// never from the page, so a site can only ever get its own logins.

import { FailedView, HOST_NAME, NativeReply, PendingSave, PendingView, ToBackground, ToContent } from "./shared";

async function native(message: object): Promise<NativeReply> {
  try {
    return (await chrome.runtime.sendNativeMessage(HOST_NAME, message)) as NativeReply;
  } catch (e) {
    const text = String((e as Error)?.message ?? e);
    if (/not found|forbidden/i.test(text)) return { ok: false, error: "host_missing" };
    return { ok: false, error: text };
  }
}

/** Rough "same site" check (www.x.com, login.x.com and x.com match). */
function siteOf(url: string | undefined): string {
  try {
    const parts = new URL(url ?? "").hostname.split(".");
    const short = parts.length >= 3 && parts[parts.length - 1].length === 2 && parts[parts.length - 2].length <= 3;
    return parts.slice(short ? -3 : -2).join(".");
  } catch {
    return "";
  }
}

// Pending saves hold a password, so they live only in session storage:
// kept in memory, never written to disk, and not readable by content scripts.
const store = chrome.storage.session;
const pendingKey = (tabId: number) => `pending:${tabId}`;
const userKey = (tabId: number) => `user:${tabId}`;
const attemptKey = (tabId: number) => `attempt:${tabId}`;
type Attempt = { id: string; username: string; url: string; at: number; asked: boolean };

async function getAttempt(tabId: number): Promise<Attempt | undefined> {
  const key = attemptKey(tabId);
  return (await store.get(key))[key] as Attempt | undefined;
}

/** The page says an AIOPM-filled login was rejected: ask once whether to remove it. */
async function onAttemptFailed(tabId: number, url: string): Promise<unknown> {
  const a = await getAttempt(tabId);
  if (!a || a.asked || Date.now() - a.at > 60_000 || siteOf(a.url) !== siteOf(url)) return { ok: false };
  await store.set({ [attemptKey(tabId)]: { ...a, asked: true } });
  const failed: FailedView = { id: a.id, username: a.username, site: siteOf(a.url) };
  const msg: ToContent = { kind: "showRemove", failed };
  chrome.tabs.sendMessage(tabId, msg, { frameId: 0 }).catch(() => {});
  return { ok: true };
}

async function onRemoveAction(tabId: number, action: string): Promise<NativeReply> {
  const a = await getAttempt(tabId);
  if (!a) return { ok: false, error: "nothing_pending" };
  if (action === "remove") return native({ type: "remove", id: a.id, url: a.url });
  if (action === "undo") {
    const r = await native({ type: "restore", id: a.id });
    if (r.ok) await store.remove(attemptKey(tabId));
    return r;
  }
  await store.remove(attemptKey(tabId));
  return { ok: true };
}
type Stored = PendingSave & { password: string };

async function getPending(tabId: number): Promise<Stored | undefined> {
  const key = pendingKey(tabId);
  const p = (await store.get(key))[key] as Stored | undefined;
  if (p && Date.now() - p.at > 3 * 60_000) {
    await store.remove(key);
    return undefined;
  }
  return p;
}

// Checks still talking to the app, per tab. When a login form makes the page
// navigate, the next page may ask for the prompt before the check is done,
// so getPending waits for these first.
const inflight = new Map<number, Promise<void>>();

function view(p: Stored): PendingView {
  return { site: p.site, username: p.username, result: p.result, id: p.id, at: p.at };
}

async function onCaptured(tabId: number, url: string, username: string, password: string) {
  if (!username) {
    // Two-step logins ask for the username on one page and the password on the next.
    const key = userKey(tabId);
    const remembered = (await store.get(key))[key] as { username: string; site: string; at: number } | undefined;
    if (remembered && remembered.site === siteOf(url) && Date.now() - remembered.at < 10 * 60_000) username = remembered.username;
  }
  const r = await native({ type: "check", url, username, password });
  let result: PendingSave["result"];
  if (!r.ok && r.error === "locked") result = "locked";
  else if (r.ok && (r.result === "new" || r.result === "changed")) result = r.result;
  else return; // already saved, "never" site, app not running, ...

  const pending: Stored = {
    url, password, result,
    site: (r.site as string) ?? siteOf(url),
    username: (r.username as string) ?? username,
    id: r.id as string | undefined,
    at: Date.now(),
  };
  await store.set({ [pendingKey(tabId)]: pending });
  const msg: ToContent = { kind: "showSave", pending: view(pending) };
  // The page may be navigating; if so the new page asks for it with getPending.
  chrome.tabs.sendMessage(tabId, msg, { frameId: 0 }).catch(() => {});
}

async function onSaveAction(tabId: number, action: string, username?: string): Promise<NativeReply> {
  const p = await getPending(tabId);
  if (!p) return { ok: false, error: "nothing_pending" };
  let r: NativeReply = { ok: true };
  if (action === "save") r = await native({ type: "save", url: p.url, username: username ?? p.username, password: p.password });
  else if (action === "update") r = await native({ type: "update", id: p.id, url: p.url, password: p.password });
  else if (action === "never") r = await native({ type: "never", url: p.url });
  if (r.ok || action === "notnow") await store.remove(pendingKey(tabId));
  return r;
}

async function handle(msg: ToBackground, sender: chrome.runtime.MessageSender): Promise<unknown> {
  const tabId = sender.tab?.id ?? -1;
  const url = sender.url ?? "";
  switch (msg.kind) {
    case "status":
      return native({ type: "status" });
    case "show":
      return native({ type: "show" });
    case "list":
      return native({ type: "list", url });
    case "fill":
      return native({ type: "fill", id: msg.id, url });
    case "captured":
      if (tabId >= 0) {
        const job = onCaptured(tabId, url, msg.username, msg.password).finally(() => {
          if (inflight.get(tabId) === job) inflight.delete(tabId);
        });
        inflight.set(tabId, job);
        await job;
      }
      return { ok: true };
    case "rememberUsername":
      if (tabId >= 0 && msg.username) await store.set({ [userKey(tabId)]: { username: msg.username, site: siteOf(url), at: Date.now() } });
      return { ok: true };
    case "getPending": {
      if (sender.frameId !== 0 || tabId < 0) return null;
      await inflight.get(tabId)?.catch(() => {});
      const p = await getPending(tabId);
      if (!p) return null;
      // Show it on the same site, or right after a login that redirected
      // elsewhere (for example a login page on another domain).
      return siteOf(p.url) === siteOf(url) || Date.now() - p.at < 30_000 ? view(p) : null;
    }
    case "attempt":
      if (tabId >= 0) await store.set({ [attemptKey(tabId)]: { id: msg.id, username: msg.username, url, at: Date.now(), asked: false } });
      return { ok: true };
    case "attemptFailed":
      return tabId >= 0 ? onAttemptFailed(tabId, url) : { ok: false };
    case "removeAction":
      return onRemoveAction(tabId, msg.action);
    case "saveAction":
      return onSaveAction(tabId, msg.action, msg.username);
    case "popupList": {
      const tab = await chrome.tabs.get(msg.tabId);
      return native({ type: "list", url: tab.url ?? "" });
    }
    case "popupFill": {
      const tab = await chrome.tabs.get(msg.tabId);
      const r = await native({ type: "fill", id: msg.id, url: tab.url ?? "" });
      if (!r.ok || msg.copyOnly) return r;
      const fill: ToContent = { kind: "doFill", id: msg.id, username: r.username as string, password: r.password as string };
      await chrome.tabs.sendMessage(msg.tabId, fill, { frameId: 0 }).catch(() => {});
      return { ok: true };
    }
  }
}

chrome.runtime.onMessage.addListener((msg: ToBackground, sender, sendResponse) => {
  // Only our own extension pages and content scripts can send messages here.
  if (sender.id !== chrome.runtime.id) return false;
  handle(msg, sender).then(sendResponse, e => sendResponse({ ok: false, error: String(e) }));
  return true; // keeps sendResponse alive for the async answer
});

chrome.tabs.onRemoved.addListener(tabId => {
  store.remove([pendingKey(tabId), userKey(tabId), attemptKey(tabId)]);
});
