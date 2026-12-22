"use strict";

const STATES = {
  locked: ["lock", "lockedTitle", "lockedBody"],
  no_vault: ["lock", "noVaultTitle", "noVaultBody"],
  not_running: ["alert", "notRunningTitle", "notRunningBody"],
  missing: ["alert", "missingTitle", "missingBody"],
  unsupported: ["globe", "unsupportedTitle", "unsupportedBody"],
  empty: ["search", "emptyTitle", "emptyBody"],
  nothing_found: ["search", "noResultsTitle", "noResultsBody"],
  no_form: ["alert", "noFormTitle", "noFormBody"],
  signup: ["alert", "signupTitle", "signupBody"],
  nothing_saved: ["alert", "nothingSavedTitle", "nothingSavedBody"],
  not_found: ["alert", "notFoundTitle", "notFoundBody"],
  changed: ["alert", "changedTitle", "changedBody"],
  failed: ["alert", "failedTitle", "failedBody"],
};
const COPIED = { username: "copiedUsername", password: "copiedPassword", code: "copiedCode" };
const node = (id) => document.getElementById(id);
const pictures = new Map();
const view = { tab: null, origin: null, site: null, suggested: [], results: [], query: "", active: 0, searches: 0, busy: false };

function setVault(unlocked) {
  const pill = node("vault");
  pill.replaceChildren(unlocked ? element("span", "dot") : icon("lock"), text(unlocked ? "stateUnlocked" : "stateLocked"));
  pill.classList.toggle("open", unlocked);
  pill.hidden = false;
}

function show(state, value) {
  const [glyph, title, body] = STATES[state] ?? STATES.failed;
  node("list").hidden = true;
  node("section").hidden = true;
  node("state-icon").replaceChildren(icon(glyph));
  node("state-title").textContent = text(title, value ?? view.site ?? "");
  node("state-body").textContent = text(body, value ?? view.site ?? "");
  node("state").hidden = false;
  node("search").removeAttribute("aria-activedescendant");
}

function toast(message) {
  const bar = node("toast");
  bar.textContent = message;
  bar.classList.toggle("shown", Boolean(message));
}

function listed() {
  if (!view.query) {
    return view.suggested;
  }
  const fillable = new Set(view.suggested.map((login) => login.id));
  return view.results.map((login) => ({ ...login, fills: fillable.has(login.id) }));
}

function actionButton(name, label, run) {
  const button = element("button", "ghost");
  button.type = "button";
  button.title = label;
  button.setAttribute("aria-label", label);
  button.append(icon(name));
  button.addEventListener("click", (event) => {
    event.stopPropagation();
    run();
  });
  return button;
}

function row(login, index) {
  const option = element("div", "row");
  option.id = `row-${index}`;
  option.setAttribute("role", "option");
  option.setAttribute("aria-selected", String(index === view.active));
  const words = element("span", "text");
  const details = [login.username || text("noUsername")];
  if (!login.fills && login.host) {
    details.push(login.host);
    option.title = text("otherSiteHint", login.host);
  }
  words.append(element("span", "title", login.title || login.host || text("noTitle")), element("span", "subtitle", details.join(" · ")));
  const actions = element("span", "actions");
  if (login.fills) {
    const fill = element("button", "primary", text("fill"));
    fill.type = "button";
    fill.setAttribute("aria-label", text("fillLogin", login.title));
    fill.addEventListener("click", (event) => {
      event.stopPropagation();
      run(login);
    });
    actions.append(fill);
  }
  if (login.username) {
    actions.append(actionButton("person", text("copyUsername"), () => copy(login, "username")));
  }
  if (login.password) {
    actions.append(actionButton("key", text("copyPassword"), () => copy(login, "password")));
  }
  if (login.totp) {
    actions.append(actionButton("clock", text("copyCode"), () => copy(login, "code")));
  }
  option.append(tile(login, pictures), words, actions);
  option.addEventListener("mouseenter", () => select(index));
  option.addEventListener("click", () => run(login));
  return option;
}

