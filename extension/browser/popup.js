"use strict";

const HOST = "dev.panzer.tessera";
const extension = globalThis.browser ?? globalThis.chrome;
const text = (name, ...values) => extension.i18n.getMessage(name, values);
const element = (id) => document.getElementById(id);

const STATES = {
  locked: ["lockedTitle", "lockedBody"],
  no_vault: ["noVaultTitle", "noVaultBody"],
  not_running: ["notRunningTitle", "notRunningBody"],
  missing: ["missingTitle", "missingBody"],
  unsupported: ["unsupportedTitle", "unsupportedBody"],
  empty: ["emptyTitle", "emptyBody"],
  no_form: ["noFormTitle", "noFormBody"],
  signup: ["signupTitle", "signupBody"],
  nothing_saved: ["nothingSavedTitle", "nothingSavedBody"],
  not_found: ["notFoundTitle", "notFoundBody"],
  changed: ["changedTitle", "changedBody"],
  failed: ["failedTitle", "failedBody"],
};

function pageOrigin(url) {
  try {
    const parsed = new URL(url);
    return parsed.protocol === "https:" || parsed.protocol === "http:" ? parsed.origin : null;
  } catch {
    return null;
  }
}

function show(state, site) {
  const [title, body] = STATES[state] ?? STATES.failed;
  element("logins").hidden = true;
  element("status").textContent = "";
  element("state-title").textContent = text(title, site);
  element("state-body").textContent = text(body, site);
  element("state").hidden = false;
}

async function ask(message) {
  try {
    return await extension.runtime.sendNativeMessage(HOST, message);
  } catch {
    return { error: "missing" };
  }
}

async function inPage(tab, ...args) {
  try {
    const [frame] = await extension.scripting.executeScript({ target: { tabId: tab.id }, func: tesseraPage, args });
    return frame?.result;
  } catch {
    return undefined;
  }
}

function render(tab, origin, site, logins) {
  const list = element("logins");
  list.replaceChildren(
    ...logins.map((login) => {
      const button = document.createElement("button");
      button.className = "login";
      const tile = document.createElement("span");
      tile.className = "tile";
      tile.setAttribute("aria-hidden", "true");
      tile.textContent = (login.title.trim()[0] ?? "?").toUpperCase();
      const words = document.createElement("span");
      words.className = "text";
      const title = document.createElement("span");
      title.className = "title";
      title.textContent = login.title || site;
      const username = document.createElement("span");
      username.className = "username";
      username.textContent = login.username || text("noUsername");
      words.append(title, username);
      button.append(tile, words);
      button.addEventListener("click", () => fill(tab, origin, site, login));
      const item = document.createElement("li");
      item.append(button);
      return item;
    }),
  );
  list.hidden = false;
  list.addEventListener("keydown", (event) => {
    const buttons = [...list.querySelectorAll("button")];
    const step = { ArrowDown: 1, ArrowUp: -1 }[event.key];
    if (!step) {
      return;
    }
    event.preventDefault();
    const at = buttons.indexOf(document.activeElement);
    buttons[(at + step + buttons.length) % buttons.length].focus();
  });
  list.querySelector("button").focus();
}

async function fill(tab, origin, site, login) {
  for (const button of element("logins").querySelectorAll("button")) {
    button.disabled = true;
  }
  element("status").textContent = text("filling", login.title || site);
  const page = await inPage(tab, "describe");
  if (!page || page.origin !== origin) {
    return show("changed", site);
  }
  const reply = await ask({ op: "fill", origin, id: login.id, form: page.form });
  if (reply?.error) {
    return show(reply.error, site);
  }
  if (!reply?.ok?.values?.length) {
    return show(reply?.ok?.reason ?? "failed", site);
  }
  const filled = await inPage(tab, "fill", origin, page.signature, reply.ok.values);
  if (filled !== true) {
    return show("changed", site);
  }
  window.close();
}

async function start() {
  for (const node of document.querySelectorAll("[data-text]")) {
    node.textContent = text(node.dataset.text);
  }
  document.documentElement.lang = extension.i18n.getUILanguage();
  const [tab] = await extension.tabs.query({ active: true, currentWindow: true });
  const origin = pageOrigin(tab?.url);
  if (!origin) {
    return show("unsupported");
  }
  const site = new URL(origin).host;
  element("site").textContent = site;
  element("status").textContent = text("loading");
  const reply = await ask({ op: "logins", origin });
  if (reply?.error) {
    return show(reply.error, site);
  }
  if (!Array.isArray(reply?.ok)) {
    return show("failed", site);
  }
  element("status").textContent = "";
  if (!reply.ok.length) {
    return show("empty", site);
  }
  render(tab, origin, site, reply.ok);
}

start();
