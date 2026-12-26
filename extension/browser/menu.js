"use strict";

const token = location.hash.slice(1);
const UNLOCK_POLL_MILLIS = 1500;
const WATCH_MILLIS = 3000;
const FRESH_MILLIS = 1000;
const UNANSWERED_MOST = 5;
const UNANSWERED_MILLIS = 400;
const SEEN_TRIES = 5;
const SEEN_POLL_MILLIS = 100;
const node = (id) => document.getElementById(id);
const pictures = new Map();
const menu = { items: [], all: null, details: null, query: "", active: -1, pending: 0, enter: false, busy: false, timer: 0, unanswered: 0, checked: 0, kind: null, last: "", seen: !("isVisible" in IntersectionObserverEntry.prototype) };

function stateHeight() {
  const shown = [...node("state").children].filter((child) => !child.hidden);
  const { paddingTop, paddingBottom } = getComputedStyle(node("state"));
  return shown.length ? shown.at(-1).getBoundingClientRect().bottom - shown[0].getBoundingClientRect().top + parseFloat(paddingTop) + parseFloat(paddingBottom) : 0;
}

function report() {
  const list = node("list");
  const last = list.lastElementChild;
  const rows = last ? last.getBoundingClientRect().bottom + list.scrollTop + parseFloat(getComputedStyle(list).paddingBottom) + 1 : 0;
  const height = Math.ceil(list.hidden || !last ? document.querySelector(".bar").offsetHeight + node("frame").offsetHeight + stateHeight() + 10 : rows);
  extension.runtime.sendMessage({ op: "menu-size", token, height, telling: !node("state").hidden && node("state").dataset.state !== "loading" }).catch(() => {});
}

function show(state, value) {
  menu.enter &&= state === "loading";
  node("list").hidden = true;
  showState(state, value);
  if (state === "unpaired") {
    offerConnect(node("state"), () => extension.runtime.sendMessage({ op: "menu-connect", token }));
  }
  report();
}

function keyTile() {
  const box = element("span", "tile");
  box.style.background = tileColor("key");
  box.append(icon("key"));
  return box;
}

function select(index, pointed = false) {
  const rows = [...node("list").children];
  if (!rows.length || index < 0) {
    return;
  }
  menu.active = (index + rows.length) % rows.length;
  rows.forEach((row, at) => row.setAttribute("aria-selected", String(at === menu.active)));
  rows[menu.active].scrollIntoView({ block: "nearest" });
  node("list").setAttribute("aria-activedescendant", rows[menu.active].id);
  if (pointed) {
    extension.runtime.sendMessage({ op: "menu-highlight", token }).catch(() => {});
  }
}

function move(step) {
  if (node("list").hidden || !menu.items.length) {
    menu.pending += step;
    return;
  }
  if (menu.active < 0) {
    select(step > 0 ? step - 1 : menu.items.length + step);
  } else {
    select(menu.active + step);
  }
}

async function choose(item) {
  if (menu.busy) {
    return;
  }
  menu.busy = true;
  for (let tries = 0; tries < SEEN_TRIES && !menu.seen; tries += 1) {
    await new Promise((done) => setTimeout(done, SEEN_POLL_MILLIS));
  }
  if (!menu.seen) {
    menu.busy = false;
    show("hidden");
    return;
  }
  try {
    const reply = await extension.runtime.sendMessage({ op: "menu-choose", token, id: item.id });
    if (reply?.error === "locked") {
      waitForUnlock();
    } else if (reply?.error === "by_hand") {
      showByHand(item);
    } else if (reply?.error) {
      show(reply.error);
    } else if (!reply?.ok) {
      show("failed");
    }
  } catch {
    show("failed");
  } finally {
    menu.busy = false;
  }
}

async function copyCard(item, field, hint, copied) {
  const reply = await extension.runtime.sendMessage({ op: "menu-copy", token, id: item.id, field }).catch(() => null);
  const done = Boolean(reply?.ok) && copyText(reply.ok);
  if (done) {
    extension.runtime.sendMessage({ op: "forget", value: reply.ok }).catch(() => {});
  }
  hint.textContent = done ? `${text(copied)} ${text("clearsSoon", String(CLEAR_SECONDS))}` : text("copyFailed");
  hint.hidden = false;
  report();
}

