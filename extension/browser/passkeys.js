"use strict";

const SHEET = extension.runtime.getURL("sheet.html");
const PASSKEY_FALLBACK = new Set(["missing", "not_running", "unpaired", "no_vault", "outdated", "busy", "failed", "invalid"]);
const PASSKEY_REFUSALS = new Set(["not_allowed", "invalid_state", "not_supported", "security", "data"]);
const PASSKEY_RELATED_BYTES = 64 * 1024;
const PASSKEY_RELATED_MILLIS = 3000;
const PASSKEY_RELATED_ORIGINS = typeof globalThis.browser?.runtime?.getBrowserInfo !== "function";
const PASSKEY_HOST = /^(?=.{1,253}$)(?:[a-z0-9](?:[a-z0-9-]{0,61}[a-z0-9])?\.)+[a-z][a-z0-9-]{0,61}[a-z0-9]$/;
const PASSKEY_PRIVATE_NAMES = new Set(["local", "localhost", "localdomain", "internal", "intranet", "private", "corp", "home", "lan", "arpa", "test", "example", "invalid", "onion", "alt"]);

function passkeyRelatedHost(rpId) {
  return typeof rpId === "string" && PASSKEY_HOST.test(rpId) && !PASSKEY_PRIVATE_NAMES.has(rpId.slice(rpId.lastIndexOf(".") + 1));
}

function fromSheet(sender) {
  if (sender.id !== extension.runtime.id || !sender.tab || typeof sender.url !== "string") {
    return false;
  }
  const url = new URL(sender.url);
  return url.protocol === new URL(SHEET).protocol && url.pathname === "/sheet.html";
}

function fromFrame(sender) {
  return sender.id === extension.runtime.id && sender.tab && Number.isInteger(sender.frameId) && pageOrigin(sender.url) !== null && pageOrigin(sender.tab.url) !== null;
}

function passkeyUser(request) {
  try {
    const user = JSON.parse(request).user ?? {};
    return String(user.name || user.displayName || "").slice(0, 200);
  } catch {
    return "";
  }
}

function passkeyDay(millis, withTime) {
  const language = extension.i18n.getUILanguage();
  const when = new Date(millis);
  const time = when.toLocaleTimeString(language, { hour: "2-digit", minute: "2-digit" });
  if (!withTime) {
    return when.toLocaleDateString(language, { day: "numeric", month: "short", year: "numeric" });
  }
  if (when.toDateString() === new Date().toDateString()) {
    return `${new Intl.RelativeTimeFormat(language, { numeric: "auto" }).format(0, "day")}, ${time}`;
  }
  return `${when.toLocaleDateString(language, { day: "numeric", month: "short" })}, ${time}`;
}

function passkeyKey(passkey) {
  return passkey.credential ? `${passkey.id}:${passkey.credential}` : passkey.id;
}

function passkeyLabelled(passkeys) {
  const account = (passkey) => (passkey.user_name || "").toLowerCase();
  const sameDay = (left, right) => new Date(left.added).toDateString() === new Date(right.added).toDateString();
  const groups = new Map();
  for (const passkey of passkeys) {
    groups.set(account(passkey), [...(groups.get(account(passkey)) ?? []), passkey]);
  }
  return [...groups.values()].flatMap((group) => {
    const signIn = group.filter((passkey) => passkey.discoverable !== false);
    return group.map((passkey) => {
      const key = passkeyKey(passkey);
      const label = (passkey.label || "").trim();
      const twins = signIn.filter((other) => passkeyKey(other) !== key);
      let note = "";
      if (passkey.discoverable === false) {
        note = text("passkeySecondStep");
      } else if (twins.length && passkey.added && !label) {
        note = text(passkey.updated ? "passkeyUpdatedOn" : "passkeyAddedOn", passkeyDay(passkey.added, twins.some((other) => sameDay(other, passkey))));
      }
      return { ...passkey, key, hint: [label, note].filter(Boolean).join(" · ") };
    });
  });
}

