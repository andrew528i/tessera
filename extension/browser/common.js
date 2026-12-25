"use strict";

const HOST = "dev.panzer.tessera";
const CLEAR_SECONDS = 15;
const ANSWER_MILLIS = 12 * 1000;
const GUIDE = "https://github.com/andrew528i/tessera/blob/master/docs/browser.md";
const extension = globalThis.browser ?? globalThis.chrome;
const text = (name, ...values) => extension.i18n.getMessage(name, values);

function pageOrigin(url) {
  try {
    const parsed = new URL(url);
    return parsed.protocol === "https:" || parsed.protocol === "http:" ? parsed.origin : null;
  } catch {
    return null;
  }
}

function secureOrigin(origin) {
  const host = new URL(origin).hostname;
  return origin.startsWith("https:") || ["localhost", "127.0.0.1", "[::1]"].includes(host);
}

async function pairingKey() {
  const stored = await extension.storage.local.get("key");
  if (typeof stored.key === "string" && stored.key.length >= 43) {
    return stored.key;
  }
  const bytes = crypto.getRandomValues(new Uint8Array(32));
  const key = btoa(String.fromCharCode(...bytes)).replace(/\+/g, "-").replace(/\//g, "_").replace(/=+$/, "");
  await extension.storage.local.set({ key });
  return key;
}

async function browserName() {
  if (extension.runtime.getBrowserInfo) {
    return (await extension.runtime.getBrowserInfo()).name;
  }
  if (navigator.brave) {
    return "Brave";
  }
  const brands = navigator.userAgentData?.brands?.map((brand) => brand.brand).filter((brand) => !/not.a.brand|chromium/i.test(brand)) ?? [];
  return brands[0] ?? "Chromium";
}

async function ask(message) {
  let timer = 0;
  try {
    const request = message.op === "judge" ? message : { ...message, token: await pairingKey() };
    const late = new Promise((done) => {
      timer = setTimeout(() => done({ error: "failed" }), ANSWER_MILLIS);
    });
    return (await Promise.race([extension.runtime.sendNativeMessage(HOST, request), late])) ?? { error: "failed" };
  } catch {
    return { error: "missing" };
  } finally {
    clearTimeout(timer);
  }
}

async function inPage(tabId, ...args) {
  try {
    const [frame] = await extension.scripting.executeScript({ target: { tabId, frameIds: [0] }, func: tesseraPage, args });
    return frame?.result;
  } catch {
    return undefined;
  }
}

const SETTLE_POLL_MILLIS = 150;
const SETTLE_MOST_MILLIS = 2000;

async function settledPage(tabId, origin, document) {
  const deadline = Date.now() + SETTLE_MOST_MILLIS;
  let last = null;
  let steady = 0;
  while (Date.now() < deadline) {
    await new Promise((done) => setTimeout(done, SETTLE_POLL_MILLIS));
    const page = await inPage(tabId, "describe");
    if (!page || page.origin !== origin || page.document !== document) {
      return null;
    }
    steady = last && page.signature === last.signature ? steady + 1 : 0;
    last = page;
    if (steady >= 2) {
      break;
    }
  }
  return last;
}

function phoneLike(text) {
  return /^\+?[\d\s().-]{7,}$/.test(text ?? "") && (text.match(/\d/g) ?? []).length >= 7;
}

async function needsPhone(origin, login, page) {
  if (phoneLike(login.username)) {
    return false;
  }
  const judged = await ask({ op: "judge", origin, form: { ...page.form, phone_logins: true } });
  return Boolean(judged.ok?.roles.includes("username"));
}

function fillRequest(origin, login, page, anchor, card) {
  const form = card ? page.form : { ...page.form, phone_logins: phoneLike(login.username) };
  const request = card ? { op: "fill_card", origin, id: login.id, form } : { op: "fill", origin, id: login.id, form, code: Boolean(login.totp) };
  if (anchor !== null && anchor < page.form.fields.length) {
    request.anchor = anchor;
  }
  return request;
}

async function fillTab(tabId, origin, login, { anchor = null, card = false, document = null } = {}) {
  let page = await inPage(tabId, "describe");
  if (!page || page.origin !== origin || (document && page.document !== document)) {
    return "changed";
  }
  const reply = await ask(fillRequest(origin, login, page, anchor, card));
  if (reply.error) {
    return reply.error;
  }
  if (!reply.ok?.values?.length) {
    const reason = reply.ok?.reason ?? "failed";
    return reason === "no_form" && !card && (await needsPhone(origin, login, page)) ? "needs_phone" : reason;
  }
  let values = reply.ok.values;
  const first = values.filter((value) => value.first);
  if (first.length && first.length < values.length) {
    if ((await inPage(tabId, "fill", origin, page.signature, first)) !== true) {
      return "changed";
    }
    const settled = await settledPage(tabId, origin, page.document);
    if (!settled) {
      return "changed";
    }
    const again = await ask(fillRequest(origin, login, settled, null, card));
    if (again.error) {
      return again.error;
    }
    values = again.ok?.values ?? [];
    page = settled;
    values = values.filter((value) => !value.first);
  }
  if (values.length && (await inPage(tabId, "fill", origin, page.signature, values)) !== true) {
    return "changed";
  }
  return reply.ok.values.some((value) => value.kind === "password") ? "filled" : "partly";
}
