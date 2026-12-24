"use strict";

if (typeof importScripts === "function") {
  importScripts("page.js", "common.js");
}

const REMEMBER_MILLIS = 5 * 60 * 1000;
const REFILL_MILLIS = 2500;
const MENU = extension.runtime.getURL("menu.html");
const POPUP = extension.runtime.getURL("popup.html");
const LOCKED_ROLES = new Set(["username", "password"]);
const clearing = new Map();

async function session(name, tabId) {
  const key = `${name}:${tabId}`;
  return (await extension.storage.session.get(key))[key] ?? null;
}

async function keep(name, tabId, value) {
  const key = `${name}:${tabId}`;
  if (value === null) {
    await extension.storage.session.remove(key);
  } else {
    await extension.storage.session.set({ [key]: value });
  }
}

function fromPage(sender) {
  return sender.id === extension.runtime.id && sender.tab && sender.frameId === 0 && pageOrigin(sender.url) !== null;
}

function fromMenu(sender) {
  if (sender.id !== extension.runtime.id || !sender.tab || typeof sender.url !== "string") {
    return false;
  }
  const url = new URL(sender.url);
  return url.protocol === new URL(MENU).protocol && url.pathname === "/menu.html";
}

function fromPopup(sender) {
  return sender.id === extension.runtime.id && !sender.tab && sender.url === POPUP;
}

async function recall(tabId) {
  const memory = await session("remembered", tabId);
  if (!memory || Date.now() - memory.at > REMEMBER_MILLIS) {
    await keep("remembered", tabId, null);
    return null;
  }
  return memory;
}

async function remember(tabId, origin, login, partial) {
  await keep("remembered", tabId, { origin, id: login.id, totp: Boolean(login.totp), partial, at: Date.now() });
}

function phoneFirst(logins, phone) {
  return phone ? [...logins].sort((left, right) => phoneLike(right.username) - phoneLike(left.username)) : logins;
}

async function inline(form, sender) {
  const tabId = sender.tab.id;
  const origin = pageOrigin(sender.url);
  const memory = await recall(tabId);
  const phoneField = form.fields.some((field) => field.type === "tel" || field.inputmode === "tel");
  const early = phoneField ? await ask({ op: "logins", origin }) : null;
  const phoneLogins = Boolean(early?.ok?.some((login) => phoneLike(login.username)));
  const judged = await ask({ op: "judge", origin, form: { ...form, phone_logins: phoneLogins }, ...(memory ? { previous: memory.origin } : {}) });
  if (judged.error) {
    return { roles: [], retry: true };
  }
  const roles = judged.ok.roles;
  const wantsLogin = roles.some((role) => ["username", "password", "code"].includes(role));
  const wantsCard = secureOrigin(origin) && roles.some((role) => role && (role.startsWith("card_") || role.startsWith("billing_")));
  if (!wantsLogin && !wantsCard) {
    return { roles };
  }
  const logins = wantsLogin ? (early ?? (await ask({ op: "logins", origin }))) : { ok: [] };
  const cards = wantsCard ? await ask({ op: "cards" }) : { ok: [] };
  const failure = logins.error ?? cards.error;
  if (failure === "locked") {
    await keep("page", tabId, { origin, locked: true, logins: [], cards: [], continued: null, partial: false });
    const offered = (role) => LOCKED_ROLES.has(role) || (wantsCard && Boolean(role?.startsWith("card_")));
    return { roles: roles.map((role) => (offered(role) ? role : null)), locked: true, retry: true };
  }
  if (failure) {
    await keep("page", tabId, null);
    return { roles: [], retry: true };
  }
  const continued = memory && judged.ok.continues ? logins.ok.find((login) => login.id === memory.id) : undefined;
  await keep("page", tabId, { origin, logins: phoneFirst(logins.ok, phoneLogins), phone: phoneLogins, cards: cards.ok, continued: continued?.id ?? null, partial: Boolean(memory?.partial) });
  const coding = Boolean(judged.ok.sure_code && continued?.totp && !memory.coded);
  if (coding) {
    await keep("remembered", tabId, { ...memory, coded: true });
    autoCode(tabId, origin, continued).catch(() => {});
  }
  return {
    coding,
    roles: roles.map((role) => (role && (role.startsWith("card_") || role.startsWith("billing_")) && !wantsCard ? null : role)),
    logins: logins.ok.length,
    codes: logins.ok.some((login) => login.totp),
    cards: cards.ok.length,
    continued: continued ? { totp: continued.totp } : null,
  };
}

