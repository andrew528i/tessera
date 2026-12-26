"use strict";

const COPY_KEYS = { username: "Ctrl+Alt+U", password: "Ctrl+C", code: "Ctrl+Alt+C" };
const EDIT_KEY = "Ctrl+E";
const FIELD_NAMES = { title: "fieldTitle", username: "fieldUsername", password: "fieldPassword", website: "fieldWebsite" };
const COPIED = { username: "copiedUsername", password: "copiedPassword", code: "copiedCode" };
const LOCKED = new Set(["locked", "no_vault"]);
const UNLOCK_POLL_MILLIS = 1500;
const node = (id) => document.getElementById(id);
const pictures = new Map();
const view = { tab: null, origin: null, site: null, suggested: [], results: [], paying: [], cards: null, query: "", active: 0, searches: 0, searching: null, busy: false, ready: false, watching: false, waiting: false, timer: 0 };

function setVault(state) {
  const pill = node("vault");
  if (state === "unlocked" || state === "locked") {
    const unlocked = state === "unlocked";
    pill.replaceChildren(unlocked ? element("span", "dot") : icon("lock"), text(unlocked ? "stateUnlocked" : "stateLocked"));
    pill.classList.toggle("open", unlocked);
    pill.hidden = false;
  } else {
    pill.hidden = true;
  }
}

function vaultOf(error) {
  if (!error) {
    return "unlocked";
  }
  return LOCKED.has(error) ? "locked" : "unknown";
}

function show(state, value) {
  node("list").hidden = true;
  node("section").hidden = true;
  node("search").setAttribute("aria-expanded", "false");
  node("search").removeAttribute("aria-activedescendant");
  showState(state, value ?? view.site ?? "");
}

function failed(error) {
  setVault(vaultOf(error));
  if (error === "unpaired") {
    pair();
    return;
  }
  if (LOCKED.has(error) || ["not_running", "missing", "outdated"].includes(error)) {
    node("search-box").hidden = true;
  }
  show(error);
  if (error === "locked") {
    offerUnlock(node("state"), () => ask({ op: "unlock" })).focus();
    if (!view.waiting) {
      view.waiting = true;
      setTimeout(waitForUnlock, UNLOCK_POLL_MILLIS);
    }
  }
}

async function waitForUnlock() {
  const reply = await ask({ op: "state" });
  if (reply.error === "locked") {
    setTimeout(waitForUnlock, UNLOCK_POLL_MILLIS);
    return;
  }
  view.waiting = false;
  if (reply.error) {
    failed(reply.error);
  } else {
    start();
  }
}

function toast(message) {
  const bar = node("toast");
  bar.textContent = message;
  bar.classList.toggle("shown", Boolean(message));
}

function listed() {
  if (!view.query) {
    return [...view.paying, ...view.suggested];
  }
  const fillable = new Set(view.suggested.map((login) => login.id));
  const query = view.query.toLowerCase();
  const cards = (view.cards ?? []).filter((card) => [card.title, card.holder, card.last].some((value) => value?.toLowerCase().includes(query)));
  return [...view.results.map((login) => ({ ...login, fills: fillable.has(login.id) })), ...cards];
}

function actionButton(name, label, shortcut, run) {
  const button = element("button", "ghost");
  button.type = "button";
  button.title = shortcut ? `${label} (${shortcut})` : label;
  button.setAttribute("aria-label", label);
  if (shortcut) {
    button.setAttribute("aria-keyshortcuts", shortcut.replaceAll("Ctrl", "Control"));
  }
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
  if (login.card) {
    const actions = element("span", "actions");
    actions.append(...CARD_VALUES.map(([field, glyph, label]) => actionButton(glyph, text(label), field === "number" ? COPY_KEYS.password : null, () => copy(login, field))));
    option.append(cardTile(), cardWords(login), actions);
    option.addEventListener("mouseenter", () => select(index));
    option.addEventListener("click", () => {
      select(index);
      run(login);
    });
    return option;
  }
  const words = element("span", "text");
  const details = [login.username || text("noUsername")];
  if (!login.fills && login.host) {
    details.push(login.host);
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
    actions.append(actionButton("person", text("copyUsername"), COPY_KEYS.username, () => copy(login, "username")));
  }
  if (login.password) {
    actions.append(actionButton("key", text("copyPassword"), COPY_KEYS.password, () => copy(login, "password")));
  }
  if (login.totp) {
    actions.append(actionButton("clock", text("copyCode"), COPY_KEYS.code, () => copy(login, "code")));
  }
  actions.append(actionButton("pencil", text("editLogin", login.title || login.host || ""), EDIT_KEY, () => openEditor(login)));
  option.append(tile(login, pictures), words, actions);
  option.addEventListener("mouseenter", () => select(index));
  option.addEventListener("click", () => {
    select(index);
    run(login);
  });
  return option;
}

