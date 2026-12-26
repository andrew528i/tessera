"use strict";

const PATHS = {
  check: "M3.5 8.5l3 3 6-6.5",
  clock: "M8 2.5a5.5 5.5 0 1 0 0 11a5.5 5.5 0 1 0 0-11zM8 5v3.2l2.2 1.3",
  globe: "M8 2a6 6 0 1 0 0 12a6 6 0 1 0 0-12zM2.3 8h11.4M8 2c1.7 1.7 2.5 3.7 2.5 6s-.8 4.3-2.5 6c-1.7-1.7-2.5-3.7-2.5-6s.8-4.3 2.5-6z",
  key: "M5 5.6a2.4 2.4 0 1 0 0 4.8a2.4 2.4 0 1 0 0-4.8zM7.4 8H14M11.4 8v2.2M13.2 8v1.6",
  lock: "M5 7h6a1.5 1.5 0 0 1 1.5 1.5V12a1.5 1.5 0 0 1-1.5 1.5H5A1.5 1.5 0 0 1 3.5 12V8.5A1.5 1.5 0 0 1 5 7zM5.5 7V5.5a2.5 2.5 0 0 1 5 0V7",
  person: "M8 2.8a2.6 2.6 0 1 0 0 5.2a2.6 2.6 0 1 0 0-5.2zM3 13.5c.7-2.3 2.6-3.6 5-3.6s4.3 1.3 5 3.6",
  search: "M7 2.5a4.5 4.5 0 1 0 0 9a4.5 4.5 0 1 0 0-9zM10.5 10.5l3 3",
  alert: "M8 2.5l6 11H2l6-11zM8 6.5v3.5M8 11.8v0.4",
  pencil: "M10.5 3l2.5 2.5L6 12.5H3.5V10L10.5 3zM9 4.5l2.5 2.5",
  eye: "M1.5 8s2.4-4.5 6.5-4.5S14.5 8 14.5 8s-2.4 4.5-6.5 4.5S1.5 8 1.5 8zM8 6a2 2 0 1 0 0 4a2 2 0 1 0 0-4z",
  spark: "M8 2v3M8 11v3M2 8h3M11 8h3M3.8 3.8l2 2M10.2 10.2l2 2M12.2 3.8l-2 2M5.8 10.2l-2 2",
  card: "M2.5 4h11a1 1 0 0 1 1 1v6a1 1 0 0 1-1 1h-11a1 1 0 0 1-1-1V5a1 1 0 0 1 1-1zM1.5 6.5h13M4 9.5h3",
};
const SYSTEM = /^Win/.test(navigator.platform) ? "Windows" : /^Mac/.test(navigator.platform) ? "Mac" : "Linux";
const STATES = {
  loading: ["search", "loadingTitle", null],
  locked: ["lock", "lockedTitle", "lockedBody"],
  no_vault: ["lock", "noVaultTitle", "noVaultBody"],
  not_running: ["alert", "notRunningTitle", `notRunningBody${SYSTEM}`, true],
  missing: ["alert", "missingTitle", "missingBody", true],
  outdated: ["alert", "outdatedTitle", "outdatedBody"],
  alone: ["key", "aloneTitle", "aloneBody"],
  aloneCards: ["key", "aloneTitle", "aloneBodyCards"],
  connected: ["check", "connectedTitle", "connectedBody"],
  busy: ["clock", "busyTitle", "busyBody"],
  unpaired: ["lock", "unpairedTitle", "unpairedBody"],
  unsupported: ["globe", "unsupportedTitle", "unsupportedBody"],
  empty: ["search", "emptyTitle", "emptyBody"],
  menu_empty: ["search", "emptyTitle", "menuEmptyBody"],
  no_cards: ["card", "noCardsTitle", "noCardsBody"],
  nothing_found: ["search", "noResultsTitle", "noResultsBody"],
  no_form: ["alert", "noFormTitle", "noFormBody"],
  needs_phone: ["person", "needsPhoneTitle", "needsPhoneBody"],
  signup: ["alert", "signupTitle", "signupBody"],
  nothing_saved: ["alert", "nothingSavedTitle", "nothingSavedBody"],
  not_found: ["alert", "notFoundTitle", "notFoundBody"],
  changed: ["alert", "changedTitle", "changedBody"],
  by_hand: ["card", "byHandTitle", "byHandBody"],
  hidden: ["alert", "hiddenTitle", "hiddenBody"],
  insecure: ["lock", "insecureTitle", "insecureBody"],
  failed: ["alert", "failedTitle", "failedBody"],
};
const TILES = ["#4a6178", "#4f6b5c", "#7a5c45", "#746843", "#46696e", "#5f6670", "#6e504a", "#56664a", "#3f5a73", "#6b6250"];
const SVG = "http://www.w3.org/2000/svg";

function icon(name) {
  const svg = document.createElementNS(SVG, "svg");
  svg.setAttribute("viewBox", "0 0 16 16");
  svg.setAttribute("aria-hidden", "true");
  svg.classList.add("icon");
  const path = document.createElementNS(SVG, "path");
  path.setAttribute("d", PATHS[name]);
  svg.append(path);
  return svg;
}

