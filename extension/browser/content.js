"use strict";

(() => {
  const extension = globalThis.browser ?? globalThis.chrome;
  const runtime = extension.runtime;
  const LOGIN_ROLES = new Set(["username", "password"]);
  const MENU_WIDTH = 320;
  const MENU_HEIGHT = { least: 96, most: 340 };
  const SETTLE_MILLIS = 400;
  const GESTURE_MILLIS = 1000;
  const MENU_ORIGIN = extension.runtime.getURL("").replace(/\/$/, "");
  const RETRY_MILLIS = 3000;
  const LIKELY = /pass|login|log-in|signin|sign-in|user|email|e-mail|mail|account|ident|phone|otp|one-time|2fa|code|card|cc-|cvc|cvv|csc|expir|логин|почт|пароль|карт|passwort|kennwort|benutzer|correo|contraseña|tarjeta|mot de passe|identifiant|carte|utente|carta|hasło|karta|senha|cartão|パスワード|メール|カード/i;
  const host = document.createElement("tessera-inline");
  const shadow = host.attachShadow({ mode: "closed" });
  const style = document.createElement("style");
  style.textContent = `
    :host { all: initial; position: fixed; inset: 0 auto auto 0; z-index: 2147483647; }
    iframe { all: initial; position: fixed; border: 0; border-radius: 12px; box-shadow: 0 6px 24px rgba(0, 0, 0, 0.26); color-scheme: normal; }
  `;
  shadow.append(style);
  const state = {
    elements: [],
    offers: new Map(),
    planned: [],
    field: null,
    menu: null,
    opening: false,
    token: null,
    shownAt: 0,
    scanning: false,
    again: false,
    signature: null,
    retry: false,
    retried: 0,
    locked: false,
    lockedOffered: false,
    invited: null,
    highlightFirst: false,
    highlighted: false,
    queued: [],
  };
  const gesture = { target: null, at: 0, tabbed: 0 };
  const dismissed = new WeakSet();
  const listening = new WeakSet();

  function offerFor(role, reply) {
    if (reply.locked) {
      return role?.startsWith("card_") ? "card" : LOGIN_ROLES.has(role) ? "login" : null;
    }
    if (LOGIN_ROLES.has(role)) {
      return reply.logins > 0 || reply.continued ? "login" : null;
    }
    if (role === "code") {
      return reply.continued?.totp || reply.codes ? "login" : null;
    }
    if (role && (role.startsWith("card_") || role.startsWith("billing_"))) {
      return reply.cards > 0 ? "card" : null;
    }
    return null;
  }

  function worthAsking(form) {
    return form.fields.some(
      (field) =>
        field.type === "password" ||
        field.type === "tel" ||
        field.inputmode === "tel" ||
        /username|webauthn|one-time-code|password|cc-|email|tel/.test(field.autocomplete) ||
        LIKELY.test([field.name, field.id, field.label, field.placeholder, field.aria_label].join(" ")),
    );
  }

  async function scan(force = false) {
    if (state.scanning) {
      state.again = true;
      return;
    }
    state.scanning = true;
    try {
      const page = tesseraPage("describe");
      if (page.signature === state.signature && !force) {
        return;
      }
      state.signature = page.signature;
      const elements = tesseraPage("elements");
      elements.forEach((element) => listen(element.ownerDocument));
      if (!page.form.fields.length || !worthAsking(page.form)) {
        state.planned = [];
        state.offers.clear();
        leave();
        return;
      }
      const reply = await runtime.sendMessage({ op: "inline", form: page.form });
      state.retry = Boolean(reply?.retry);
      state.retried = Date.now();
      state.locked = Boolean(reply?.locked);
      state.planned = (reply?.roles ?? []).map((role, index) => ({ index, role, offer: offerFor(role, reply) })).filter((plan) => plan.offer);
      remap(elements);
      const active = deepActive();
      if (active && state.offers.has(active)) {
        state.field = active;
        invite();
      } else if (state.field && !state.offers.has(state.field)) {
        leave();
      }
    } catch {
      state.offers.clear();
      state.signature = null;
    } finally {
      state.scanning = false;
      if (state.again) {
        state.again = false;
        scan();
      }
    }
  }

  function remap(elements) {
    state.elements = elements;
    state.offers = new Map(state.planned.filter((plan) => elements[plan.index]).map((plan) => [elements[plan.index], plan]));
  }

  function refresh() {
    if (tesseraPage("describe").signature !== state.signature) {
      return false;
    }
    remap(tesseraPage("elements"));
    return true;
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

  function place() {
    if (!state.field) {
      return;
    }
    if (!state.field.isConnected) {
      leave();
      return;
    }
    const box = frameBox(state.field);
    if (state.menu) {
      const left = Math.max(8, Math.min(box.left, innerWidth - MENU_WIDTH - 16));
      const below = box.bottom + 6;
      const height = parseInt(state.menu.style.height, 10);
      const x = `${Math.round(left)}px`;
      const y = `${Math.round(below + height > innerHeight - 8 && box.top > height + 8 ? box.top - height - 6 : below)}px`;
      if (state.menu.style.left !== x || state.menu.style.top !== y) {
        state.menu.style.left = x;
        state.menu.style.top = y;
      }
    }
  }

  function attach() {
    if (!host.isConnected) {
      document.documentElement.append(host);
    }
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

  function invite() {
    const field = state.field;
    const offer = state.offers.get(field);
    if (!offer || state.invited !== field || field.localName !== "input" || dismissed.has(field) || globalThis.tesseraFilledFields?.has(field) || state.menu) {
      return;
    }
    if (state.locked) {
      if (state.lockedOffered) {
        return;
      }
      state.lockedOffered = true;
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
      state.menu.remove();
      state.menu = null;
      state.token = null;
      state.shownAt = 0;
      state.highlightFirst = false;
      state.highlighted = false;
      state.queued = [];
      runtime.sendMessage({ op: "page-close" }).catch(() => {});
    }
  }

  async function openMenu(focus) {
    const offer = state.offers.get(state.field);
    if (focus) {
      state.highlightFirst = true;
    }
    if (!offer || state.menu || state.opening) {
      if (focus && state.menu) {
        steer("ArrowDown");
      }
      return;
    }
    state.opening = true;
    try {
      const token = crypto.randomUUID();
      const reply = await runtime.sendMessage({ op: "menu", token, anchor: offer.index, kind: offer.offer, role: offer.role });
      if (!reply?.ok || state.menu) {
        return;
      }
      state.token = token;
      const menu = document.createElement("iframe");
      menu.src = `${runtime.getURL("menu.html")}#${token}`;
      menu.title = "Tessera";
      menu.style.width = `${MENU_WIDTH}px`;
      menu.style.height = `${MENU_HEIGHT.least}px`;
      menu.addEventListener("load", () => {
        state.shownAt = performance.now();
        const queued = state.queued;
        state.queued = [];
        queued.forEach(tell);
        if (state.highlightFirst && !queued.length) {
          steer("ArrowDown");
        }
      });
      state.menu = menu;
      attach();
      shadow.append(menu);
      place();
      follow(menu);
    } finally {
      state.opening = false;
    }
  }

  function unobscured() {
    const menu = state.menu;
    if (!menu || document.visibilityState !== "visible") {
      return false;
    }
    for (let node = menu; node; node = node.parentElement ?? node.getRootNode().host) {
      const look = getComputedStyle(node);
      if (look.opacity !== "1" || look.visibility !== "visible" || look.display === "none" || (look.filter !== "none" && node !== menu)) {
        return false;
      }
      if (node === document.documentElement) {
        break;
      }
    }
    const box = menu.getBoundingClientRect();
    if (box.width < MENU_WIDTH - 1 || box.height < 60) {
      return false;
    }
    return [[0.5, 0.5], [0.2, 0.3], [0.8, 0.8]].every(([x, y]) => document.elementFromPoint(box.left + box.width * x, box.top + box.height * y) === host);
  }

  async function settledAndVisible(token) {
    if (!state.token || token !== state.token) {
      return false;
    }
    const waited = performance.now() - state.shownAt;
    if (waited < SETTLE_MILLIS) {
      await new Promise((done) => setTimeout(done, SETTLE_MILLIS - waited));
    }
    return token === state.token && unobscured();
  }

  function byUser(target) {
    const now = performance.now();
    if (now - gesture.tabbed < GESTURE_MILLIS) {
      return true;
    }
    if (target.ownerDocument?.defaultView?.navigator.userActivation?.isActive) {
      return true;
    }
    const pointed = gesture.target;
    return Boolean(pointed) && now - gesture.at < GESTURE_MILLIS && (pointed === target || [...(target.labels ?? [])].some((label) => label.contains(pointed)));
  }

  function focused(event) {
    const target = event.composedPath()[0];
    if (target === host) {
      return;
    }
    if (target?.localName !== "input" && target?.localName !== "select") {
      return;
    }
    if (state.field !== target) {
      closeMenu();
      state.highlightFirst = false;
    }
    state.field = target;
    state.invited = byUser(target) ? target : null;
    if (!state.offers.has(target) && state.planned.length) {
      refresh();
    }
    if (state.offers.has(target)) {
      invite();
    } else {
      scan(state.retry && Date.now() - state.retried > RETRY_MILLIS);
    }
  }

  function blurred(event) {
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

  function pointed(event) {
    if (!event.isTrusted) {
      return;
    }
    const target = event.composedPath()[0];
    if (target === host || event.composedPath().includes(host)) {
      return;
    }
    gesture.target = target;
    gesture.at = performance.now();
    if (state.menu && target !== state.field) {
      dismiss();
    }
    dismissed.delete(target);
    globalThis.tesseraFilledFields?.delete(target);
    if (target === state.field) {
      state.invited = target;
      invite();
    }
  }

  function pressed(event) {
    if (!event.isTrusted) {
      return;
    }
    if (event.key === "Tab") {
      gesture.tabbed = performance.now();
      return;
    }
    if (event.composedPath()[0] !== state.field) {
      return;
    }
    const plain = !event.ctrlKey && !event.metaKey && !event.shiftKey;
    const handled = (() => {
      if (event.altKey && event.key === "ArrowDown") {
        dismissed.delete(state.field);
        state.invited = state.field;
        openMenu(true);
        return true;
      }
      if (!state.menu || !plain || event.altKey) {
        return false;
      }
      if (event.key === "ArrowDown" || event.key === "ArrowUp") {
        steer(event.key);
        return true;
      }
      if (event.key === "Enter" && state.highlighted) {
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


  function typed(event) {
    if (event.isTrusted) {
      globalThis.tesseraTyped = performance.now();
    }
    if (event.isTrusted && event.composedPath()[0] === state.field && state.menu && state.field.type !== "password") {
      tell({ op: "menu-filter", text: state.field.value.slice(0, 200) });
    } else if (event.isTrusted && event.composedPath()[0] === state.field && state.menu) {
      dismiss();
    }
  }

  function listen(target) {
    if (listening.has(target)) {
      return;
    }
    listening.add(target);
    target.addEventListener("focusin", focused, true);
    target.addEventListener("focusout", blurred, true);
    if (target !== document || !globalThis.tesseraEarlyListening) {
      (target.defaultView ?? target).addEventListener("keydown", pressed, true);
      target.addEventListener("pointerdown", pointed, true);
    }
    target.addEventListener("input", typed, true);
  }

  globalThis.tesseraEarly = { keydown: pressed, pointerdown: pointed };
  globalThis.tesseraRescan = () => scan(true);
  listen(document);

  document.addEventListener(
    "load",
    (event) => {
      if (event.target?.localName === "iframe") {
        scan();
      }
    },
    true,
  );

  addEventListener("scroll", place, { capture: true, passive: true });
  addEventListener("resize", place, { passive: true });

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
  new MutationObserver((changes) => {
    if (state.menu && !host.isConnected) {
      attach();
    }
    if (state.menu) {
      place();
    }
    if (!changes.some(relevant)) {
      return;
    }
    clearTimeout(timer);
    first ||= Date.now();
    const delay = Date.now() - first > 2000 ? 0 : 400;
    timer = setTimeout(() => {
      first = 0;
      scan();
    }, delay);
  }).observe(document.documentElement, { childList: true, subtree: true, attributes: true, attributeFilter: ["type", "autocomplete", "style", "class", "hidden"] });

  runtime.onMessage.addListener((message, sender, reply) => {
    if (sender.id !== runtime.id) {
      return false;
    }
    if (message?.op === "check") {
      settledAndVisible(message.token).then(reply, () => reply(false));
      return true;
    }
    if (message?.op === "size" && state.menu && message.token === state.token) {
      state.menu.style.height = `${Math.round(Math.min(MENU_HEIGHT.most, Math.max(MENU_HEIGHT.least, message.height)))}px`;
      place();
    } else if (message?.op === "highlight" && state.menu && message.token === state.token) {
      state.highlighted = true;
    } else if (message?.op === "close") {
      const field = state.field;
      if (field) {
        dismissed.add(field);
      }
      closeMenu();
      if (!message.filled) {
        field?.focus();
      }
    }
    return false;
  });

  scan();
})();