function passkeyChosen(pending, key) {
  const chosen = pending.passkeys.find((passkey) => passkeyKey(passkey) === key);
  return chosen ? { id: chosen.id, ...(chosen.credential ? { credential: chosen.credential } : {}) } : null;
}

async function passkeyRelated(pending) {
  let options;
  try {
    options = JSON.parse(pending.request);
  } catch {
    return null;
  }
  const rpId = pending.kind === "create" ? options?.rp?.id : options?.rpId;
  if (!passkeyRelatedHost(rpId) || !pending.origin.startsWith("https://")) {
    return null;
  }
  const stop = new AbortController();
  const timer = setTimeout(() => stop.abort(), PASSKEY_RELATED_MILLIS);
  try {
    const response = await fetch(`https://${rpId}/.well-known/webauthn`, { credentials: "omit", redirect: "error", referrerPolicy: "no-referrer", cache: "no-store", mode: "cors", signal: stop.signal });
    const type = (response.headers.get("content-type") ?? "").split(";")[0].trim().toLowerCase();
    if (!response.ok || type !== "application/json" || Number(response.headers.get("content-length") ?? 0) > PASSKEY_RELATED_BYTES) {
      return null;
    }
    const body = await response.text();
    return body.length <= PASSKEY_RELATED_BYTES ? body : null;
  } catch {
    return null;
  } finally {
    clearTimeout(timer);
  }
}

async function passkeyAsk(op, pending, extra = {}) {
  const asked = (related) => ask({ op, origin: pending.origin, request: pending.request, ...(pending.topOrigin ? { top_origin: pending.topOrigin } : {}), ...(related ? { related } : {}), ...extra });
  const answer = await asked(pending.related);
  if (answer.error !== "security" || pending.related !== undefined || !PASSKEY_RELATED_ORIGINS) {
    return answer;
  }
  pending.related = await passkeyRelated(pending);
  return pending.related ? asked(pending.related) : answer;
}

async function passkeyDone(tabId, id, values) {
  const pending = await session("passkey", tabId);
  const frameId = pending?.id === id ? pending.frameId : 0;
  if (pending?.id === id) {
    await keep("passkey", tabId, null);
  }
  await extension.tabs.sendMessage(tabId, { op: "passkey-done", id, ...values }, { frameId }).catch(() => {});
  if (frameId !== 0) {
    await extension.tabs.sendMessage(tabId, { op: "passkey-done", id, keep: values.keep, sheetOnly: true }, { frameId: 0 }).catch(() => {});
  }
}

async function passkeyRequest(message, sender) {
  const tabId = sender.tab.id;
  const origin = pageOrigin(sender.url);
  const top = pageOrigin(sender.tab.url);
  if (message.kind === "available") {
    const state = await ask({ op: "state" });
    return { available: !PASSKEY_FALLBACK.has(state.error) };
  }
  if (typeof message.request !== "string" || typeof message.id !== "string") {
    return { fallback: true };
  }
  const create = message.kind === "create";
  const conditional = message.mediation === "conditional";
  const cross = sender.frameId !== 0 && (message.crossOrigin !== false || origin !== top);
  if (cross && (message.allowed !== true || message.activated !== true || conditional)) {
    return { fallback: true };
  }
  const earlier = await session("passkey", tabId);
  if (cross && earlier) {
    return { error: "not_allowed" };
  }
  const topOrigin = cross ? top : null;
  const asking = { origin, request: message.request, topOrigin, kind: create ? "create" : "get" };
  const listed = await passkeyAsk("passkeys", asking, { create });
  if (PASSKEY_FALLBACK.has(listed.error) || listed.error === "not_supported") {
    return { fallback: true };
  }
  if (PASSKEY_REFUSALS.has(listed.error)) {
    return { error: listed.error };
  }
  if (!create && !listed.error && !listed.ok.passkeys.length && !conditional) {
    return { fallback: true };
  }
  if (earlier) {
    await passkeyDone(tabId, earlier.id, { error: "not_allowed" });
  }
  const token = conditional ? null : crypto.randomUUID();
  await keep("passkey", tabId, {
    id: message.id,
    token,
    frameId: sender.frameId,
    kind: create ? "create" : "get",
    conditional,
    origin,
    top,
    topOrigin,
    request: message.request,
    related: asking.related,
    rpId: listed.ok?.rp_id ?? null,
    user: create ? passkeyUser(message.request) : "",
    secondStep: Boolean(listed.ok?.second_step),
    passkeys: listed.ok?.passkeys ?? [],
    locked: listed.error === "locked",
  });
  if (conditional) {
    return { waiting: true };
  }
  const opened = await extension.tabs.sendMessage(tabId, { op: "passkey-open", token, id: message.id }, { frameId: 0 }).then(() => true, () => false);
  if (!opened) {
    await keep("passkey", tabId, null);
    return { fallback: true };
  }
  return { pending: true };
}