function tileColor(title) {
  const words = (title || "").trim().toLowerCase();
  let hash = 0;
  for (let index = 0; index < words.length; index += 1) {
    hash = (Math.imul(31, hash) + words.charCodeAt(index)) | 0;
  }
  return TILES[((hash % TILES.length) + TILES.length) % TILES.length];
}

function tile(login, pictures) {
  const box = document.createElement("span");
  box.className = "tile";
  box.setAttribute("aria-hidden", "true");
  const picture = login.host && pictures.get(login.host);
  if (picture) {
    const image = document.createElement("img");
    image.src = `data:image/png;base64,${picture}`;
    image.alt = "";
    box.classList.add("picture");
    box.append(image);
  } else {
    box.style.background = tileColor(login.title);
    box.textContent = (Array.from(login.title.trim())[0] ?? "?").toLocaleUpperCase().slice(0, 2);
  }
  return box;
}

function cardTile() {
  const box = element("span", "tile");
  box.style.background = tileColor("card");
  box.append(icon("card"));
  return box;
}

function cardDetails(card) {
  return [card.last ? `•••• ${card.last}` : "", card.expiry ?? ""].filter(Boolean).join(" · ");
}

function cardWords(card) {
  const words = element("span", "text");
  words.append(element("span", "title", card.title || text("noTitle")), element("span", "subtitle", cardDetails(card)));
  return words;
}

function showState(state, value) {
  const [glyph, title, body, guide] = STATES[state] ?? STATES.failed;
  const area = document.getElementById("state");
  area.dataset.state = state;
  area.replaceChildren();
  const badge = element("span", "state-icon");
  badge.append(icon(glyph));
  area.append(badge, element("h2", null, text(title, value)));
  if (body) {
    area.append(element("p", null, text(body, value)));
  }
  if (guide) {
    const link = element("a", "link", text("guide"));
    link.href = GUIDE;
    link.target = "_blank";
    link.rel = "noreferrer";
    area.append(link);
  }
  area.hidden = false;
  return area;
}

function showPairing(digits) {
  const area = showState("unpaired");
  const badge = element("span", "state-icon");
  badge.append(icon("lock"));
  const code = element("p", "code", `${digits.slice(0, 3)} ${digits.slice(3)}`);
  code.setAttribute("aria-label", digits.split("").join(" "));
  area.replaceChildren(badge, element("h2", null, text("pairTitle")), element("p", null, text("pairBody")), code, element("p", "hint", text("pairWaiting")));
}

function offerUnlock(area, unlock) {
  const button = element("button", "primary", text("unlock"));
  button.type = "button";
  button.id = "unlock";
  const hint = element("p", "hint", text("unlockFailed"));
  hint.hidden = true;
  button.run = async () => {
    if (button.disabled) {
      return;
    }
    button.disabled = true;
    const reply = await unlock();
    button.disabled = false;
    hint.hidden = !reply?.error;
  };
  button.addEventListener("click", (event) => {
    if (event.isTrusted) {
      button.run();
    }
  });
  area.append(button, hint);
  return button;
}

function offerConnect(area, connect) {
  const button = element("button", "primary", text("connect"));
  button.type = "button";
  button.id = "unlock";
  button.run = connect;
  button.addEventListener("click", (event) => event.isTrusted && button.run());
  area.append(button);
}

const CARD_VALUES = [
  ["number", "card", "copyCardNumber", "copiedCardNumber"],
  ["expiry", "clock", "copyCardExpiry", "copiedCardExpiry"],
  ["code", "lock", "copyCardCode", "copiedCardCode"],
];

function copyText(value) {
  const area = document.createElement("textarea");
  area.value = value;
  area.className = "offscreen";
  document.body.append(area);
  const focused = document.activeElement;
  area.select();
  const copied = document.execCommand("copy");
  area.remove();
  focused?.focus();
  return copied;
}

function element(tag, className, content) {
  const node = document.createElement(tag);
  if (className) {
    node.className = className;
  }
  if (content !== undefined) {
    node.textContent = content;
  }
  return node;
}

function translate() {
  document.documentElement.lang = extension.i18n.getUILanguage();
  for (const node of document.querySelectorAll("[data-text]")) {
    node.textContent = text(node.dataset.text);
  }
  for (const node of document.querySelectorAll("[data-placeholder]")) {
    node.placeholder = text(node.dataset.placeholder);
  }
  for (const node of document.querySelectorAll("[data-label]")) {
    node.setAttribute("aria-label", text(node.dataset.label));
  }
  for (const node of document.querySelectorAll("[data-icon]")) {
    node.prepend(icon(node.dataset.icon));
  }
}

function whenSeen(run) {
  if (document.hidden) {
    document.addEventListener("visibilitychange", run, { once: true });
  } else {
    run();
  }
}

async function loadPictures(logins, pictures, request = (hosts) => ask({ op: "icons", hosts })) {
  const hosts = [...new Set(logins.map((login) => login.host).filter((host) => host && !pictures.has(host)))].slice(0, 50);
  if (!hosts.length) {
    return false;
  }
  const reply = (await request(hosts)) ?? {};
  for (const host of hosts) {
    pictures.set(host, reply.ok?.[host] ?? null);
  }
  return Object.keys(reply.ok ?? {}).length > 0;
}