function render() {
  const logins = listed();
  view.active = Math.min(view.active, Math.max(logins.length - 1, 0));
  if (!logins.length) {
    if (view.query) {
      show("nothing_found", view.query);
      return;
    }
    show(view.origin ? "empty" : "unsupported");
    return;
  }
  node("state").hidden = true;
  const section = node("section");
  const suggested = [view.paying.length ? text("yourCards") : "", view.suggested.length ? text("suggestedFor", view.site) : ""].filter(Boolean).join(" · ");
  section.textContent = view.query ? text("results") : suggested;
  section.hidden = false;
  const list = node("list");
  list.replaceChildren(...logins.map(row));
  list.hidden = false;
  node("search").setAttribute("aria-expanded", "true");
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
  if (login.card) {
    copy(login, "number");
  } else if (login.fills) {
    fill(login);
  } else if (login.host) {
    toast(text("otherSiteToast", login.host));
  }
}

async function fill(login) {
  if (view.busy) {
    return;
  }
  view.busy = true;
  toast(text("filling", login.title || view.site));
  const outcome = await fillTab(view.tab.id, view.origin, login);
  view.busy = false;
  if (outcome === "filled" || outcome === "partly") {
    await extension.runtime.sendMessage({ op: "filled", tabId: view.tab.id, origin: view.origin, login: { id: login.id, username: login.username, totp: login.totp }, partial: outcome === "partly" }).catch(() => {});
    window.close();
    return;
  }
  toast("");
  failed(outcome);
}

async function copy(login, field) {
  const reply = await ask({ op: login.card ? "card_value" : "value", id: login.id, field });
  const copied = login.card ? CARD_VALUES.find(([name]) => name === field)[3] : COPIED[field];
  if (reply.error) {
    if (reply.error === "not_found") {
      toast(text("copyFailed"));
    } else {
      failed(reply.error);
    }
    return;
  }
  try {
    await navigator.clipboard.writeText(reply.ok);
    ask({ op: "used", id: login.id });
    const cleared = await extension.runtime.sendMessage({ op: "forget", value: reply.ok }).catch(() => null);
    toast(cleared?.ok ? `${text(copied)} ${text("clearsSoon", String(CLEAR_SECONDS))}` : text(copied));
  } catch {
    toast(text("copyFailed"));
  }
}

async function loadCards() {
  if (!view.cards) {
    const copies = (await ask({ op: "card_value", id: "0".repeat(32), field: "number" })).error !== "invalid";
    view.cards = copies ? ((await ask({ op: "cards" })).ok ?? []).map((card) => ({ ...card, card: true })) : [];
  }
  return view.cards;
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
  const [reply] = await Promise.all([ask({ op: "search", query: view.query }), loadCards()]);
  if (ticket !== view.searches) {
    return;
  }
  if (reply.error) {
    failed(reply.error);
    return;
  }
  view.results = reply.ok;
  render();
  if ((await loadPictures(view.results, pictures)) && ticket === view.searches) {
    render();
  }
}

