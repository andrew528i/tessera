"use strict";

const token = location.hash.slice(1);
const UNLOCK_POLL_MILLIS = 1500;
const node = (id) => document.getElementById(id);
const pictures = new Map();
const menu = { items: [], active: 0, busy: false, seen: !("isVisible" in IntersectionObserverEntry.prototype) };

function report() {
  const list = node("list");
  const last = list.lastElementChild;
  const rows = last ? last.getBoundingClientRect().bottom + list.scrollTop + parseFloat(getComputedStyle(list).paddingBottom) + 1 : 0;
  const height = Math.ceil(list.hidden || !last ? document.querySelector(".bar").offsetHeight + node("state").scrollHeight + 10 : rows);
  extension.runtime.sendMessage({ op: "menu-size", token, height }).catch(() => {});
}

function show(state, value) {
  node("list").hidden = true;
  showState(state, value);
  report();
}

function cardTile() {
  const box = element("span", "tile");
  box.style.background = tileColor("card");
  box.append(icon("card"));
  return box;
}

function select(index) {
  const rows = [...node("list").children];
  if (!rows.length) {
    return;
  }
  menu.active = (index + rows.length) % rows.length;
  rows.forEach((row, at) => row.setAttribute("aria-selected", String(at === menu.active)));
  rows[menu.active].scrollIntoView({ block: "nearest" });
  node("list").setAttribute("aria-activedescendant", rows[menu.active].id);
}

async function choose(item) {
  if (menu.busy || !menu.seen) {
    return;
  }
  menu.busy = true;
  try {
    const reply = await extension.runtime.sendMessage({ op: "menu-choose", token, id: item.id });
    if (reply?.error === "locked") {
      waitForUnlock();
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

function render(items, details) {
  menu.items = items;
  node("state").hidden = true;
  node("list").replaceChildren(
    ...items.map((item, index) => {
      const row = element("div", "row");
      row.id = `item-${index}`;
      row.setAttribute("role", "option");
      const words = element("span", "text");
      words.append(element("span", "title", item.title || text("noTitle")), element("span", "subtitle", details(item)));
      row.append(item.number === undefined ? tile(item, pictures) : cardTile(), words);
      row.addEventListener("mouseenter", () => select(index));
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
  report();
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
  setTimeout(load, UNLOCK_POLL_MILLIS);
}

async function load() {
  let reply;
  try {
    reply = await extension.runtime.sendMessage({ op: "menu-items", token });
  } catch {
    reply = null;
  }
  if (!reply) {
    show("changed");
    return;
  }
  if (reply.error) {
    show(reply.error);
    return;
  }
  node("site").textContent = reply.site;
  if (reply.locked) {
    waitForUnlock();
    return;
  }
  if (reply.kind === "card") {
    const cards = reply.cards.map((card) => ({ ...card, number: card.last ?? "" }));
    if (!cards.length) {
      show("no_cards");
      return;
    }
    render(cards, (card) => [card.last ? `•••• ${card.last}` : "", card.expiry ?? ""].filter(Boolean).join(" · "));
  } else {
    const first = (login) => login.id === reply.continued;
    const ordered = [...reply.logins].sort((left, right) => first(right) - first(left));
    const shown = reply.role === "code" ? ordered.filter((login) => login.totp) : ordered;
    if (!shown.length) {
      show("menu_empty", reply.site);
      return;
    }
    const details = (login) => (first(login) && reply.partial ? text("continueAs", login.username || login.title) : login.username || text("noUsername"));
    render(shown, details);
    if (await loadPictures(shown, pictures)) {
      render(shown, details);
    }
  }
}

async function start() {
  translate();
  show("loading");
  await load();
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
    select(menu.active + step);
  } else if (event.key === "Enter" && event.isTrusted && menu.items[menu.active] && !node("list").hidden) {
    event.preventDefault();
    choose(menu.items[menu.active]);
  } else if (event.key === "Escape") {
    event.preventDefault();
    extension.runtime.sendMessage({ op: "menu-close", token }).catch(() => {});
  }
});

addEventListener("focus", () => (node("list").hidden ? node("unlock") ?? node("list") : node("list")).focus());

start();
