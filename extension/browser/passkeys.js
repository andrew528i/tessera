"use strict";

const SHEET = extension.runtime.getURL("sheet.html");
const PASSKEY_FALLBACK = new Set(["missing", "not_running", "unpaired", "no_vault", "outdated", "busy", "failed", "invalid"]);
const PASSKEY_REFUSALS = new Set(["not_allowed", "invalid_state", "not_supported", "security", "data"]);

function fromSheet(sender) {
  if (sender.id !== extension.runtime.id || !sender.tab || typeof sender.url !== "string") {
    return false;
  }
  const url = new URL(sender.url);
  return url.protocol === new URL(SHEET).protocol && url.pathname === "/sheet.html";
}

function passkeyUser(request) {
  try {
    const user = JSON.parse(request).user ?? {};
    return String(user.name || user.displayName || "").slice(0, 200);
  } catch {
    return "";
  }
}

async function passkeyDone(tabId, id, values) {
  const pending = await session("passkey", tabId);
  if (pending?.id === id) {
    await keep("passkey", tabId, null);
  }
  await extension.tabs.sendMessage(tabId, { op: "passkey-done", id, ...values }, { frameId: 0 }).catch(() => {});
}

async function passkeyRequest(message, sender) {
  const tabId = sender.tab.id;
  const origin = pageOrigin(sender.url);
  if (message.kind === "available") {
    const state = await ask({ op: "state" });
    return { available: !PASSKEY_FALLBACK.has(state.error) };
  }
  if (typeof message.request !== "string" || typeof message.id !== "string") {
    return { fallback: true };
  }
  const create = message.kind === "create";
  const listed = await ask({ op: "passkeys", origin, request: message.request, create });
  if (PASSKEY_FALLBACK.has(listed.error) || listed.error === "not_supported") {
    return { fallback: true };
  }
  if (PASSKEY_REFUSALS.has(listed.error)) {
    return { error: listed.error };
  }
  const conditional = message.mediation === "conditional";
  if (!create && !listed.error && !listed.ok.passkeys.length && !conditional) {
    return { fallback: true };
  }
  const earlier = await session("passkey", tabId);
  if (earlier) {
    await passkeyDone(tabId, earlier.id, { error: "not_allowed" });
  }
  const token = crypto.randomUUID();
  await keep("passkey", tabId, {
    id: message.id,
    token: conditional ? null : token,
    kind: create ? "create" : "get",
    conditional,
    origin,
    request: message.request,
    rpId: listed.ok?.rp_id ?? null,
    user: create ? passkeyUser(message.request) : "",
    passkeys: listed.ok?.passkeys ?? [],
    locked: listed.error === "locked",
  });
  if (!conditional) {
    return { sheet: token };
  }
  const menu = await session("menu", tabId);
  if (menu?.kind === "login" && listed.ok?.passkeys.length) {
    extension.runtime.sendMessage({ op: "menu-refresh", token: menu.token }).catch(() => {});
  }
  return { waiting: true };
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
    const listed = await ask({ op: "passkeys", origin: pending.origin, request: pending.request, create: pending.kind === "create" });
    if (listed.error === "locked") {
      return { kind: pending.kind, locked: true, site: new URL(pending.origin).hostname };
    }
    if (listed.error || (pending.kind === "get" && !listed.ok.passkeys.length)) {
      await passkeyDone(sender.tab.id, pending.id, PASSKEY_REFUSALS.has(listed.error) ? { error: listed.error } : { fallback: true });
      return null;
    }
    pending = { ...pending, locked: false, rpId: listed.ok.rp_id, passkeys: listed.ok.passkeys };
    await keep("passkey", sender.tab.id, pending);
  }
  return { kind: pending.kind, site: pending.rpId, user: pending.user, passkeys: pending.passkeys };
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
  if (pageOrigin(tab.url) !== pending.origin) {
    await passkeyDone(tabId, pending.id, { error: "not_allowed" });
    return { error: "changed" };
  }
  if (pending.kind === "create") {
    const created = await ask({ op: "passkey_create", origin: pending.origin, request: pending.request });
    if (created.error) {
      return passkeyFailed(tabId, pending, created.error);
    }
    await passkeyDone(tabId, pending.id, { credential: created.ok.credential, keep: true });
    return { saved: created.ok.saved, title: created.ok.title };
  }
  if (!pending.passkeys.some((passkey) => passkey.id === message.id)) {
    return { error: "not_found" };
  }
  const signed = await ask({ op: "passkey_sign", origin: pending.origin, id: message.id, request: pending.request });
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

async function passkeyAbort(message, sender) {
  const pending = await session("passkey", sender.tab.id);
  if (pending?.id === message.id) {
    await keep("passkey", sender.tab.id, null);
  }
  return null;
}

function passkeyMessage(message, sender) {
  switch (message?.op) {
    case "passkey-request":
      return fromPage(sender) ? passkeyRequest(message, sender) : null;
    case "passkey-abort":
      return fromPage(sender) ? passkeyAbort(message, sender) : null;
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
    const listed = await ask({ op: "passkeys", origin, request: pending.request, create: false });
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
  const marked = logins.map((login) => (held.has(login.id) ? { ...login, passkey: true } : login));
  const missing = pending.passkeys
    .filter((passkey) => !logins.some((login) => login.id === passkey.id))
    .map((passkey) => ({ id: passkey.id, title: passkey.title, username: passkey.user_name || null, host: pending.rpId, passkey: true }));
  return [...marked.filter((login) => login.passkey), ...missing, ...marked.filter((login) => !login.passkey)];
}

async function menuPasskey(tabId, origin, id) {
  const pending = await conditionalPasskeys(tabId, origin);
  if (!pending?.passkeys.some((passkey) => passkey.id === id)) {
    return null;
  }
  const signed = await ask({ op: "passkey_sign", origin, id, request: pending.request });
  if (signed.error) {
    return { error: PASSKEY_REFUSALS.has(signed.error) ? "failed" : signed.error };
  }
  await passkeyDone(tabId, pending.id, { credential: signed.ok });
  return { ok: true };
}