async function autoCode(tabId, origin, login) {
  const page = await settledPage(tabId, origin);
  if (!page) {
    return;
  }
  const reply = await ask(fillRequest(origin, login, page, null, false));
  const values = reply.ok?.values ?? [];
  const indexes = values.map((value) => value.index);
  if (!values.length || (await inPage(tabId, "untouched", origin, page.signature, indexes)) !== true) {
    return;
  }
  if ((await inPage(tabId, "fill", origin, page.signature, values)) !== true) {
    return;
  }
  ask({ op: "used", id: login.id });
  extension.tabs.sendMessage(tabId, { op: "code-filled", title: login.title || new URL(origin).host, username: login.username ?? "" }, { frameId: 0 }).catch(() => {});
}

async function visible(tabId, token) {
  try {
    return (await extension.tabs.sendMessage(tabId, { op: "check", token }, { frameId: 0 })) === true;
  } catch {
    return false;
  }
}

async function close(tabId, filled = false) {
  await keep("menu", tabId, null);
  extension.tabs.sendMessage(tabId, { op: "close", filled }, { frameId: 0 }).catch(() => {});
}

async function choose(message, sender) {
  const tabId = sender.tab.id;
  const menu = await session("menu", tabId);
  const page = await session("page", tabId);
  if (!menu || menu.token !== message.token || !page) {
    return { error: "changed" };
  }
  if (!(await visible(tabId, menu.token))) {
    return { error: "hidden" };
  }
  const tab = await extension.tabs.get(tabId);
  if (pageOrigin(tab.url) !== page.origin) {
    await close(tabId);
    return { error: "changed" };
  }
  const card = menu.kind === "card";
  const chosen = (card ? page.cards : page.logins).find((found) => found.id === message.id);
  if (!chosen) {
    return { error: "not_found" };
  }
  const outcome = await fillTab(tabId, page.origin, chosen, { anchor: menu.anchor, card });
  if (outcome === "filled" || outcome === "partly") {
    ask({ op: "used", id: chosen.id });
    if (card) {
      refillOnce(tabId, page.origin, chosen).catch(() => {});
    } else {
      await remember(tabId, page.origin, chosen, outcome === "partly");
    }
    await close(tabId, true);
    return { ok: true };
  }
  if (outcome === "locked") {
    await keep("page", tabId, { ...page, locked: true });
  }
  return { error: outcome };
}

async function refillOnce(tabId, origin, card) {
  await new Promise((done) => setTimeout(done, REFILL_MILLIS));
  const tab = await extension.tabs.get(tabId);
  if (pageOrigin(tab.url) !== origin || (await inPage(tabId, "wiped", origin)) !== true) {
    return;
  }
  await fillTab(tabId, origin, card, { card: true });
}

async function forget(value) {
  const due = Date.now() + CLEAR_SECONDS * 1000;
  clearing.set(value, due);
  await new Promise((done) => setTimeout(done, CLEAR_SECONDS * 1000));
  if (clearing.get(value) !== due) {
    return;
  }
  clearing.delete(value);
  if (extension.offscreen) {
    if (!(await extension.offscreen.hasDocument())) {
      await extension.offscreen.createDocument({ url: "offscreen.html", reasons: ["CLIPBOARD"], justification: "Clear a copied password from the clipboard" }).catch(() => {});
    }
    await extension.runtime.sendMessage({ op: "clear", value });
    if (!clearing.size) {
      await extension.offscreen.closeDocument().catch(() => {});
    }
    return;
  }
  if ((await navigator.clipboard.readText()) === value) {
    await navigator.clipboard.writeText("");
  }
}

async function menuOpened(message, sender) {
  if (!fromPage(sender) || typeof message.token !== "string" || !(await session("page", sender.tab.id))) {
    return null;
  }
  await keep("menu", sender.tab.id, {
    token: message.token,
    anchor: Number.isInteger(message.anchor) ? message.anchor : null,
    kind: message.kind === "card" ? "card" : "login",
    role: typeof message.role === "string" ? message.role : null,
  });
  return { ok: true };
}