function showByHand(item) {
  show("by_hand");
  const hint = element("p", "hint");
  hint.hidden = true;
  const buttons = CARD_VALUES.map(([field, glyph, label, copied]) => {
    const button = element("button", "secondary copy", text(label));
    button.type = "button";
    button.dataset.field = field;
    button.prepend(icon(glyph));
    button.addEventListener("click", (event) => {
      if (event.isTrusted && menu.seen) {
        copyCard(item, field, hint, copied);
      }
    });
    return button;
  });
  node("state").append(...buttons, hint);
  report();
}

function render(items, details) {
  const active = menu.items[menu.active]?.id;
  const shown = filtered(items);
  menu.all = items;
  menu.details = details;
  if (!shown.length) {
    closeMenu();
    return;
  }
  menu.active = shown.findIndex((item) => item.id === active);
  draw(shown);
}

function closeMenu() {
  extension.runtime.sendMessage({ op: "menu-close", token }).catch(() => {});
}

function filtered(items) {
  const query = menu.query.trim().toLowerCase();
  if (!query) {
    return items;
  }
  const digits = /^[\d\s()+-]+$/.test(query) ? query.replace(/\D/g, "") : "";
  return items.filter(
    (item) =>
      [item.title, item.username, item.host, item.last].some((value) => value?.toLowerCase().includes(query)) ||
      (digits && [item.username, item.last].some((value) => [digits, digits.slice(1), digits.slice(2), digits.slice(3)].some((part) => part && value?.replace(/\D/g, "").includes(part)))),
  );
}

function filter(text) {
  menu.query = text;
  if (!node("state").hidden && node("state").dataset.state !== "loading") {
    extension.runtime.sendMessage({ op: "menu-close", token }).catch(() => {});
    return;
  }
  if (!menu.all) {
    return;
  }
  const shown = filtered(menu.all);
  if (!shown.length) {
    extension.runtime.sendMessage({ op: "menu-close", token }).catch(() => {});
    return;
  }
  menu.active = -1;
  draw(shown);
}

function draw(items) {
  const details = menu.details;
  menu.items = items;
  node("state").hidden = true;
  node("list").replaceChildren(
    ...items.map((item, index) => {
      const row = element("div", "row");
      row.id = `item-${index}`;
      row.setAttribute("role", "option");
      const words = element("span", "text");
      words.append(element("span", "title", item.title || text("noTitle")), element("span", "subtitle", details(item)));
      row.append(item.generated ? keyTile() : item.number === undefined ? tile(item, pictures) : cardTile(), words);
      row.addEventListener("mouseenter", () => select(index, true));
      row.addEventListener("click", (event) => {
        if (event.isTrusted) {
          choose(item);
        }
      });
      return row;
    }),
  );
  node("list").hidden = false;
  select(menu.active);
  if (menu.pending) {
    const pending = menu.pending;
    menu.pending = 0;
    move(pending);
  }
  report();
  if (menu.enter && menu.items[menu.active]) {
    menu.enter = false;
    choose(menu.items[menu.active]);
  }
}

function waitForUnlock() {
  if (node("state").dataset.state !== "locked" || node("state").hidden) {
    show("locked");
    offerUnlock(node("state"), () => extension.runtime.sendMessage({ op: "menu-unlock", token }).catch(() => ({ error: "failed" })));
    report();
    if (document.hasFocus()) {
      node("unlock").focus();
    }
  }
  again(load, UNLOCK_POLL_MILLIS);
}

function again(run, millis) {
  clearTimeout(menu.timer);
  menu.timer = setTimeout(() => whenSeen(run), millis);
}

function steady() {
  return menu.kind === "generate" || (!node("state").hidden && node("state").dataset.state === "by_hand");
}

async function current() {
  const op = steady() ? "menu-state" : "menu-items";
  return extension.runtime.sendMessage({ op, token }).catch(() => null);
}

