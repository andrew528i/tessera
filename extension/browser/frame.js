"use strict";

(() => {
  const runtime = (globalThis.browser ?? globalThis.chrome).runtime;
  const GESTURE_MILLIS = 1000;
  const LEAVE_MILLIS = 150;
  const state = { field: null, open: false, highlighted: false, pointed: -Infinity };

  function pageFillsIt() {
    try {
      for (let frame = window; frame !== window.top; frame = frame.parent) {
        if (frame.parent.location.origin !== location.origin) {
          return false;
        }
      }
      return true;
    } catch {
      return false;
    }
  }

  if (self.origin === "null" || pageFillsIt()) {
    return;
  }

  globalThis.tesseraRetireFrame?.();
  const life = new AbortController();
  const heard = { capture: true, signal: life.signal };
  const roots = new WeakSet();

  function send(message) {
    return runtime.sendMessage(message).catch(() => null);
  }

  async function ask(user) {
    const field = state.field;
    const { left, top, width, height } = field.getBoundingClientRect();
    const reply = await send({ op: "frame-field", user, box: { left, top, width, height } });
    if (reply?.opened && state.field !== field) {
      send({ op: "frame-dismiss" });
    }
  }

  function closed() {
    state.open = false;
    state.highlighted = false;
  }

  function focusedField() {
    let active = document.activeElement;
    while (active?.shadowRoot?.activeElement) {
      active = active.shadowRoot.activeElement;
    }
    return active;
  }

  addEventListener("pointerdown", (event) => {
    if (!event.isTrusted) {
      return;
    }
    globalThis.tesseraActed = Date.now();
    state.pointed = performance.now();
    if (state.field && event.composedPath()[0] === state.field && !state.open) {
      ask(true);
    }
  }, heard);

  function entered(event) {
    const path = event.composedPath();
    for (const root of path.filter((node) => node instanceof ShadowRoot && !roots.has(node))) {
      roots.add(root);
      root.addEventListener("focusin", entered, heard);
      root.addEventListener("focusout", departed, heard);
    }
    const target = path[0];
    if (target?.localName !== "input" || target === state.field) {
      return;
    }
    state.field = target;
    ask(performance.now() - state.pointed < GESTURE_MILLIS);
  }

  function departed() {
    const left = state.field;
    setTimeout(() => {
      if (state.field !== left || (document.hasFocus() && focusedField() === left)) {
        return;
      }
      state.field = null;
      if (state.open) {
        send({ op: "frame-left" });
      }
    }, LEAVE_MILLIS);
  }

  addEventListener("focusin", entered, heard);
  addEventListener("focusout", departed, heard);

  addEventListener("keydown", (event) => {
    if (event.isTrusted) {
      globalThis.tesseraActed = Date.now();
    }
    if (!event.isTrusted || !state.field || event.composedPath()[0] !== state.field || event.ctrlKey || event.metaKey || event.shiftKey) {
      return;
    }
    const arrow = event.key === "ArrowDown" || event.key === "ArrowUp";
    if (!state.open) {
      if (arrow) {
        ask(true);
      }
      return;
    }
    if (arrow || (event.key === "Enter" && state.highlighted)) {
      state.highlighted = true;
      send({ op: "frame-key", key: event.altKey && arrow ? "ArrowDown" : event.key });
    } else if (event.key === "Escape") {
      send({ op: "frame-dismiss" });
    } else {
      return;
    }
    event.preventDefault();
    event.stopImmediatePropagation();
  }, heard);

  addEventListener("input", (event) => {
    if (!event.isTrusted) {
      return;
    }
    globalThis.tesseraTyped = Date.now();
    globalThis.tesseraTypedFields ??= new WeakSet();
    globalThis.tesseraTypedFields.add(event.composedPath()[0]);
    if (state.open) {
      send({ op: "frame-dismiss" });
    }
  }, heard);

  globalThis.tesseraRetireFrame = () => life.abort();

  runtime.onMessage.addListener((message, sender) => {
    if (sender.id !== runtime.id) {
      return false;
    }
    if (message?.op === "frame-opened") {
      state.open = true;
    } else if (message?.op === "frame-closed") {
      closed();
    } else if (message?.op === "frame-highlight") {
      state.highlighted = true;
    }
    return false;
  });
})();
