"use strict";

(() => {
  const extension = globalThis.browser ?? globalThis.chrome;
  const runtime = extension.runtime;
  const LOGIN_ROLES = new Set(["username", "password"]);
  const MENU_WIDTH = 320;
  const MENU_HEIGHT = { least: 72, most: 340 };
  const SETTLE_MILLIS = 400;
  const GESTURE_MILLIS = 1000;
  const MENU_ORIGIN = extension.runtime.getURL("").replace(/\/$/, "");
  const RETRY_MILLIS = 3000;
  const NOTICE_MILLIS = 6000;
  const ASK_MILLIS = 30000;
  const LOCKED_MILLIS = 120000;
  const RETRY_SAVE_MILLIS = 2000;
  const SENT_MILLIS = 3000;
  const HELD_MILLIS = 30000;
  const HELD_POLL_MILLIS = 400;
  const SEEN_MILLIS = 1500;
  const SCAN_MILLIS = 400;
  const CODE_BOXES = 4;
  const MOST_CHANGES = 200;
  const REACTIONS = { second: 15, visit: 600 };
  const SCAN_SHARE = 10;
  const FRAME_EDGE = 16;
  const LIKELY = /pass|login|log-in|signin|sign-in|user|email|e-mail|mail|account|ident|phone|otp|one-time|2fa|code|card|cc-|cvc|cvv|csc|expir|логин|почт|пароль|карт|passwort|kennwort|benutzer|correo|contraseña|tarjeta|mot de passe|identifiant|carte|utente|carta|hasło|karta|senha|cartão|パスワード|メール|カード/i;
  globalThis.tesseraRetire?.();
  document.querySelectorAll("tessera-inline").forEach((left) => left.remove());
  const life = new AbortController();
  const { signal } = life;
  const host = tesseraHost("tessera-inline");
  const shadow = host.attachShadow({ mode: "closed" });
  const style = document.createElement("style");
  style.textContent = `
    :host { ${tesseraHostStyle()} inset: 0 auto auto 0 !important; }
    iframe { all: initial; position: fixed; border: 0; border-radius: 12px; box-shadow: 0 6px 24px rgba(0, 0, 0, 0.26); color-scheme: normal; }
    .notice { all: initial; position: fixed; box-sizing: border-box; display: flex; align-items: center; gap: 12px; width: ${MENU_WIDTH}px; padding: 10px 8px 10px 14px; border: 1px solid #dde0e5; border-radius: 12px; background: #f4f5f7; color: #16181b; box-shadow: 0 6px 24px rgba(0, 0, 0, 0.26); font: 13px/1.35 system-ui, sans-serif; }
    .words { all: initial; display: flex; flex-direction: column; flex: 1; min-width: 0; color: inherit; }
    .words strong, .words span { all: initial; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; color: inherit; font: 600 13px/1.35 system-ui, sans-serif; }
    .words strong { white-space: normal; overflow-wrap: anywhere; }
    .words span { color: #626873; font: 12px/1.35 system-ui, sans-serif; }
    .words .remark { all: initial; margin-top: 4px; color: inherit; font: 12px/1.35 system-ui, sans-serif; overflow-wrap: anywhere; }
    .notice.ask { flex-wrap: wrap; row-gap: 8px; padding: 12px 10px 10px 14px; }
    .notice.ask .words { flex-basis: 100%; }
    .actions { all: initial; display: flex; flex-wrap: wrap; justify-content: flex-end; flex: none; gap: 4px; max-width: 100%; margin-left: auto; }
    .notice button { all: initial; flex: none; cursor: pointer; padding: 6px 10px; border-radius: 6px; color: #2f6feb; font: 600 13px/1.35 system-ui, sans-serif; white-space: nowrap; }
    .notice button:hover, .notice button:focus-visible { background: #e6e9ef; }
    .notice button:focus-visible { outline: 2px solid #2f6feb; outline-offset: 1px; }
    .notice button.primary { background: #2f6feb; color: #ffffff; }
    .notice button.primary:hover, .notice button.primary:focus-visible { background: #2f6feb; filter: brightness(1.08); }
    @media (prefers-color-scheme: dark) {
      .notice { border-color: #282c32; background: #141619; color: #edeff2; }
      .words span { color: #8c919a; }
      .notice button { color: #3d8bfd; }
      .notice button:hover, .notice button:focus-visible { background: #23272c; }
      .notice button:focus-visible { outline-color: #3d8bfd; }
      .notice button.primary { background: #3d8bfd; color: #ffffff; }
      .notice button.primary:hover, .notice button.primary:focus-visible { background: #3d8bfd; }
    }
  `;
  shadow.append(style);
  const state = {
    elements: [],
    offers: new Map(),
    known: new Map(),
    planned: [],
    field: null,
    menu: null,
    opening: false,
    token: null,
    shownAt: 0,
    scanning: false,
    again: false,
    forced: false,
    signature: null,
    retry: false,
    retried: 0,
    locked: false,
    lockedOffered: false,
    explained: null,
    clicked: false,
    judged: null,
    framed: null,
    invited: null,
    asked: false,
    highlightKey: null,
    highlighted: false,
    queued: [],
    menuHeight: 0,
    resting: false,
    telling: false,
    planless: true,
    scanMillis: 0,
    notice: null,
    noticeId: null,
    noticeTimer: 0,
  };
  const gesture = { target: null, at: -Infinity, tabbed: -Infinity, typed: -Infinity };
  const sent = { values: [], timer: 0 };
  const held = { password: "", until: 0, timer: 0 };
  const dismissed = new WeakSet();
  const presented = new WeakSet();
  const listening = new WeakSet();
  const reactions = { recent: [], count: 0 };
  const heard = new WeakSet();

  function offerFor(role, reply) {
    if (reply.locked) {
      return role?.startsWith("card_") ? "card" : role === "new_password" ? "generate" : LOGIN_ROLES.has(role) || role === "code" ? "login" : null;
    }
    if (LOGIN_ROLES.has(role)) {
      return "login";
    }
    if (role === "code") {
      return reply.continued?.totp || reply.codes || reply.problem ? "login" : null;
    }
    if (role === "new_password") {
      return reply.generate || reply.problem ? "generate" : null;
    }
    if (role && (role.startsWith("card_") || role.startsWith("billing_"))) {
      return reply.cards > 0 || role.startsWith("card_") ? "card" : null;
    }
    return null;
  }

  function explains(role, reply) {
    if (reply.problem) {
      return reply.problem;
    }
    if (role?.startsWith("card_") && !reply.locked && !reply.cards) {
      return "no_cards";
    }
    return LOGIN_ROLES.has(role) && !reply.locked && !reply.logins && !reply.continued ? (reply.never ? "never" : "empty") : null;
  }

  function worthAsking(form) {
    return form.fields.filter((field) => field.max_length === 1).length >= CODE_BOXES || form.fields.some(
      (field) =>
        field.type === "password" ||
        field.type === "tel" ||
        field.inputmode === "tel" ||
        /username|webauthn|one-time-code|password|cc-|email|tel/.test(field.autocomplete) ||
        LIKELY.test([field.name, field.id, field.label, field.placeholder, field.aria_label].join(" ")),
    );
  }

  function wording(page) {
    return JSON.stringify([page.signature, page.form.screen, page.form.buttons, page.form.fields.map((field) => field.autocomplete)]);
  }

  function stale() {
    return state.retry && Date.now() - state.retried > RETRY_MILLIS;
  }

  async function scan(force = false) {
    if (state.scanning) {
      state.again = true;
      state.forced ||= force;
      return;
    }
    state.scanning = true;
    try {
      const began = performance.now();
      const page = tesseraPage("describe");
      state.scanMillis = performance.now() - began;
      watchInner();
      if (page.signature === state.signature && !force) {
        return;
      }
      state.signature = page.signature;
      state.planless = true;
      state.judged = wording(page);
      const elements = tesseraPage("elements");
      elements.forEach(listenAround);
      state.elements = elements;
      if (!page.form.fields.length || !worthAsking(page.form)) {
        state.planned = [];
        state.planless = false;
        state.offers.clear();
        state.known.clear();
        if (!state.framed) {
          leave();
        }
        return;
      }
      const reply = await runtime.sendMessage({ op: "inline", form: page.form, opened: page.opened, signature: page.signature });
      state.retry = !reply || Boolean(reply.retry);
      state.retried = Date.now();
      state.locked = Boolean(reply?.locked);
      state.lockedOffered &&= state.locked;
      state.planned = (reply?.roles ?? []).map((role, index) => ({ index, role, offer: offerFor(role, reply), explains: explains(role, reply) })).filter((plan) => plan.role);
      state.planless = false;
      if (elements.every((element) => element.isConnected)) {
        remap(elements);
      } else {
        refresh();
      }
      const active = deepActive();
      if (active && state.offers.has(active)) {
        if (reply?.coding) {
          presented.add(active);
          state.invited = null;
        } else if (state.invited !== active && presentable(active)) {
          state.invited = active;
          state.asked = false;
        }
        state.field = active;
        invite();
      } else if (state.field && !state.offers.has(state.field)) {
        leave();
      }
    } catch (error) {
      if (runtime.id) {
        console.error("Tessera could not read this page:", error);
      }
      state.offers.clear();
      state.signature = null;
    } finally {
      state.scanning = false;
      if (state.again) {
        const forced = state.forced;
        state.again = false;
        state.forced = false;
        scan(forced);
      }
    }
  }

  function remap(elements) {
    const before = state.known;
    state.elements = elements;
    state.known = new Map(state.planned.filter((plan) => elements[plan.index]).map((plan) => [elements[plan.index], plan]));
    state.offers = new Map([...state.known].filter(([, plan]) => plan.offer));
    for (const [element, plan] of state.offers) {
      if (!plan.explains && element.localName === "input") {
        hush(element);
      }
    }
    for (const [element, plan] of state.known) {
      if (before.has(element) && before.get(element).role !== plan.role) {
        [presented, dismissed, globalThis.tesseraTypedFields, globalThis.tesseraFilledFields].forEach((fields) => fields?.delete(element));
      }
    }
  }

  function hush(field) {
    const own = field.getAttribute("autocomplete") ?? "";
    globalThis.tesseraCompletes ??= new WeakMap();
    if (own === "off" || /webauthn/i.test(own) || globalThis.tesseraCompletes.has(field)) {
      return;
    }
    globalThis.tesseraCompletes.set(field, own);
    field.setAttribute("autocomplete", "off");
  }

  function refresh() {
    const page = tesseraPage("describe");
    if (page.signature !== state.signature || state.planless) {
      return false;
    }
    remap(tesseraPage("elements"));
    return wording(page) === state.judged;
  }

  function offerNow(target) {
    const same = refresh();
    const offer = state.offers.get(target);
    if (same && offer && !offer.explains && !stale()) {
      invite();
    } else {
      scan(!same || state.known.has(target) || stale());
    }
  }

  function deepActive() {
    let active = document.activeElement;
    while (active?.shadowRoot?.activeElement) {
      active = active.shadowRoot.activeElement;
    }
    if (active?.localName === "iframe") {
      try {
        return active.contentDocument?.activeElement ?? active;
      } catch {
        return active;
      }
    }
    return active;
  }

  function frameBox(field) {
    const box = field.getBoundingClientRect();
    const frame = field.ownerDocument.defaultView.frameElement;
    if (!frame) {
      return box;
    }
    const outer = frame.getBoundingClientRect();
    return new DOMRect(outer.left + box.left, outer.top + box.top, box.width, box.height);
  }

  function framedBox({ frame, place, box }) {
    const outer = frame.getBoundingClientRect();
    if (!place) {
      return outer;
    }
    const left = Math.min(Math.max(outer.left + place.left + box.left, outer.left), outer.right);
    const top = Math.min(Math.max(outer.top + place.top + box.top, outer.top), outer.bottom);
    const lower = Math.min(top + box.height, outer.bottom);
    const bottom = outer.bottom - lower <= FRAME_EDGE ? outer.bottom : lower;
    return new DOMRect(left, top, Math.min(box.width, outer.right - left), bottom - top);
  }

  function place() {
    const anchor = state.framed?.frame ?? state.field;
    if (!anchor) {
      return;
    }
    if (!anchor.isConnected) {
      leave();
      return;
    }
    const box = state.framed ? framedBox(state.framed) : frameBox(state.field);
    if (state.menu) {
      const left = Math.max(8, Math.min(box.left, innerWidth - MENU_WIDTH - 16));
      const room = { below: innerHeight - box.bottom - 14, above: box.top - 14 };
      const downward = state.menuHeight <= room.below || room.below >= room.above;
      const height = Math.round(Math.max(MENU_HEIGHT.least, Math.min(state.menuHeight, downward ? room.below : room.above)));
      const x = `${Math.round(left)}px`;
      const y = `${Math.round(downward ? box.bottom + 6 : box.top - height - 6)}px`;
      const tall = `${height}px`;
      if (state.menu.style.left !== x || state.menu.style.top !== y || state.menu.style.height !== tall) {
        state.menu.style.left = x;
        state.menu.style.top = y;
        state.menu.style.height = tall;
      }
    }
  }

  function attach() {
    tesseraRaise(host);
  }

  function leave() {
    closeMenu();
    state.field = null;
    state.invited = null;
  }

  function dismiss() {
    if (state.menu && state.field) {
      dismissed.add(state.field);
    }
    closeMenu();
  }

  function react() {
    if (state.resting) {
      return false;
    }
    const now = performance.now();
    reactions.recent = [...reactions.recent.filter((at) => now - at < 1000), now];
    reactions.count += 1;
    if (reactions.recent.length <= REACTIONS.second && reactions.count <= REACTIONS.visit) {
      return true;
    }
    state.resting = true;
    runtime.sendMessage({ op: "rested", visit: reactions.count > REACTIONS.visit }).catch(() => {});
    observer.disconnect();
    clearTimeout(timer);
    first = 0;
    closeMenu();
    return false;
  }

  function wake() {
    reactions.recent = [];
    reactions.count = 0;
    if (state.resting) {
      state.resting = false;
      observe();
      scan(true);
    }
  }

  function presentable(field) {
    return document.hasFocus() && !presented.has(field) && !globalThis.tesseraTypedFields?.has(field);
  }

  function invite() {
    const field = state.field;
    const offer = state.offers.get(field);
    if (!offer || state.invited !== field || field.localName !== "input" || dismissed.has(field) || globalThis.tesseraFilledFields?.has(field) || state.menu) {
      return;
    }
    if (offer.explains) {
      if (!state.clicked || offer.explains === "never" || state.explained === offer.explains) {
        return;
      }
      state.explained = offer.explains;
    } else if (state.locked && !state.asked) {
      if (state.lockedOffered || !LOGIN_ROLES.has(offer.role)) {
        return;
      }
    }
    state.lockedOffered ||= state.locked;
    if (!state.asked) {
      presented.add(field);
      if (!react()) {
        return;
      }
    }
    openMenu(false);
  }

  function follow(menu) {
    if (state.menu !== menu) {
      return;
    }
    place();
    requestAnimationFrame(() => follow(menu));
  }

  function tell(message) {
    if (!state.menu || !state.token) {
      return;
    }
    if (!state.shownAt) {
      state.queued.push(message);
      return;
    }
    state.menu.contentWindow?.postMessage({ ...message, token: state.token }, MENU_ORIGIN);
  }

  function steer(key) {
    if (key !== "Enter") {
      state.highlighted = true;
    }
    tell({ op: "menu-key", key });
  }

  function closeMenu() {
    if (state.menu) {
      const token = state.token;
      state.menu.remove();
      state.menu = null;
      state.framed = null;
      state.token = null;
      state.shownAt = 0;
      state.highlightKey = null;
      state.highlighted = false;
      state.queued = [];
      runtime.sendMessage({ op: "page-close", token }).catch(() => {});
    }
  }

  async function openMenu(key) {
    const offer = state.offers.get(state.field);
    if (key) {
      state.highlightKey = key;
    }
    if (!offer || state.menu || state.opening) {
      if (key && state.menu) {
        steer(key);
      }
      return;
    }
    state.opening = true;
    const field = state.field;
    try {
      const token = crypto.randomUUID();
      const reply = await runtime.sendMessage({ op: "menu", token, anchor: offer.index, kind: offer.offer, role: offer.role, opened: globalThis.tesseraDocument });
      const typing = !key && gesture.typed > Math.max(gesture.at, gesture.tabbed);
      if (!reply?.ok || state.menu || state.field !== field || (typing && (offer.explains || state.locked || field.type === "password"))) {
        return;
      }
      mount(token);
      if (typing) {
        tell({ op: "menu-filter", text: field.value.slice(0, 200) });
      }
    } finally {
      state.opening = false;
      if (state.field && state.field !== field) {
        invite();
      }
    }
  }

  function openFramed(message) {
    const frame = deepActive();
    if (frame?.localName !== "iframe") {
      return null;
    }
    if (!frame.checkVisibility({ opacityProperty: true, visibilityProperty: true }) || (!message.known && state.explained === "no_cards")) {
      return false;
    }
    state.explained = message.known ? state.explained : "no_cards";
    closeMenu();
    state.field = null;
    state.invited = null;
    state.asked = true;
    state.framed = { frame, place: message.place, box: message.box };
    mount(message.token);
    return true;
  }

  function fromFrame(message) {
    if (!state.framed || message.token !== state.token) {
      return;
    }
    if (message.op === "frame-key") {
      steer(message.key);
    } else if (message.op === "frame-dismiss" || deepActive() !== host) {
      closeMenu();
    }
  }

  function mount(token) {
    state.token = token;
    state.telling = Boolean(state.framed ? false : state.offers.get(state.field)?.explains || state.locked);
    const menu = document.createElement("iframe");
    menu.src = `${runtime.getURL("menu.html")}#${token}`;
    menu.title = "Tessera";
    menu.style.width = `${MENU_WIDTH}px`;
    menu.style.height = `${MENU_HEIGHT.least}px`;
    state.menuHeight = MENU_HEIGHT.least;
    menu.addEventListener("load", () => {
      state.shownAt = performance.now();
      const queued = state.queued;
      state.queued = [];
      if (state.highlightKey && !queued.some((message) => message.key?.startsWith("Arrow"))) {
        queued.unshift({ op: "menu-key", key: state.highlightKey });
        state.highlighted = true;
      }
      queued.forEach(tell);
    });
    state.menu = menu;
    attach();
    shadow.append(menu);
    place();
    follow(menu);
  }

  function closeNotice() {
    clearTimeout(state.noticeTimer);
    state.notice?.remove();
    state.notice = null;
  }

  function unfill() {
    const { fields: filled = [], indexes = [] } = globalThis.tesseraFilled ?? {};
    const now = tesseraPage("elements");
    const redrawn = (field, index) => (now[index]?.name === field.name && now[index]?.type === field.type ? now[index] : null);
    const fields = filled.map((field, place) => (field.isConnected ? field : redrawn(field, indexes[place]))).filter(Boolean);
    const setter = Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value").set;
    for (const field of fields) {
      setter.call(field, "");
      field.dispatchEvent(new Event("input", { bubbles: true, composed: true }));
      field.dispatchEvent(new Event("change", { bubbles: true, composed: true }));
    }
    globalThis.tesseraFilled = null;
    closeNotice();
    fields[0]?.focus();
  }

  function notice({ title, detail, actions, millis, expire }) {
    closeNotice();
    const notice = document.createElement("div");
    notice.className = actions.length > 1 ? "notice ask" : "notice";
    notice.setAttribute("role", actions.length > 1 ? "alertdialog" : "status");
    const words = document.createElement("div");
    words.className = "words";
    const heading = document.createElement("strong");
    heading.textContent = title;
    words.append(heading);
    if (detail) {
      const more = document.createElement("span");
      more.textContent = detail;
      words.append(more);
    }
    const buttons = document.createElement("div");
    buttons.className = "actions";
    for (const { label, run, primary, stay } of actions) {
      const button = document.createElement("button");
      button.type = "button";
      button.textContent = label;
      button.className = primary ? "primary" : "";
      button.addEventListener("click", (event) => {
        if (event.isTrusted) {
          if (!stay) {
            closeNotice();
          }
          run();
        }
      });
      buttons.append(button);
    }
    notice.append(words, buttons);
    const field = deepActive();
    let below = null;
    if (actions.length < 2 && field?.localName === "input" && state.offers.has(field)) {
      const box = frameBox(field);
      notice.style.left = `${Math.round(Math.max(8, Math.min(box.left, innerWidth - MENU_WIDTH - 16)))}px`;
      below = box;
    } else {
      notice.style.right = "16px";
      notice.style.top = "16px";
    }
    state.notice = notice;
    attach();
    shadow.append(notice);
    if (below) {
      const { height } = notice.getBoundingClientRect();
      const upward = below.bottom + height + 12 > innerHeight && below.top > height + 12;
      notice.style.top = `${Math.round(upward ? below.top - height - 6 : below.bottom + 6)}px`;
    }
    const leaveLater = () => {
      state.noticeTimer = setTimeout(() => {
        if (document.hidden) {
          leaveLater();
          return;
        }
        closeNotice();
        expire?.();
      }, millis);
    };
    leaveLater();
  }

  function remark(words) {
    const line = state.notice.querySelector(".remark") ?? document.createElement("em");
    line.className = "remark";
    line.textContent = words;
    state.notice.querySelector(".words").append(line);
  }

  function codeFilled(message) {
    if (state.notice?.classList.contains("ask")) {
      remark(extension.i18n.getMessage("codeFilled", [message.title]));
      return;
    }
    notice({
      title: extension.i18n.getMessage("codeFilled", [message.title]),
      detail: message.username,
      actions: [{ label: extension.i18n.getMessage("undoFill"), run: unfill }],
      millis: NOTICE_MILLIS,
    });
  }

  function prompted(message) {
    if (state.notice && state.noticeId === message.id) {
      return;
    }
    const text = (name, ...values) => extension.i18n.getMessage(name, values);
    const answer = (value) => () => runtime.sendMessage({ op: "prompt-answer", id: message.id, answer: value }).catch(() => {});
    const lost = { title: text("saveLost"), detail: "", actions: [], millis: ASK_MILLIS };
    const save = (value) => async () => {
      try {
        await runtime.sendMessage({ op: "prompt-answer", id: message.id, answer: value });
      } catch {
        notice(lost);
      }
    };
    const later = { label: text("notNow"), run: answer("dismiss") };
    const who = [message.username, message.host].filter(Boolean).join(" · ");
    const entry = [message.title, message.username].filter(Boolean).join(" · ");
    const kinds = {
      locked: { title: text("lockedSaveTitle"), detail: who, actions: [{ label: text("unlock"), run: () => answer("unlock")().then((reply) => reply?.error && state.notice === showing && remark(text("unlockFailed"))), primary: true, stay: true }, later], millis: LOCKED_MILLIS },
      either: { title: text("eitherAsk", message.host, entry), detail: "", actions: [{ label: text("saveNew"), run: save("save"), primary: true }, { label: text("updatePassword"), run: save("update") }, later], millis: ASK_MILLIS },
      save: { title: text("saveAsk"), detail: who, actions: [{ label: text("saveLogin"), run: save("save"), primary: true }, later, { label: text("neverSite"), run: answer("never") }], millis: ASK_MILLIS },
      update: { title: text("updateAsk", message.username || message.title || message.host, message.host), detail: message.host.startsWith(message.title) ? "" : message.title, actions: [{ label: text("updatePassword"), run: save("update"), primary: true }, later], millis: ASK_MILLIS },
      created: { title: text("savedTitle"), detail: entry, actions: message.saved ? [{ label: text("undoFill"), run: answer("undo") }] : [], millis: NOTICE_MILLIS },
      updated: { title: text("updatedTitle"), detail: entry, actions: [], millis: NOTICE_MILLIS },
      added: { title: text("addedTitle"), detail: entry, actions: [], millis: NOTICE_MILLIS },
    };
    if (["created", "updated", "added"].includes(message.prompt)) {
      tell({ op: "menu-refresh" });
    }
    const shown = kinds[message.prompt];
    if (!shown) {
      return;
    }
    if (state.notice?.classList.contains("ask") && state.noticeId !== message.answers && ["created", "updated", "added"].includes(message.prompt)) {
      remark([shown.title, shown.detail].filter(Boolean).join(" · "));
      return;
    }
    notice({ ...shown, expire: answer("dismiss") });
    state.noticeId = message.id;
    const showing = state.notice;
    if (message.failed) {
      remark(text("editFailed"));
    }
    setTimeout(() => state.notice === showing && runtime.sendMessage({ op: "prompt-seen", id: message.id }).catch(() => {}), SEEN_MILLIS);
    if (message.prompt === "locked") {
      const quiet = Date.now() + LOCKED_MILLIS;
      const poll = setInterval(() => {
        if (state.notice !== showing) {
          clearInterval(poll);
          return;
        }
        if (document.hidden && Date.now() > quiet) {
          return;
        }
        runtime.sendMessage({ op: "prompt-retry", id: message.id }).then((reply) => reply?.done && state.notice === showing && closeNotice(), () => {});
      }, RETRY_SAVE_MILLIS);
    }
  }

  async function settledAndVisible(token) {
    if (!state.token || token !== state.token) {
      return false;
    }
    const waited = performance.now() - state.shownAt;
    if (waited < SETTLE_MILLIS) {
      if (!state.asked) {
        return false;
      }
      await new Promise((done) => setTimeout(done, SETTLE_MILLIS - waited));
    }
    return token === state.token && tesseraUncovered(state.menu, host, MENU_WIDTH - 1, 60);
  }

  function clicked(target) {
    const pointed = gesture.target;
    return Boolean(pointed) && performance.now() - gesture.at < GESTURE_MILLIS && (pointed === target || [...(target.labels ?? [])].some((label) => label.contains(pointed)));
  }

  function aimed(target) {
    return performance.now() - gesture.tabbed < GESTURE_MILLIS || clicked(target);
  }

  function byUser(target) {
    return aimed(target) || Boolean(target.ownerDocument?.defaultView?.navigator.userActivation?.isActive);
  }

  function unheard(event) {
    const fresh = !heard.has(event);
    heard.add(event);
    return fresh;
  }

  function focused(event) {
    if (!unheard(event)) {
      return;
    }
    const target = event.composedPath()[0];
    if (target === host) {
      return;
    }
    if (target?.localName !== "input" && target?.localName !== "select") {
      return;
    }
    const user = byUser(target);
    if (!aimed(target) && !react()) {
      return;
    }
    if (state.field !== target) {
      closeMenu();
      state.highlightKey = null;
      if (aimed(target)) {
        dismissed.delete(target);
      }
    }
    state.field = target;
    state.invited = user || presentable(target) ? target : null;
    state.asked = user;
    state.clicked = clicked(target);
    offerNow(target);
  }

  function blurred(event) {
    if (!unheard(event)) {
      return;
    }
    const leaving = event.composedPath()[0];
    if (leaving !== state.field) {
      return;
    }
    setTimeout(() => {
      const active = deepActive();
      if (active !== state.field && active !== host) {
        leave();
      }
    }, 150);
  }

  function holds(root, field) {
    let node = field;
    while (node && !root.contains(node)) {
      node = node.getRootNode().host ?? null;
    }
    return Boolean(node);
  }

  function submitting(root, sure = true) {
    const page = tesseraPage("describe");
    const inputs = tesseraPage("elements");
    const values = inputs.map((field) => (field.localName === "input" && (!root || holds(root, field)) ? field.value.slice(0, 1024) : ""));
    const again = values.length === sent.values.length && values.every((value, index) => value === sent.values[index]);
    const password = inputs.findLast((field, index) => values[index] && (field.type === "password" || /password/i.test(page.form.fields[inputs.indexOf(field)]?.autocomplete)));
    if (!values.some(Boolean) || !page.form.fields.length || (again && (sure || !password))) {
      return;
    }
    if (!sure && password) {
      runtime.sendMessage({ op: "submitted", opened: page.opened, form: page.form, values, held: true }).catch(() => {});
      hold(password.value);
      return;
    }
    hold("");
    sent.values = values;
    clearTimeout(sent.timer);
    sent.timer = setTimeout(() => {
      sent.values = [];
    }, SENT_MILLIS);
    runtime.sendMessage({ op: "submitted", opened: page.opened, form: page.form, values }).catch(() => {});
  }

  function hold(password) {
    clearInterval(held.timer);
    held.password = password;
    held.until = Date.now() + HELD_MILLIS;
    if (!password) {
      return;
    }
    held.timer = setInterval(() => {
      const expired = Date.now() > held.until;
      if (!expired && tesseraPage("elements").some((field) => field.type === "password" || field.value === held.password)) {
        return;
      }
      hold("");
      runtime.sendMessage({ op: "released", wanted: !expired }).catch(() => {});
    }, HELD_POLL_MILLIS);
  }

  function leaving(link) {
    return Boolean(link) && /^https?:$/.test(link.protocol) && link.href.split("#")[0] !== location.href.split("#")[0];
  }

  function activated(target) {
    const button = target.closest?.("button, [type=submit], input[type=image], [role=button]");
    const form = button?.closest("form");
    const link = target.closest?.("a[href]");
    if (form && (button.type === "submit" || button.type === "image")) {
      submitting(form);
    } else if (leaving(link)) {
      if (held.password) {
        hold("");
        runtime.sendMessage({ op: "released", wanted: false }).catch(() => {});
      }
    } else if (state.elements.some((field) => field.value) && !target.closest?.("input, select, textarea, label")) {
      submitting(target.closest?.("form"), false);
    }
  }

  function submitted(event) {
    const form = event.composedPath()[0];
    if (event.isTrusted && form?.localName === "form") {
      submitting(form);
    }
  }

  function pointed(event) {
    if (!event.isTrusted) {
      return;
    }
    const target = event.composedPath()[0];
    if (target === host || event.composedPath().includes(host)) {
      return;
    }
    globalThis.tesseraActed = Date.now();
    wake();
    listenAround(target);
    activated(target);
    gesture.target = target;
    gesture.at = performance.now();
    if (!state.notice?.classList.contains("ask")) {
      closeNotice();
    }
    if (state.menu && target !== state.field) {
      dismiss();
    }
    dismissed.delete(target);
    globalThis.tesseraFilledFields?.delete(target);
    if (target === state.field) {
      state.invited = target;
      state.asked = true;
      state.clicked = true;
      offerNow(target);
    }
  }

  function pressed(event) {
    if (!event.isTrusted) {
      return;
    }
    globalThis.tesseraActed = Date.now();
    wake();
    if (event.key === "Tab") {
      listenAround(event.composedPath()[0]);
      gesture.tabbed = performance.now();
      return;
    }
    const at = event.composedPath()[0];
    listenAround(at);
    if ((event.key === "Enter" || event.key === " ") && at.localName !== "input" && at.localName !== "textarea" && !at.isContentEditable) {
      activated(at);
    }
    if (event.key === "Enter" && state.known.has(at) && !(state.menu && (state.highlighted || state.highlightKey))) {
      submitting(at.form);
    } else if (event.key === "Enter" && at.localName === "input" && state.elements.includes(at)) {
      submitting(at.form, false);
    }
    if (at !== state.field || at.localName !== "input") {
      return;
    }
    const plain = !event.ctrlKey && !event.metaKey && !event.shiftKey;
    const arrow = event.key === "ArrowDown" || event.key === "ArrowUp";
    const handled = (() => {
      if (arrow && !state.menu && plain) {
        const key = event.altKey ? "ArrowDown" : event.key;
        dismissed.delete(state.field);
        globalThis.tesseraFilledFields?.delete(state.field);
        state.invited = state.field;
        state.asked = true;
        state.clicked = event.altKey;
        const offer = state.offers.get(state.field);
        if (offer && (!offer.explains || event.altKey)) {
          openMenu(key);
          return true;
        }
        state.highlightKey = key;
        offerNow(state.field);
        return event.altKey;
      }
      if (state.menu && plain && arrow) {
        steer(event.altKey ? "ArrowDown" : event.key);
        return true;
      }
      if (!state.menu || !plain || event.altKey) {
        return false;
      }
      if (event.key === "Enter" && (state.highlighted || state.highlightKey)) {
        steer("Enter");
        return true;
      }
      if (event.key === "Escape") {
        dismiss();
        return true;
      }
      return false;
    })();
    if (handled) {
      event.preventDefault();
      event.stopImmediatePropagation();
    }
  }


  function released(event) {
    if (event.isTrusted && event.key === "Escape" && state.menu && event.composedPath()[0] === state.field) {
      dismiss();
    }
  }

  function typed(event) {
    if (event.isTrusted) {
      gesture.typed = performance.now();
      globalThis.tesseraTyped = Date.now();
      globalThis.tesseraTypedFields ??= new WeakSet();
      globalThis.tesseraTypedFields.add(event.composedPath()[0]);
    }
    if (event.isTrusted && event.composedPath()[0] === state.field && state.menu && state.field.type !== "password" && !state.telling) {
      tell({ op: "menu-filter", text: state.field.value.slice(0, 200) });
    } else if (event.isTrusted && event.composedPath()[0] === state.field && state.menu) {
      dismiss();
    }
  }

  function listenAround(element) {
    listen(element.ownerDocument);
    for (let root = element.getRootNode(); root instanceof ShadowRoot; root = root.host.getRootNode()) {
      if (!listening.has(root)) {
        listening.add(root);
        root.addEventListener("focusin", focused, { capture: true, signal });
        root.addEventListener("focusout", blurred, { capture: true, signal });
        root.addEventListener("submit", submitted, { capture: true, signal });
      }
    }
  }

  function listen(target) {
    if (listening.has(target)) {
      return;
    }
    listening.add(target);
    target.addEventListener("focusin", focused, { capture: true, signal });
    target.addEventListener("focusout", blurred, { capture: true, signal });
    if (target !== document || !globalThis.tesseraEarlyListening) {
      (target.defaultView ?? target).addEventListener("keydown", pressed, { capture: true, signal });
      target.addEventListener("pointerdown", pointed, { capture: true, signal });
    }
    (target.defaultView ?? target).addEventListener("keyup", released, { capture: true, signal });
    target.addEventListener("input", typed, { capture: true, signal });
    target.addEventListener("submit", submitted, { capture: true, signal });
  }

  globalThis.tesseraEarly = { keydown: pressed, pointerdown: pointed };
  globalThis.tesseraRescan = () => scan(true);
  globalThis.tesseraRefreshMenu = () => tell({ op: "menu-refresh" });
  listen(document);

  document.addEventListener(
    "load",
    (event) => {
      if (event.target?.localName === "iframe") {
        scan();
      }
    },
    { capture: true, signal },
  );

  addEventListener("pagehide", () => {
    closeMenu();
    closeNotice();
  }, { signal });
  addEventListener("pageshow", (event) => {
    if (event.persisted) {
      scan(true);
      runtime.sendMessage({ op: "pending" }).catch(() => {});
    }
  }, { signal });
  addEventListener("scroll", place, { capture: true, passive: true, signal });
  addEventListener("resize", place, { passive: true, signal });

  function relevant(change) {
    const target = change.target;
    if (target === host || host.contains(target)) {
      return false;
    }
    if (change.type === "childList") {
      return [...change.addedNodes, ...change.removedNodes].some(
        (node) => node.nodeType === Node.ELEMENT_NODE && node !== host && (node.matches("input, select, form") || node.querySelector?.("input, select")),
      );
    }
    if (target.localName === "input" || target.localName === "select" || target.localName === "form") {
      return true;
    }
    return state.elements.some((element) => target.contains(element)) || Boolean(target.querySelector?.("input"));
  }

  let timer = 0;
  let first = 0;
  const observer = new MutationObserver((changes) => {
    if (state.menu && !host.isConnected) {
      if (react()) {
        attach();
      }
    }
    if (state.menu) {
      place();
    }
    if (state.resting || (changes.length <= MOST_CHANGES && !changes.some(relevant))) {
      return;
    }
    first ||= Date.now();
    const pause = Math.max(SCAN_MILLIS, state.scanMillis * SCAN_SHARE);
    if (timer && Date.now() - first > Math.max(2000, pause)) {
      return;
    }
    clearTimeout(timer);
    timer = setTimeout(() => {
      first = 0;
      timer = 0;
      if (react()) {
        scan();
      }
    }, pause);
  });
  let watched = new WeakSet();

  function watch(root) {
    if (!watched.has(root)) {
      watched.add(root);
      observer.observe(root, { childList: true, subtree: true, attributes: true, attributeFilter: ["type", "autocomplete", "style", "class", "hidden"] });
    }
  }

  function watchInner() {
    if (!state.resting) {
      const inner = (root) => root !== document && (root.nodeType === Node.DOCUMENT_NODE || root.querySelector("input"));
      (globalThis.tesseraRoots ?? []).filter(inner).forEach(watch);
    }
  }

  function observe() {
    watched = new WeakSet();
    watch(document.documentElement);
    watchInner();
  }

  observe();

  globalThis.tesseraRetire = () => {
    life.abort();
    observer.disconnect();
    clearTimeout(timer);
    clearInterval(held.timer);
    state.menu = null;
    state.notice = null;
    host.remove();
  };

  runtime.onMessage.addListener((message, sender, reply) => {
    if (sender.id !== runtime.id) {
      return false;
    }
    if (message?.op === "check") {
      settledAndVisible(message.token).then(reply, () => reply(false));
      return true;
    }
    if (message?.op === "size" && state.menu && message.token === state.token) {
      state.telling = message.telling;
      state.menuHeight = Math.round(Math.min(MENU_HEIGHT.most, Math.max(MENU_HEIGHT.least, message.height)));
      place();
    } else if (message?.op === "frame-tabbed") {
      reply(performance.now() - gesture.tabbed < GESTURE_MILLIS);
    } else if (message?.op === "frame-menu" && typeof message.token === "string") {
      reply(openFramed(message));
    } else if (["frame-key", "frame-left", "frame-dismiss"].includes(message?.op)) {
      fromFrame(message);
    } else if (message?.op === "code-filled" && typeof message.title === "string") {
      closeMenu();
      codeFilled(message);
    } else if (message?.op === "prompt" && typeof message.id === "string") {
      prompted(message);
    } else if (message?.op === "prompt-open") {
      reply(Boolean(state.notice) && state.noticeId === message.id);
    } else if (message?.op === "prompt-gone") {
      if (state.notice && state.noticeId === message.id) {
        closeNotice();
      }
    } else if (message?.op === "highlight" && state.menu && message.token === state.token) {
      state.highlighted = true;
    } else if (message?.op === "close" && message.token === state.token) {
      const field = state.field;
      const frame = state.framed?.frame;
      if (field) {
        dismissed.add(field);
      }
      const within = document.activeElement === host;
      closeMenu();
      if (within && !message.filled) {
        (field ?? frame)?.focus();
      }
    }
    return false;
  });

  const early = globalThis.tesseraFirst;
  if (early && early === deepActive()) {
    Object.assign(state, { field: early, invited: early, asked: true, clicked: true });
  }
  scan();
  runtime.sendMessage({ op: "pending" }).catch(() => {});
})();