async function keys(event) {
  const step = { ArrowDown: 1, ArrowUp: -1 }[event.key];
  const input = node("search");
  if (step) {
    event.preventDefault();
    select(view.active + step);
  } else if (event.key === "Enter") {
    event.preventDefault();
    if (input.value.trim() !== view.query || view.searching) {
      clearTimeout(view.timer);
      view.searching = search(input.value);
      await view.searching;
      view.searching = null;
      view.active = 0;
    }
    const login = listed()[view.active];
    if (login && !node("list").hidden) {
      run(login);
    }
  } else if ((event.ctrlKey || event.metaKey) && !event.shiftKey && (event.code === "KeyC" || (event.code === "KeyU" && event.altKey)) && input.selectionStart === input.selectionEnd) {
    const login = listed()[view.active];
    if (login?.card) {
      if (!event.altKey && !node("list").hidden) {
        event.preventDefault();
        copy(login, "number");
      }
      return;
    }
    const field = event.code === "KeyU" ? "username" : event.altKey ? "code" : "password";
    const present = { username: login?.username, password: login?.password, code: login?.totp }[field];
    if (login && present && !node("list").hidden) {
      event.preventDefault();
      copy(login, field);
    }
  } else if ((event.ctrlKey || event.metaKey) && !event.shiftKey && !event.altKey && event.code === "KeyE") {
    const login = listed()[view.active];
    event.preventDefault();
    if (login && !login.card && !node("list").hidden) {
      openEditor(login);
    }
  } else if (event.key === "Escape" && input.value) {
    event.preventDefault();
    input.value = "";
    search("");
  }
}

async function pair() {
  node("search-box").hidden = true;
  node("list").hidden = true;
  node("section").hidden = true;
  const reply = await ask({ op: "pair", name: await browserName() });
  if (reply.error) {
    failed(reply.error === "unpaired" ? "failed" : reply.error);
    return;
  }
  if (reply.ok.paired) {
    start();
    return;
  }
  showPairing(reply.ok.code);
  setTimeout(pair, 2000);
}

async function watch() {
  const reply = await ask({ op: "state" });
  if (view.editing) {
    if (reply.error || node("edit-problem").textContent === text("lockedTitle")) {
      problem(reply.error ? text(reply.error === "locked" ? "lockedTitle" : "editFailed") : "");
    }
    setTimeout(watch, 3000);
    return;
  }
  if (reply.error && reply.error !== "unpaired") {
    view.watching = false;
    failed(reply.error);
    return;
  }
  setTimeout(watch, 3000);
}

const EDITED = { title: "edit-title", username: "edit-username", password: "edit-password", website: "edit-website" };

function edited(name) {
  const value = node(EDITED[name]).value;
  return name === "password" ? value : value.trim();
}

function problem(message, reload = false) {
  node("edit-problem").textContent = message;
  node("edit-problem").hidden = !message;
  node("edit-reload").hidden = !reload;
  node("edit-save").hidden = reload;
}

async function openEditor(login) {
  const reply = await ask({ op: "editable", id: login.id });
  if (reply.error) {
    failed(reply.error);
    return;
  }
  view.editing = login;
  view.loaded = reply.ok;
  node("editing").textContent = text("editLogin", reply.ok.title || login.host || "");
  for (const [name, id] of Object.entries(EDITED)) {
    node(id).value = reply.ok[name];
  }
  node("edit-password").type = "password";
  problem("");
  for (const id of ["search-box", "content", "never", "alone"]) {
    node(id).hidden = true;
  }
  node("editor").hidden = false;
  toast("");
  node("edit-title").focus();
}

async function reloadEditor() {
  const reply = await ask({ op: "editable", id: view.editing.id });
  if (reply.error) {
    problem(text(reply.error === "not_found" ? "editGone" : "editFailed"));
    return;
  }
  for (const [name, id] of Object.entries(EDITED)) {
    if (edited(name) === view.loaded[name]) {
      node(id).value = reply.ok[name];
    }
  }
  view.loaded = reply.ok;
  problem("");
  node("edit-title").focus();
}

function closeEditor() {
  view.editing = null;
  view.loaded = null;
  node("editor").hidden = true;
  node("edit-password").value = "";
  node("search-box").hidden = false;
  node("content").hidden = false;
  showNever();
  showAlone();
  node("search").focus();
}

