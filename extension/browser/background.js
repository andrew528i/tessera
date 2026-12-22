"use strict";

if (typeof importScripts === "function") {
  importScripts("page.js", "common.js");
}

const REMEMBER_MILLIS = 5 * 60 * 1000;
const pages = new Map();
const remembered = new Map();
const menus = new Map();
const MENU = extension.runtime.getURL("menu.html");
const POPUP = extension.runtime.getURL("popup.html");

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

function recall(tabId) {
  const memory = remembered.get(tabId);
  if (!memory || Date.now() - memory.at > REMEMBER_MILLIS) {
    remembered.delete(tabId);
    return null;
  }
  return memory;
}

function remember(tabId, origin, login) {
  remembered.set(tabId, { origin, id: login.id, totp: Boolean(login.totp), at: Date.now() });
}

async function inline(form, sender) {
  const origin = pageOrigin(sender.url);
  const memory = recall(sender.tab.id);
  const judged = await ask({ op: "judge", origin, form, ...(memory ? { previous: memory.origin } : {}) });
  if (judged.error) {
    return { roles: [], retry: true };
  }
  const roles = judged.ok.roles;
  const wantsLogin = roles.some((role) => ["username", "password", "code"].includes(role));
  const wantsCard = roles.some((role) => role && (role.startsWith("card_") || role.startsWith("billing_")));
  const logins = wantsLogin ? await ask({ op: "logins", origin }) : { ok: [] };
  const cards = wantsCard ? await ask({ op: "cards" }) : { ok: [] };
  if (logins.error || cards.error) {
    pages.delete(sender.tab.id);
    return { roles: [], retry: true };
  }
  const continued = memory && judged.ok.continues ? logins.ok.find((login) => login.id === memory.id) : undefined;
  pages.set(sender.tab.id, { origin, logins: logins.ok, cards: cards.ok, continued: continued?.id ?? null });
  return {
    roles,
    logins: logins.ok.length,
    codes: logins.ok.some((login) => login.totp),
    cards: cards.ok.length,
    continued: continued ? { totp: continued.totp } : null,
  };
}

async function visible(tabId, token) {
  try {
    return (await extension.tabs.sendMessage(tabId, { op: "check", token }, { frameId: 0 })) === true;
  } catch {
    return false;
  }
}

function close(tabId) {
  menus.delete(tabId);
  extension.tabs.sendMessage(tabId, { op: "close" }, { frameId: 0 }).catch(() => {});
}

async function choose(message, sender) {
  const tabId = sender.tab.id;
  const menu = menus.get(tabId);
  const page = pages.get(tabId);
  if (!menu || menu.token !== message.token || !page) {
    return { error: "changed" };
  }
  if (!(await visible(tabId, menu.token))) {
    return { error: "hidden" };
  }
  const tab = await extension.tabs.get(tabId);
  if (pageOrigin(tab.url) !== page.origin) {
    close(tabId);
    return { error: "changed" };
  }
  const card = menu.kind === "card";
  const outcome = await fillTab(tabId, page.origin, message.id, { anchor: menu.anchor, card });
  if (outcome === "filled") {
    const login = page.logins.find((found) => found.id === message.id);
    if (login) {
      remember(tabId, page.origin, login);
    }
    close(tabId);
    return { ok: true };
  }
  return { error: outcome };
}

async function forget(value) {
  await new Promise((done) => setTimeout(done, CLEAR_SECONDS * 1000));
  if (extension.offscreen) {
    if (!(await extension.offscreen.hasDocument())) {
      await extension.offscreen.createDocument({ url: "offscreen.html", reasons: ["CLIPBOARD"], justification: "Clear a copied password from the clipboard" });
    }
    await extension.runtime.sendMessage({ op: "clear", value });
    await extension.offscreen.closeDocument();
    return;
  }
  if ((await navigator.clipboard.readText()) === value) {
    await navigator.clipboard.writeText("");
  }
}

extension.runtime.onMessage.addListener((message, sender, reply) => {
  const handle = () => {
    switch (message?.op) {
      case "inline":
        return fromPage(sender) ? inline(message.form, sender) : null;
      case "menu":
        if (!fromPage(sender) || !pages.has(sender.tab.id) || typeof message.token !== "string") {
          return null;
        }
        menus.set(sender.tab.id, { token: message.token, anchor: Number.isInteger(message.anchor) ? message.anchor : null, kind: message.kind === "card" ? "card" : "login", role: message.role });
        return { ok: true };
      case "menu-items": {
        const menu = fromMenu(sender) ? menus.get(sender.tab.id) : null;
        const page = pages.get(sender.tab?.id);
        if (!menu || menu.token !== message.token || !page) {
          return null;
        }
        return { kind: menu.kind, role: menu.role, site: new URL(page.origin).host, logins: page.logins, cards: page.cards, continued: page.continued };
      }
      case "menu-choose":
        return fromMenu(sender) ? choose(message, sender) : null;
      case "menu-close":
        if (fromMenu(sender) && menus.get(sender.tab.id)?.token === message.token) {
          close(sender.tab.id);
        }
        return null;
      case "page-close":
        if (fromPage(sender)) {
          menus.delete(sender.tab.id);
        }
        return null;
      case "filled":
        if (fromPopup(sender) && Number.isInteger(message.tabId) && message.login) {
          remember(message.tabId, message.origin, message.login);
        }
        return null;
      case "forget":
        if ((fromPopup(sender) || fromMenu(sender)) && typeof message.value === "string") {
          forget(message.value).catch(() => {});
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
  pages.delete(tabId);
  remembered.delete(tabId);
  menus.delete(tabId);
});
