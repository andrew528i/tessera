"use strict";

const HOST = "dev.panzer.tessera";
const CLEAR_SECONDS = 15;
const ANSWER_MILLIS = 12 * 1000;
const FIRST_ANSWER_MILLIS = 2 * 60 * 1000;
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

async function storedKey() {
  const { key } = await extension.storage.local.get("key");
  return typeof key === "string" && key.length >= 43 ? key : null;
}

async function pairingKey() {
  const known = await storedKey();
  return known ?? navigator.locks.request("tessera pairing key", async () => (await storedKey()) ?? newKey());
}

async function newKey() {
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
      timer = setTimeout(() => done({ error: "failed" }), message.op === "pair" ? FIRST_ANSWER_MILLIS : ANSWER_MILLIS);
    });
    return (await Promise.race([extension.runtime.sendNativeMessage(HOST, request), late])) ?? { error: "failed" };
  } catch {
    return { error: "missing" };
  } finally {
    clearTimeout(timer);
  }
}

async function inFrame(tabId, frameId, ...args) {
  try {
    const [frame] = await extension.scripting.executeScript({ target: { tabId, frameIds: [frameId] }, func: tesseraPage, args });
    return frame?.result;
  } catch {
    return undefined;
  }
}

function inPage(tabId, ...args) {
  return inFrame(tabId, 0, ...args);
}

const SETTLE_POLL_MILLIS = 150;
const SETTLE_MOST_MILLIS = 2000;

async function settled(read) {
  const deadline = Date.now() + SETTLE_MOST_MILLIS;
  let last = null;
  let steady = 0;
  while (Date.now() < deadline) {
    await new Promise((done) => setTimeout(done, SETTLE_POLL_MILLIS));
    const page = await read();
    if (!page) {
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

function settledPage(tabId, origin, opened) {
  return settled(async () => {
    const page = await inPage(tabId, "describe");
    return page?.origin === origin && page.opened === opened ? page : null;
  });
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

function fillRequest(origin, login, page, anchor) {
  const request = { op: "fill", origin, id: login.id, form: { ...page.form, phone_logins: phoneLike(login.username) }, code: Boolean(login.totp) };
  if (anchor !== null && anchor < page.form.fields.length) {
    request.anchor = anchor;
  }
  return request;
}

async function fillTab(tabId, origin, login, { anchor = null, opened = null, frameId = 0 } = {}) {
  const page = await inFrame(tabId, frameId, "describe");
  if (!page || page.origin !== origin || (opened && page.opened !== opened)) {
    return "changed";
  }
  const reply = await ask(fillRequest(origin, login, page, anchor));
  if (reply.error) {
    return reply.error;
  }
  const values = reply.ok?.values ?? [];
  if (!values.length) {
    const reason = reply.ok?.reason ?? "failed";
    return reason === "no_form" && (await needsPhone(origin, login, page)) ? "needs_phone" : reason;
  }
  if ((await inFrame(tabId, frameId, "fill", origin, page.signature, values)) !== true) {
    return "changed";
  }
  return values.some((value) => value.kind === "password") ? "filled" : "partly";
}
