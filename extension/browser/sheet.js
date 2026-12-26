"use strict";

const token = location.hash.slice(1);
const UNLOCK_POLL_MILLIS = 1500;
const CLOSE_AFTER_MILLIS = 3000;
const node = (id) => document.getElementById(id);
const pictures = new Map();
const sheet = { kind: null, passkeys: [], active: -1, busy: false, finished: false, seen: !("isVisible" in IntersectionObserverEntry.prototype) };
const OUTCOMES = { created: "passkeyCreated", added: "passkeyAdded", replaced: "passkeyReplaced" };

Object.assign(STATES, {
  passkey_loading: ["key", "passkeyLoadingTitle", null],
  passkey_hidden: ["alert", "passkeyHiddenTitle", "passkeyHiddenBody"],
  passkey_locked: ["lock", "lockedTitle", "passkeyLockedBody"],
  passkey_saved: ["check", "passkeySavedTitle", null],
  invalid_state: ["key", "passkeyExistsTitle", "passkeyExistsBody"],
  not_supported: ["alert", "failedTitle", "passkeyBrokenBody"],
  security: ["alert", "failedTitle", "passkeyBrokenBody"],
  data: ["alert", "failedTitle", "passkeyBrokenBody"],
  not_allowed: ["alert", "failedTitle", "passkeyBrokenBody"],
});

function send(message) {
  return extension.runtime.sendMessage({ ...message, token }).catch(() => null);
}

function report() {
  const natural = [...document.body.children].filter((child) => !child.hidden).reduce((sum, child) => sum + (child.id === "list" ? child.scrollHeight : child.offsetHeight), 0);
  send({ op: "passkey-size", height: Math.ceil(natural) + 2 });
}

function finish() {
  sheet.finished = true;
  node("save").hidden = true;
  node("device").hidden = true;
  node("cancel").textContent = text("passkeyClose");
  node("cancel").focus();
  report();
}

function show(state, value) {
  node("list").hidden = true;
  node("detail").hidden = true;
  node("heading").hidden = true;
  showState(state, value);
  report();
}

function select(index) {
  const rows = [...node("list").children];
  if (!rows.length) {
    return;
  }
  sheet.active = (index + rows.length) % rows.length;
  rows.forEach((row, at) => row.setAttribute("aria-selected", String(at === sheet.active)));
  node("list").setAttribute("aria-activedescendant", rows[sheet.active].id);
  rows[sheet.active].scrollIntoView({ block: "nearest" });
}

async function choose(id) {
  if (sheet.busy || sheet.finished || !sheet.seen) {
    return;
  }
  sheet.busy = true;
  node("save").disabled = true;
  try {
    const reply = await send({ op: "passkey-choose", id });
    if (reply?.saved) {
      show("passkey_saved");
      node("state").append(element("p", null, text(OUTCOMES[reply.saved] ?? "passkeyAdded", reply.title || text("noTitle"))));
      finish();
      setTimeout(() => send({ op: "passkey-close" }), CLOSE_AFTER_MILLIS);
    } else if (reply?.error === "locked") {
      waitForUnlock();
    } else if (reply?.error === "hidden") {
      show("passkey_hidden");
      setTimeout(load, CLOSE_AFTER_MILLIS);
    } else if (!reply?.ok) {
      show(reply?.error ?? "failed");
      finish();
    }
  } finally {
    sheet.busy = false;
    node("save").disabled = false;
  }
}

function waitForUnlock() {
  if (node("state").dataset.state !== "passkey_locked" || node("state").hidden) {
    show("passkey_locked");
    offerUnlock(node("state"), () => send({ op: "passkey-unlock" }));
    node("unlock").focus();
    report();
  }
  setTimeout(() => whenSeen(load), UNLOCK_POLL_MILLIS);
}

function drawPasskeys(passkeys, site) {
  node("list").replaceChildren(
    ...passkeys.map((passkey, index) => {
      const row = element("div", "row");
      row.id = `passkey-${index}`;
      row.setAttribute("role", "option");
      const words = element("span", "text");
      const account = [passkey.user_name || text("noUsername"), passkey.hint].filter(Boolean).join(" · ");
      words.append(element("span", "title", passkey.title || text("noTitle")), element("span", "subtitle", account));
      row.append(tile({ title: passkey.title || site, host: site }, pictures), words);
      row.addEventListener("mouseenter", () => select(index));
      row.addEventListener("click", (event) => {
        if (event.isTrusted) {
          choose(passkey.key);
        }
      });
      return row;
    }),
  );
  node("list").hidden = false;
  select(Math.max(0, sheet.active));
  node("list").focus();
}

async function load() {
  if (sheet.finished) {
    return;
  }
  const reply = await send({ op: "passkey-items" });
  if (!reply) {
    show("changed");
    finish();
    return;
  }
  if (reply.error) {
    show(reply.error);
    finish();
    return;
  }
  node("site").textContent = reply.site;
  sheet.kind = reply.kind;
  if (reply.locked) {
    waitForUnlock();
    return;
  }
  node("state").hidden = true;
  node("heading").hidden = false;
  const framed = [reply.asking ? text("passkeyRelatedSite", reply.asking, reply.site) : "", reply.frame ? text("passkeyFrame", reply.frame, reply.page) : ""].filter(Boolean).join(" ");
  if (reply.kind === "create") {
    node("heading").textContent = text("passkeySaveTitle");
    const body = text(reply.secondStep ? "passkeySaveSecondStepBody" : "passkeySaveBody", reply.user || text("noUsername"));
    node("detail").textContent = [body, framed].filter(Boolean).join(" ");
    node("detail").hidden = false;
    node("save").hidden = false;
    node("save").focus();
  } else {
    node("heading").textContent = text("passkeySignInTitle");
    node("detail").textContent = framed;
    node("detail").hidden = !framed;
    sheet.passkeys = reply.passkeys;
    drawPasskeys(reply.passkeys, reply.site);
    if (await loadPictures([{ host: reply.site }], pictures)) {
      drawPasskeys(reply.passkeys, reply.site);
    }
  }
  report();
}

node("save").addEventListener("click", (event) => {
  if (event.isTrusted) {
    choose(null);
  }
});
node("device").addEventListener("click", (event) => {
  if (event.isTrusted) {
    send({ op: "passkey-fallback" });
  }
});
node("cancel").addEventListener("click", (event) => {
  if (event.isTrusted) {
    send({ op: sheet.finished ? "passkey-close" : "passkey-cancel" });
  }
});

document.addEventListener("keydown", (event) => {
  if (!event.isTrusted) {
    return;
  }
  const step = { ArrowDown: 1, ArrowUp: -1 }[event.key];
  if (step && !node("list").hidden) {
    event.preventDefault();
    select(sheet.active + step);
  } else if (event.key === "Enter" && document.activeElement === node("list") && sheet.passkeys[sheet.active]) {
    event.preventDefault();
    choose(sheet.passkeys[sheet.active].key);
  } else if (event.key === "Escape") {
    event.preventDefault();
    send({ op: sheet.finished ? "passkey-close" : "passkey-cancel" });
  }
});

translate();
if (!sheet.seen) {
  new IntersectionObserver(
    (entries) => {
      sheet.seen = entries.at(-1).isVisible;
    },
    { trackVisibility: true, delay: 100 },
  ).observe(document.body);
}
show("passkey_loading");
load();