async function sheetRecord(message, sender) {
  if (!fromSheet(sender)) {
    return null;
  }
  const pending = await session("passkey", sender.tab.id);
  return pending && pending.token && pending.token === message.token ? pending : null;
}

async function passkeyItems(message, sender) {
  let pending = await sheetRecord(message, sender);
  if (!pending) {
    return null;
  }
  if (pending.locked) {
    const listed = await passkeyAsk("passkeys", pending, { create: pending.kind === "create" });
    if (listed.error === "locked") {
      return { kind: pending.kind, locked: true, site: new URL(pending.origin).hostname };
    }
    if (listed.error || (pending.kind === "get" && !listed.ok.passkeys.length)) {
      await passkeyDone(sender.tab.id, pending.id, PASSKEY_REFUSALS.has(listed.error) ? { error: listed.error } : { fallback: true });
      return null;
    }
    pending = { ...pending, locked: false, rpId: listed.ok.rp_id, secondStep: Boolean(listed.ok.second_step), passkeys: listed.ok.passkeys };
    await keep("passkey", sender.tab.id, pending);
  }
  return {
    kind: pending.kind,
    site: pending.rpId,
    user: pending.user,
    secondStep: pending.secondStep,
    frame: pending.topOrigin ? new URL(pending.origin).host : null,
    asking: pending.related ? new URL(pending.origin).host : null,
    page: new URL(pending.top).host,
    passkeys: passkeyLabelled(pending.passkeys),
  };
}

async function passkeyChoose(message, sender) {
  const pending = await sheetRecord(message, sender);
  if (!pending || pending.locked) {
    return { error: "changed" };
  }
  const tabId = sender.tab.id;
  const shown = await extension.tabs.sendMessage(tabId, { op: "passkey-check", token: pending.token }, { frameId: 0 }).catch(() => false);
  if (shown !== true) {
    return { error: "hidden" };
  }
  const tab = await extension.tabs.get(tabId);
  if (pageOrigin(tab.url) !== pending.top) {
    await passkeyDone(tabId, pending.id, { error: "not_allowed" });
    return { error: "changed" };
  }
  if (pending.kind === "create") {
    const created = await passkeyAsk("passkey_create", pending);
    if (created.error) {
      return passkeyFailed(tabId, pending, created.error);
    }
    await passkeyDone(tabId, pending.id, { credential: created.ok.credential, keep: true });
    return { saved: created.ok.saved, title: created.ok.title };
  }
  const chosen = passkeyChosen(pending, message.id);
  if (!chosen) {
    return { error: "not_found" };
  }
  const signed = await passkeyAsk("passkey_sign", pending, chosen);
  if (signed.error) {
    return passkeyFailed(tabId, pending, signed.error);
  }
  await passkeyDone(tabId, pending.id, { credential: signed.ok });
  return { ok: true };
}

async function passkeyFailed(tabId, pending, error) {
  if (error === "locked") {
    await keep("passkey", tabId, { ...pending, locked: true });
    return { error };
  }
  await passkeyDone(tabId, pending.id, { error: PASSKEY_REFUSALS.has(error) ? error : "not_allowed", keep: true });
  return { error };
}

async function passkeyLeave(message, sender, values) {
  const pending = await sheetRecord(message, sender);
  if (pending) {
    await passkeyDone(sender.tab.id, pending.id, values);
  }
  return null;
}

