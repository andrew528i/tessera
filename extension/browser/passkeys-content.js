"use strict";

(() => {
  const extension = globalThis.browser ?? globalThis.chrome;
  const runtime = extension.runtime;
  const CHANNEL = "tessera-webauthn";
  const SHEET_WIDTH = 360;
  const SHEET_HEIGHT = { least: 120, most: 420 };
  const SETTLE_MILLIS = 400;
  document.querySelectorAll("tessera-passkey").forEach((left) => left.remove());
  const host = tesseraHost("tessera-passkey");
  const shadow = host.attachShadow({ mode: "closed" });
  const style = document.createElement("style");
  style.textContent = `
    :host { ${tesseraHostStyle()} inset: 16px 16px auto auto !important; }
    iframe { all: initial; display: block; width: ${SHEET_WIDTH}px; border: 0; border-radius: 12px; box-shadow: 0 8px 32px rgba(0, 0, 0, 0.3); color-scheme: normal; }
  `;
  shadow.append(style);
  const sheet = { frame: null, token: null, id: null, shownAt: 0 };

  function answer(id, values) {
    window.postMessage({ channel: CHANNEL, from: "tessera", id, ...values }, location.origin);
  }

  function close() {
    sheet.frame?.remove();
    host.remove();
    Object.assign(sheet, { frame: null, token: null, id: null, shownAt: 0 });
  }

  function open(token, id) {
    close();
    const frame = document.createElement("iframe");
    frame.src = `${runtime.getURL("sheet.html")}#${token}`;
    frame.title = "Tessera";
    frame.style.height = `${SHEET_HEIGHT.least}px`;
    frame.addEventListener("load", () => {
      sheet.shownAt = performance.now();
      frame.focus();
    });
    Object.assign(sheet, { frame, token, id, shownAt: 0 });
    shadow.append(frame);
    tesseraRaise(host);
  }

  async function visible(token) {
    if (token !== sheet.token || !sheet.shownAt) {
      return false;
    }
    const waited = performance.now() - sheet.shownAt;
    if (waited < SETTLE_MILLIS) {
      await new Promise((done) => setTimeout(done, SETTLE_MILLIS - waited));
    }
    return token === sheet.token && tesseraUncovered(sheet.frame, host, SHEET_WIDTH - 1, SHEET_HEIGHT.least - 1);
  }

  function framing(kind) {
    if (window.top === window) {
      return { crossOrigin: false };
    }
    let crossOrigin = false;
    for (let frame = window; frame !== window.top; ) {
      frame = frame.parent;
      try {
        crossOrigin ||= frame.location.origin !== location.origin;
      } catch {
        crossOrigin = true;
      }
    }
    const policy = document.permissionsPolicy ?? document.featurePolicy;
    const feature = kind === "create" ? "publickey-credentials-create" : "publickey-credentials-get";
    return { crossOrigin, allowed: policy ? policy.allowsFeature(feature) : null, activated: Boolean(navigator.userActivation?.isActive) };
  }

  runtime.sendMessage({ op: "passkey-reset" }).catch(() => {});

  addEventListener("message", async (event) => {
    const message = event.data;
    if (event.source !== window || message?.channel !== CHANNEL || message.from !== "page" || typeof message.id !== "string") {
      return;
    }
    answer(message.id, { ack: true });
    if (message.kind === "abort") {
      if (sheet.id === message.id) {
        close();
      }
      runtime.sendMessage({ op: "passkey-abort", id: message.id }).catch(() => {});
      return;
    }
    if (!["get", "create", "available"].includes(message.kind) || typeof message.request !== "string" || self.origin === "null") {
      answer(message.id, { fallback: true });
      return;
    }
    const reply = await runtime
      .sendMessage({ op: "passkey-request", id: message.id, kind: message.kind, request: message.request, mediation: message.mediation, ...framing(message.kind) })
      .catch(() => null);
    if (!reply) {
      answer(message.id, message.kind === "available" ? { available: false } : { fallback: true });
    } else if (reply.pending) {
      return;
    } else if (reply.waiting) {
      globalThis.tesseraRescan?.();
      globalThis.tesseraRefreshMenu?.();
    } else {
      answer(message.id, reply);
    }
  });

  runtime.onMessage.addListener((message, sender, reply) => {
    if (sender.id !== runtime.id) {
      return false;
    }
    if (message?.op === "passkey-check") {
      visible(message.token).then(reply, () => reply(false));
      return true;
    }
    if (message?.op === "passkey-open" && typeof message.token === "string" && window.top === window) {
      open(message.token, message.id);
      reply(true);
    } else if (message?.op === "passkey-done" && typeof message.id === "string") {
      const { credential, fallback, error } = message;
      if (!message.sheetOnly) {
        answer(message.id, credential ? { credential } : fallback ? { fallback: true } : { error: error ?? "not_allowed" });
      }
      if (sheet.id === message.id && !message.keep) {
        close();
      }
    } else if (message?.op === "passkey-close" && message.token === sheet.token) {
      close();
    } else if (message?.op === "passkey-size" && sheet.frame && message.token === sheet.token) {
      sheet.frame.style.height = `${Math.round(Math.min(SHEET_HEIGHT.most, Math.max(SHEET_HEIGHT.least, message.height)))}px`;
    }
    return false;
  });
})();
