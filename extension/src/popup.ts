// Toolbar popup: connection status, logins for the current tab, generator.

import { Account, NativeReply, ToBackground, explainError, generatePassword } from "./shared";

const $ = (id: string) => document.getElementById(id)!;
const send = (msg: ToBackground) => chrome.runtime.sendMessage(msg) as Promise<NativeReply>;

async function copy(text: string, button: HTMLElement) {
  await navigator.clipboard.writeText(text);
  const old = button.textContent;
  button.textContent = "Copied";
  setTimeout(() => (button.textContent = old), 1200);
}

async function main() {
  $("open").addEventListener("click", () => send({ kind: "show" }));

  const gen = $("gen");
  const regen = () => (gen.textContent = generatePassword(20));
  regen();
  $("regen").addEventListener("click", regen);
  $("copygen").addEventListener("click", e => copy(gen.textContent ?? "", e.target as HTMLElement));

  const status = await send({ kind: "status" });
  if (!status.ok) return void ($("status").textContent = explainError(status.error));
  if (!status.hasVault) return void ($("status").textContent = "Open the AIOPM app to create your vault.");
  if (status.locked) return void ($("status").textContent = "Locked. Click “Open app” to unlock.");
  $("status").textContent = "Unlocked ✓";

  const [tab] = await chrome.tabs.query({ active: true, currentWindow: true });
  if (!tab?.id || !/^https?:/.test(tab.url ?? "")) return;
  const list = await send({ kind: "popupList", tabId: tab.id });
  const accounts = (list.accounts as Account[] | undefined) ?? [];
  $("accounts-section").hidden = false;
  const box = $("accounts");
  if (!accounts.length) return void (box.textContent = "No saved logins for this site.");
  for (const a of accounts) {
    const row = document.createElement("div");
    row.className = "acct";
    const who = document.createElement("span");
    who.className = "who";
    who.textContent = a.username || a.name;
    who.title = a.name;
    const fill = document.createElement("button");
    fill.className = "primary";
    fill.textContent = "Fill";
    fill.addEventListener("click", async () => { await send({ kind: "popupFill", tabId: tab.id!, id: a.id }); window.close(); });
    const cp = document.createElement("button");
    cp.textContent = "Copy password";
    cp.addEventListener("click", async () => {
      const r = await send({ kind: "popupFill", tabId: tab.id!, id: a.id, copyOnly: true });
      if (r.ok) await copy(r.password as string, cp);
    });
    row.append(who, fill, cp);
    box.append(row);
  }
}

main();