async function passkeyUnlock(message, sender) {
  return (await sheetRecord(message, sender)) ? ask({ op: "unlock" }) : null;
}

async function passkeyRelay(message, sender, op) {
  if (fromSheet(sender) && typeof message.token === "string") {
    extension.tabs.sendMessage(sender.tab.id, { op, token: message.token, height: message.height }, { frameId: 0 }).catch(() => {});
  }
  return null;
}

async function passkeyDrop(tabId, frameId, id) {
  const pending = await session("passkey", tabId);
  if (pending && pending.frameId === frameId && (id === null || pending.id === id)) {
    await keep("passkey", tabId, null);
    if (pending.token) {
      await extension.tabs.sendMessage(tabId, { op: "passkey-done", id: pending.id, sheetOnly: true }, { frameId: 0 }).catch(() => {});
    }
  }
  return null;
}

function passkeyMessage(message, sender) {
  switch (message?.op) {
    case "passkey-request":
      return fromFrame(sender) ? passkeyRequest(message, sender) : null;
    case "passkey-reset":
      return fromFrame(sender) ? (sender.frameId === 0 ? keep("passkey", sender.tab.id, null).then(() => null) : passkeyDrop(sender.tab.id, sender.frameId, null)) : null;
    case "passkey-abort":
      return fromFrame(sender) && typeof message.id === "string" ? passkeyDrop(sender.tab.id, sender.frameId, message.id) : null;
    case "passkey-items":
      return passkeyItems(message, sender);
    case "passkey-choose":
      return passkeyChoose(message, sender);
    case "passkey-fallback":
      return passkeyLeave(message, sender, { fallback: true });
    case "passkey-cancel":
      return passkeyLeave(message, sender, { error: "not_allowed" });
    case "passkey-unlock":
      return passkeyUnlock(message, sender);
    case "passkey-size":
      return passkeyRelay(message, sender, "passkey-size");
    case "passkey-close":
      return passkeyRelay(message, sender, "passkey-close");
    default:
      return null;
  }
}

async function conditionalPasskeys(tabId, origin) {
  let pending = await session("passkey", tabId);
  if (!pending?.conditional || pending.origin !== origin) {
    return null;
  }
  if (pending.locked) {
    const listed = await passkeyAsk("passkeys", pending, { create: false });
    if (listed.error) {
      return null;
    }
    pending = { ...pending, locked: false, rpId: listed.ok.rp_id, passkeys: listed.ok.passkeys };
    await keep("passkey", tabId, pending);
  }
  return pending;
}

async function menuPasskeys(tabId, origin, logins) {
  const pending = await conditionalPasskeys(tabId, origin);
  if (!pending?.passkeys.length) {
    return logins;
  }
  const held = new Set(pending.passkeys.map((passkey) => passkey.id));
  const account = (passkey, fallback) => [passkey.user_name || fallback, passkey.hint].filter(Boolean).join(" · ") || null;
  const keys = passkeyLabelled(pending.passkeys).map((passkey) => {
    const login = logins.find((found) => found.id === passkey.id);
    const named = account(passkey, login?.username ?? null);
    const username = pending.related ? [text("passkeyRelatedMenu", pending.rpId), named].filter(Boolean).join(" · ") : named;
    return { ...(login ?? { host: pending.rpId }), id: passkey.key, title: passkey.title, username, passkey: true };
  });
  return [...keys, ...logins.filter((login) => !held.has(login.id))];
}

async function menuPasskey(tabId, origin, id) {
  const pending = await conditionalPasskeys(tabId, origin);
  const chosen = pending ? passkeyChosen(pending, id) : null;
  if (!chosen) {
    return null;
  }
  const signed = await passkeyAsk("passkey_sign", pending, chosen);
  if (signed.error) {
    return { error: PASSKEY_REFUSALS.has(signed.error) ? "failed" : signed.error };
  }
  await passkeyDone(tabId, pending.id, { credential: signed.ok });
  return { ok: true };
}