async function watch() {
  menu.checked = performance.now();
  const reply = await current();
  if (!reply) {
    return;
  }
  if (menu.busy) {
    again(watch, WATCH_MILLIS);
    return;
  }
  const same = steady() ? !reply.error : JSON.stringify(reply) === menu.last;
  if (same) {
    again(watch, WATCH_MILLIS);
  } else {
    load();
  }
}

async function load() {
  let reply;
  try {
    reply = await extension.runtime.sendMessage({ op: "menu-items", token });
    menu.unanswered = 0;
  } catch {
    menu.unanswered += 1;
    if (menu.unanswered <= UNANSWERED_MOST) {
      again(load, UNANSWERED_MILLIS);
      return;
    }
    reply = null;
  }
  if (!reply) {
    show("changed");
    return;
  }
  if (!reply.locked) {
    menu.kind = reply.kind ?? null;
    menu.last = JSON.stringify(reply);
    again(watch, WATCH_MILLIS);
  }
  if (reply.error) {
    show(reply.error);
    return;
  }
  node("site").textContent = reply.site;
  node("frame").textContent = reply.frame ? text("cardFrame", reply.frame, reply.site) : "";
  node("frame").hidden = !reply.frame;
  if (reply.locked) {
    waitForUnlock();
    return;
  }
  if (reply.kind === "generate") {
    render([{ id: "generated", title: text("strongPassword"), generated: reply.generated }], (item) => item.generated);
  } else if (reply.kind === "card") {
    const cards = reply.cards.map((card) => ({ ...card, number: card.last ?? "" }));
    if (!cards.length) {
      show("no_cards");
      return;
    }
    render(cards, cardDetails);
  } else {
    const first = (login) => login.id === reply.continued;
    const ordered = [...reply.logins].sort((left, right) => first(right) - first(left));
    const shown = reply.role === "code" ? ordered.filter((login) => login.totp) : ordered;
    if (!shown.length) {
      show("menu_empty", reply.site);
      return;
    }
    const named = (login) => (first(login) && reply.partial ? text("continueAs", login.username || login.title) : login.username || text("noUsername"));
    const details = (login) => (login.passkey ? text("passkeyRow", named(login)) : named(login));
    render(shown, details);
    if (await loadPictures(shown, pictures, (hosts) => extension.runtime.sendMessage({ op: "menu-icons", hosts }))) {
      render(shown, details);
    }
  }
}

function start() {
  translate();
  show("loading");
  load();
  if (!menu.seen) {
    new IntersectionObserver(
      (entries) => {
        menu.seen = entries.at(-1).isVisible;
      },
      { trackVisibility: true, delay: 100 },
    ).observe(document.body);
  }
}

document.addEventListener("keydown", (event) => {
  const step = { ArrowDown: 1, ArrowUp: -1 }[event.key];
  if (step) {
    event.preventDefault();
    move(step);
  } else if (event.key === "Enter" && event.isTrusted && menu.items[menu.active] && !node("list").hidden) {
    event.preventDefault();
    choose(menu.items[menu.active]);
  } else if (event.key === "Escape") {
    event.preventDefault();
    extension.runtime.sendMessage({ op: "menu-close", token }).catch(() => {});
  }
});

addEventListener("message", (event) => {
  const message = event.data;
  if (event.source !== parent || message?.token !== token) {
    return;
  }
  if (message.op === "menu-filter" && typeof message.text === "string") {
    filter(message.text);
  } else if (message.op === "menu-refresh") {
    if (!steady()) {
      load();
    }
  } else if (message.op !== "menu-key") {
    return;
  } else if (message.key === "ArrowDown" || message.key === "ArrowUp") {
    move(message.key === "ArrowDown" ? 1 : -1);
  } else if (message.key === "Enter" && menu.items[menu.active] && !node("list").hidden) {
    choose(menu.items[menu.active]);
  } else if (message.key === "Enter" && node("list").hidden && node("state").dataset.state === "loading") {
    menu.enter = true;
  } else if (message.key === "Enter" && node("unlock")) {
    node("unlock").run();
  }
});

document.addEventListener("mouseenter", () => {
  if (menu.last && performance.now() - menu.checked > FRESH_MILLIS) {
    watch();
  }
});

addEventListener("focus", () => (node("list").hidden ? node("unlock") ?? node("list") : node("list")).focus());

start();
