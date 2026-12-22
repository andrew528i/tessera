"use strict";

const token = location.hash.slice(1);
const node = (id) => document.getElementById(id);
const pictures = new Map();
const menu = { items: [], active: 0, busy: false, seen: !("isVisible" in IntersectionObserverEntry.prototype) };
const FAILURES = {
  hidden: ["hiddenTitle", "hiddenBody"],
  signup: ["signupTitle", "signupBody"],
  no_form: ["noFormTitle", "noFormBody"],
  nothing_saved: ["nothingSavedTitle", "nothingSavedBody"],
  insecure: ["insecureTitle", "insecureBody"],
  locked: ["lockedTitle", "lockedBody"],
  changed: ["changedTitle", "changedBody"],
};

function show(state) {
  const [title, body] = FAILURES[state] ?? ["failedTitle", "failedBody"];
  node("list").hidden = true;
  node("state-title").textContent = text(title);
  node("state-body").textContent = text(body);
  node("state").hidden = false;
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
  const reply = await extension.runtime.sendMessage({ op: "menu-choose", token, id: item.id });
  menu.busy = false;
  if (reply?.error) {
    show(reply.error);
  }
}

function render(items, details) {
  menu.items = items;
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
}

async function start() {
  translate();
  const reply = await extension.runtime.sendMessage({ op: "menu-items", token });
  if (!reply) {
    show("changed");
    return;
  }
  node("site").textContent = reply.site;
  if (reply.kind === "card") {
    const cards = reply.cards.map((card) => ({ ...card, number: card.last ?? "" }));
    render(cards, (card) => [card.last ? `•••• ${card.last}` : "", card.expiry ?? ""].filter(Boolean).join(" · "));
  } else {
    const ordered = [...reply.logins].sort((left, right) => (right.id === reply.continued) - (left.id === reply.continued));
    const shown = reply.role === "code" ? ordered.filter((login) => login.totp) : ordered;
    render(shown, (login) => (login.id === reply.continued ? text("continueAs", login.username || login.title) : login.username || text("noUsername")));
    if (await loadPictures(shown, pictures)) {
      render(shown, (login) => (login.id === reply.continued ? text("continueAs", login.username || login.title) : login.username || text("noUsername")));
    }
  }
  if (!menu.seen) {
    new IntersectionObserver((entries) => {
      menu.seen = entries.at(-1).isVisible;
    }, { trackVisibility: true, delay: 100 }).observe(document.body);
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

addEventListener("focus", () => node("list").focus());

start();
