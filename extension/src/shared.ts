// Types and helpers shared by the background worker, content script and popup.

export const HOST_NAME = "com.aiopm.host";

export type Account = { id: string; username: string; name: string };

/** Answers from the desktop app (through the native host). */
export type NativeReply = {
  ok: boolean;
  error?: string; // "locked", "app_not_running", "host_missing", ...
  launched?: boolean;
  [key: string]: unknown;
};

/** A login the user just submitted, waiting for Save / Not now / Never. */
export type PendingSave = {
  url: string;
  site: string;
  username: string;
  result: "new" | "changed" | "locked";
  id?: string;
  at: number;
};

/** What the content script is allowed to see about a pending save (no password). */
export type PendingView = Omit<PendingSave, "url">;

/** Messages sent to the background worker. */
export type ToBackground =
  | { kind: "list" }
  | { kind: "fill"; id: string }
  | { kind: "captured"; username: string; password: string }
  | { kind: "rememberUsername"; username: string }
  | { kind: "getPending" }
  | { kind: "saveAction"; action: "save" | "update" | "notnow" | "never"; username?: string }
  | { kind: "show" }
  | { kind: "status" }
  | { kind: "popupList"; tabId: number }
  | { kind: "popupFill"; tabId: number; id: string; copyOnly?: boolean }
  | { kind: "attempt"; id: string; username: string }
  | { kind: "attemptFailed" }
  | { kind: "removeAction"; action: "remove" | "keep" | "undo" };

/** A login AIOPM filled that seems to have been rejected by the site. */
export type FailedView = { id: string; username: string; site: string };

/** Messages sent to content scripts. */
export type ToContent =
  | { kind: "showSave"; pending: PendingView }
  | { kind: "doFill"; id: string; username: string; password: string }
  | { kind: "showRemove"; failed: FailedView };

const LOWER = "abcdefghijkmnopqrstuvwxyz";
const UPPER = "ABCDEFGHJKLMNPQRSTUVWXYZ";
const DIGITS = "23456789";
const SYMBOLS = "!@#$%^&*-_=+?";

/** Unbiased random index below `max`, using the browser's secure RNG. */
function randomIndex(max: number): number {
  const limit = Math.floor(0x1_0000_0000 / max) * max;
  const buf = new Uint32Array(1);
  do crypto.getRandomValues(buf);
  while (buf[0] >= limit);
  return buf[0] % max;
}

/** A strong password with letters, digits and symbols (look-alike characters left out). */
export function generatePassword(length = 20): string {
  const sets = [LOWER, UPPER, DIGITS, SYMBOLS];
  const all = sets.join("");
  const chars = sets.map(s => s[randomIndex(s.length)]);
  while (chars.length < length) chars.push(all[randomIndex(all.length)]);
  for (let i = chars.length - 1; i > 0; i--) {
    const j = randomIndex(i + 1);
    [chars[i], chars[j]] = [chars[j], chars[i]];
  }
  return chars.join("");
}

/** Friendly text for errors the user can act on. */
export function explainError(error: string | undefined): string {
  switch (error) {
    case "locked": return "AIOPM is locked. Click to open it and unlock.";
    case "app_not_running": return "The AIOPM app is not running. Click to start it.";
    case "host_missing": return "The AIOPM helper is not registered. Run scripts\\register-host.ps1 (see README).";
    default: return `AIOPM error: ${error ?? "unknown"}`;
  }
}
