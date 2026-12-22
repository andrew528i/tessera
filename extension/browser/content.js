"use strict";

(() => {
  const runtime = (globalThis.browser ?? globalThis.chrome).runtime;
  const LOGIN_ROLES = new Set(["username", "password"]);
  const MENU_WIDTH = 320;
  const ROW = 46;
  const HEADER = 40;
  const SETTLE_MILLIS = 400;
  const host = document.createElement("tessera-inline");
  const shadow = host.attachShadow({ mode: "closed" });
  const style = document.createElement("style");
  style.textContent = `
    :host { all: initial; position: fixed; inset: 0 auto auto 0; z-index: 2147483647; }
    button { all: initial; position: fixed; display: grid; place-items: center; width: 22px; height: 22px; border-radius: 6px; cursor: pointer; }
    button:hover, button:focus-visible { background: rgba(127, 127, 127, 0.18); }
    button:focus-visible { outline: 2px solid #3d8bfd; }
    svg { width: 16px; height: 16px; }
    iframe { all: initial; position: fixed; border: 0; border-radius: 12px; box-shadow: 0 8px 28px rgba(0, 0, 0, 0.28); color-scheme: normal; }
  `;
  const button = document.createElement("button");
  button.type = "button";
  button.setAttribute("aria-label", (globalThis.browser ?? globalThis.chrome).i18n.getMessage("inlineButton"));
  button.innerHTML =
    '<svg viewBox="0 0 96 96" aria-hidden="true"><rect x="4" y="4" width="40" height="40" rx="9" fill="#c5cbd3"/><rect x="52" y="4" width="40" height="40" rx="9" fill="#3d8bfd"/><rect x="4" y="52" width="40" height="40" rx="9" fill="#8c919a"/><rect x="52" y="52" width="40" height="40" rx="9" fill="#c5cbd3"/></svg>';
  shadow.append(style);
  const state = { elements: [], offers: new Map(), field: null, menu: null, token: null, shownAt: 0, scanning: false, again: false, signature: null, retry: false, planned: [], counts: { login: 0, card: 0 } };
  const listening = new WeakSet();

  function offerFor(role, reply) {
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
      if (!page.form.fields.length) {
        state.offers.clear();
        hideButton();
        return;
      }
      const reply = await runtime.sendMessage({ op: "inline", form: page.form });
      state.retry = Boolean(reply?.retry);
      state.counts = { login: Math.max(reply?.logins ?? 0, reply?.continued ? 1 : 0), card: reply?.cards ?? 0 };
      state.planned = (reply?.roles ?? []).map((role, index) => ({ index, role, offer: offerFor(role, reply) })).filter((plan) => plan.offer);
      remap(elements);
      const active = deepActive();
      if (active && state.offers.has(active)) {
        showButton(active);
      } else if (state.field && !state.offers.has(state.field)) {
        hideButton();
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
    const page = tesseraPage("describe");
    if (page.signature !== state.signature) {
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

  function place() {
    if (!state.field) {
      return;
    }
    const box = frameBox(state.field);
    button.style.left = `${Math.round(box.right - 28)}px`;
    button.style.top = `${Math.round(box.top + (box.height - 22) / 2)}px`;
    if (state.menu) {
      const left = Math.max(8, Math.min(box.left, innerWidth - MENU_WIDTH - 8));
      const below = box.bottom + 4;
      const height = parseInt(state.menu.style.height, 10);
      state.menu.style.left = `${Math.round(left)}px`;
      state.menu.style.top = `${Math.round(below + height > innerHeight && box.top > height ? box.top - height - 4 : below)}px`;
    }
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

  function attach() {
    if (!host.isConnected) {
      document.documentElement.append(host);
    }
  }

  function showButton(field) {
    state.field = field;
    attach();
    if (!button.isConnected) {
      shadow.append(button);
    }
    place();
  }

  function hideButton() {
    closeMenu();
    state.field = null;
    button.remove();
  }

  function closeMenu() {
    if (state.menu) {
      state.menu.remove();
      state.menu = null;
      state.token = null;
      runtime.sendMessage({ op: "page-close" }).catch(() => {});
    }
  }

  async function openMenu(focus) {
    const offer = state.offers.get(state.field);
    if (!offer || state.menu) {
      return;
    }
    const token = crypto.randomUUID();
    const reply = await runtime.sendMessage({ op: "menu", token, anchor: offer.index, kind: offer.offer, role: offer.role });
    if (!reply?.ok) {
      return;
    }
    state.token = token;
    const menu = document.createElement("iframe");
    menu.src = `${runtime.getURL("menu.html")}#${token}`;
    menu.title = "Tessera";
    menu.style.width = `${MENU_WIDTH}px`;
    menu.style.height = `${HEADER + ROW * Math.min(Math.max(state.counts[offer.offer], 1), 4)}px`;
    menu.addEventListener("load", () => {
      state.shownAt = performance.now();
      if (focus) {
        menu.focus();
      }
    });
    state.menu = menu;
    shadow.append(menu);
    place();
  }

  function unobscured() {
    const menu = state.menu;
    if (!menu || performance.now() - state.shownAt < SETTLE_MILLIS || document.visibilityState !== "visible") {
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

  button.addEventListener("pointerdown", (event) => event.preventDefault());
  button.addEventListener("click", (event) => {
    if (!event.isTrusted) {
      return;
    }
    if (state.menu) {
      closeMenu();
    } else {
      openMenu(false);
    }
  });

  function focused(event) {
    const target = event.composedPath()[0];
    if (target === host) {
      return;
    }
    if (!state.offers.has(target) && (target?.localName === "input" || target?.localName === "select") && state.planned.length) {
      refresh();
    }
    if (state.offers.has(target)) {
      if (state.field !== target) {
        closeMenu();
      }
      showButton(target);
    } else if (target?.localName === "input" || target?.localName === "select") {
      hideButton();
      scan(state.retry);
    }
  }

  function pressed(event) {
    if (!event.isTrusted || event.composedPath()[0] !== state.field) {
      return;
    }
    if (event.altKey && event.key === "ArrowDown") {
      event.preventDefault();
      openMenu(true);
    } else if (event.key === "Escape" && state.menu) {
      event.preventDefault();
      closeMenu();
    }
  }

  function listen(target) {
    if (listening.has(target)) {
      return;
    }
    listening.add(target);
    target.addEventListener("focusin", focused, true);
    target.addEventListener("keydown", pressed, true);
  }

  listen(document);

  document.addEventListener(
    "pointerdown",
    (event) => {
      if (state.menu && event.composedPath()[0] !== host && !event.composedPath().includes(host)) {
        closeMenu();
      }
    },
    true,
  );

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

  let timer = 0;
  new MutationObserver((changes) => {
    if ((state.field || state.menu) && !host.isConnected) {
      attach();
    }
    if (changes.every((change) => change.target === host || host.contains(change.target))) {
      return;
    }
    if (!timer) {
      timer = setTimeout(() => {
        timer = 0;
        scan();
      }, 500);
    }
  }).observe(document.documentElement, { childList: true, subtree: true, attributes: true, attributeFilter: ["type", "autocomplete", "style", "class", "hidden"] });

  runtime.onMessage.addListener((message, sender, reply) => {
    if (sender.id !== runtime.id) {
      return false;
    }
    if (message?.op === "check") {
      reply(Boolean(state.token) && message.token === state.token && unobscured());
    } else if (message?.op === "close") {
      closeMenu();
      state.field?.focus();
    }
    return false;
  });

  scan();
})();