function render() {
  const logins = listed();
  view.active = Math.min(view.active, Math.max(logins.length - 1, 0));
  if (!logins.length) {
    if (view.query) {
      return show("nothing_found", view.query);
    }
    return show(view.origin ? "empty" : "unsupported");
  }
  node("state").hidden = true;
  const section = node("section");
  section.textContent = view.query ? text("results") : text("suggestedFor", view.site);
  section.hidden = false;
  const list = node("list");
  list.replaceChildren(...logins.map(row));
  list.hidden = false;
  select(view.active);
}

function select(index) {
  const rows = [...node("list").children];
  if (!rows.length) {
    return;
  }
  view.active = (index + rows.length) % rows.length;
  rows.forEach((option, at) => option.setAttribute("aria-selected", String(at === view.active)));
  rows[view.active].scrollIntoView({ block: "nearest" });
  node("search").setAttribute("aria-activedescendant", rows[view.active].id);
}

function run(login) {
  if (login.fills) {
    fill(login);
  } else if (login.password) {
    copy(login, "password");
  } else if (login.username) {
    copy(login, "username");
  }
}

async function fill(login) {
  if (view.busy) {
    return;
  }
  view.busy = true;
  toast(text("filling", login.title || view.site));
  const outcome = await fillTab(view.tab.id, view.origin, login.id);
  view.busy = false;
  if (outcome === "filled") {
    await extension.runtime.sendMessage({ op: "filled", tabId: view.tab.id, origin: view.origin, login: { id: login.id, totp: login.totp } }).catch(() => {});
    window.close();
    return;
  }
  toast("");
  show(outcome);
}

async function copy(login, field) {
  const reply = await ask({ op: "value", id: login.id, field });
  if (reply.error) {
    toast(text("copyFailed"));
    return;
  }
  try {
    await navigator.clipboard.writeText(reply.ok);
    extension.runtime.sendMessage({ op: "forget", value: reply.ok }).catch(() => {});
    toast(`${text(COPIED[field])} ${text("clearsSoon", String(CLEAR_SECONDS))}`);
  } catch {
    toast(text("copyFailed"));
  }
}

async function search(query) {
  const ticket = ++view.searches;
  view.query = query.trim();
  view.active = 0;
  if (!view.query) {
    view.results = [];
    render();
    return;
  }
  const reply = await ask({ op: "search", query: view.query });
  if (ticket !== view.searches) {
    return;
  }
  if (reply.error) {
    setVault(!["locked", "no_vault"].includes(reply.error));
    show(reply.error);
    return;
  }
  view.results = reply.ok;
  render();
  if (await loadPictures(view.results, pictures)) {
    if (ticket === view.searches) {
      render();
    }
  }
}

function keys(event) {
  const step = { ArrowDown: 1, ArrowUp: -1 }[event.key];
  if (step) {
    event.preventDefault();
    select(view.active + step);
  } else if (event.key === "Enter") {
    event.preventDefault();
    const login = listed()[view.active];
    if (login && !node("list").hidden) {
      run(login);
    }
  } else if (event.key === "Escape" && node("search").value) {
    event.preventDefault();
    node("search").value = "";
    search("");
  }
}

async function start() {
  translate();
  [view.tab] = await extension.tabs.query({ active: true, currentWindow: true });
  view.origin = pageOrigin(view.tab?.url);
  view.site = view.origin ? new URL(view.origin).host : null;
  const reply = view.origin ? await ask({ op: "logins", origin: view.origin }) : await ask({ op: "state" });
  if (reply.error) {
    if (["locked", "no_vault"].includes(reply.error)) {
      setVault(false);
    }
    show(reply.error);
    return;
  }
  setVault(true);
  view.suggested = Array.isArray(reply.ok) ? reply.ok : [];
  const box = node("search-box");
  box.hidden = false;
  const input = node("search");
  input.addEventListener("keydown", keys);
  let timer = 0;
  input.addEventListener("input", () => {
    clearTimeout(timer);
    timer = setTimeout(() => search(input.value), 150);
  });
  input.focus();
  render();
  if (await loadPictures(view.suggested, pictures)) {
    render();
  }
}

start();