async function menuItems(message, sender) {
  if (!fromMenu(sender)) {
    return null;
  }
  const menu = await session("menu", sender.tab.id);
  let page = await session("page", sender.tab.id);
  if (!menu || menu.token !== message.token || !page) {
    return null;
  }
  const reply = menu.kind === "card" ? await ask({ op: "cards" }) : await ask({ op: "logins", origin: page.origin });
  if (reply.error === "locked") {
    await keep("page", sender.tab.id, { ...page, locked: true });
    return { locked: true, site: new URL(page.origin).host };
  }
  if (reply.error) {
    await keep("page", sender.tab.id, null);
    return { error: reply.error };
  }
  page = menu.kind === "card" ? { ...page, locked: false, cards: reply.ok } : { ...page, locked: false, logins: phoneFirst(reply.ok, page.phone) };
  await keep("page", sender.tab.id, page);
  return { kind: menu.kind, role: menu.role, site: new URL(page.origin).host, logins: page.logins, cards: page.cards, continued: page.continued, partial: page.partial };
}

async function menuUnlock(message, sender) {
  const menu = fromMenu(sender) ? await session("menu", sender.tab.id) : null;
  if (!menu || menu.token !== message.token) {
    return null;
  }
  return ask({ op: "unlock" });
}

async function menuSize(message, sender) {
  const menu = fromMenu(sender) ? await session("menu", sender.tab.id) : null;
  if (menu && menu.token === message.token && Number.isFinite(message.height)) {
    extension.tabs.sendMessage(sender.tab.id, { op: "size", token: menu.token, height: message.height }, { frameId: 0 }).catch(() => {});
  }
  return null;
}

async function menuHighlight(message, sender) {
  const menu = fromMenu(sender) ? await session("menu", sender.tab.id) : null;
  if (menu && menu.token === message.token) {
    extension.tabs.sendMessage(sender.tab.id, { op: "highlight", token: menu.token }, { frameId: 0 }).catch(() => {});
  }
  return null;
}

async function menuClose(message, sender) {
  const menu = fromMenu(sender) ? await session("menu", sender.tab.id) : null;
  if (menu && menu.token === message.token) {
    await close(sender.tab.id);
  }
  return null;
}

extension.runtime.onMessage.addListener((message, sender, reply) => {
  const handle = () => {
    switch (message?.op) {
      case "inline":
        return fromPage(sender) ? inline(message.form, sender) : null;
      case "menu":
        return menuOpened(message, sender);
      case "menu-items":
        return menuItems(message, sender);
      case "menu-choose":
        return fromMenu(sender) ? choose(message, sender) : null;
      case "menu-unlock":
        return menuUnlock(message, sender);
      case "menu-size":
        return menuSize(message, sender);
      case "menu-highlight":
        return menuHighlight(message, sender);
      case "menu-close":
        return menuClose(message, sender);
      case "menu-icons":
        return fromMenu(sender) && Array.isArray(message.hosts) ? ask({ op: "icons", hosts: message.hosts.slice(0, 50) }) : null;
      case "page-close":
        return fromPage(sender) ? keep("menu", sender.tab.id, null).then(() => null) : null;
      case "filled":
        if (fromPopup(sender) && Number.isInteger(message.tabId) && message.login) {
          ask({ op: "used", id: message.login.id });
          return remember(message.tabId, message.origin, message.login, Boolean(message.partial)).then(() => null);
        }
        return null;
      case "forget":
        if ((fromPopup(sender) || fromMenu(sender)) && typeof message.value === "string") {
          forget(message.value).catch(() => {});
          return { ok: true };
        }
        return null;
      default:
        return null;
    }
  };
  const result = handle();
  if (result instanceof Promise) {
    result.then(reply, () => reply(null));
    return true;
  }
  reply(result);
  return false;
});

extension.tabs.onRemoved.addListener((tabId) => {
  for (const name of ["page", "remembered", "menu"]) {
    keep(name, tabId, null).catch(() => {});
  }
});