async function saveEditor(event) {
  event.preventDefault();
  const login = view.editing;
  if (!login || view.busy) {
    return;
  }
  if (!edited("title")) {
    problem(text("editTitleNeeded"));
    node("edit-title").focus();
    return;
  }
  const changes = Object.keys(EDITED)
    .filter((name) => edited(name) !== view.loaded[name])
    .map((name) => ({ field: name, before: view.loaded[name], after: edited(name) }));
  if (!changes.length) {
    closeEditor();
    toast(text("editNothing"));
    return;
  }
  view.busy = true;
  const reply = await ask({ op: "edit", id: login.id, changes });
  view.busy = false;
  if (reply.error === "changed_meanwhile") {
    problem(text("editChangedMeanwhile"), true);
    return;
  }
  if (reply.error) {
    const website = changes.some((change) => change.field === "website");
    problem(text(reply.error === "locked" ? "lockedTitle" : reply.error === "not_found" ? "editGone" : reply.error === "invalid" && website ? "websiteInvalid" : "editFailed"));
    return;
  }
  const changed = reply.ok.changed.map((name) => text(FIELD_NAMES[name]));
  closeEditor();
  node("search").value = "";
  view.query = "";
  view.results = [];
  await start();
  toast(changed.length ? text("editSaved", reply.ok.title, changed.join(", ")) : text("editNothing"));
}

async function generateInEditor() {
  const reply = await ask({ op: "generate" });
  if (reply.ok) {
    node("edit-password").value = reply.ok;
    node("edit-password").type = "text";
  } else {
    failed(reply.error);
  }
}

async function showAlone() {
  if (await aloneOpen()) {
    node("alone-why").textContent = text("aloneRow", await browserName());
    node("alone").hidden = false;
  } else {
    node("alone").hidden = true;
  }
}

async function showNever() {
  const { never = [] } = await extension.storage.local.get("never");
  node("never").hidden = !view.site || !never.includes(view.site);
}

async function offerAgain() {
  const { never = [] } = await extension.storage.local.get("never");
  await extension.storage.local.set({ never: never.filter((host) => host !== view.site) });
  node("never").hidden = true;
  toast(text("offeredAgain"));
}

async function start() {
  [view.tab] = await extension.tabs.query({ active: true, currentWindow: true });
  view.origin = pageOrigin(view.tab?.url);
  view.site = view.origin ? new URL(view.origin).host : null;
  showState("loading");
  const reply = view.origin ? await ask({ op: "logins", origin: view.origin }) : await ask({ op: "state" });
  if (reply.error) {
    failed(reply.error);
    return;
  }
  setVault("unlocked");
  view.suggested = Array.isArray(reply.ok) ? reply.ok : [];
  view.cards = null;
  view.paying = view.origin && secureOrigin(view.origin) && (await payingPage(view.tab.id, view.origin)) ? await loadCards() : [];
  node("search-box").hidden = false;
  const input = node("search");
  if (!view.ready) {
    view.ready = true;
    input.addEventListener("keydown", keys);
    input.addEventListener("input", () => {
      clearTimeout(view.timer);
      view.timer = setTimeout(() => search(input.value), 150);
    });
  }
  input.focus();
  render();
  showNever();
  showAlone();
  if (!view.watching) {
    view.watching = true;
    setTimeout(watch, 3000);
  }
  if (await loadPictures(view.suggested, pictures)) {
    render();
  }
}

addEventListener("focus", () => {
  if (document.activeElement === document.body) {
    (node("unlock") ?? (node("search-box").hidden ? null : node("search")))?.focus();
  }
});

node("offer").addEventListener("click", (event) => event.isTrusted && offerAgain());
node("alone-go").addEventListener("click", async (event) => {
  if (event.isTrusted) {
    await extension.tabs.create({ url: extension.runtime.getURL("welcome.html") });
    window.close();
  }
});
node("editor").addEventListener("submit", (event) => (event.isTrusted ? saveEditor(event) : event.preventDefault()));
node("edit-cancel").addEventListener("click", (event) => event.isTrusted && closeEditor());
node("edit-reload").addEventListener("click", (event) => event.isTrusted && reloadEditor());
node("edit-show").addEventListener("click", (event) => {
  if (event.isTrusted) {
    const field = node("edit-password");
    field.type = field.type === "password" ? "text" : "password";
  }
});
node("edit-generate").addEventListener("click", (event) => event.isTrusted && generateInEditor());
node("editor").addEventListener("keydown", (event) => {
  if (event.key === "Escape") {
    event.preventDefault();
    closeEditor();
  }
});
translate();
start();
