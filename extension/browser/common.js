"use strict";

const HOST = "dev.panzer.tessera";
const CLEAR_SECONDS = 15;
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
  try {
    const request = message.op === "judge" ? message : { ...message, token: await pairingKey() };
    return (await extension.runtime.sendNativeMessage(HOST, request)) ?? { error: "failed" };
  } catch {
    return { error: "missing" };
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

async function fillTab(tabId, origin, login, { anchor = null, card = false } = {}) {
  const page = await inPage(tabId, "describe");
  if (!page || page.origin !== origin) {
    return "changed";
  }
  const request = card ? { op: "fill_card", origin, id: login.id, form: page.form } : { op: "fill", origin, id: login.id, form: page.form, code: Boolean(login.totp) };
  if (anchor !== null && anchor < page.form.fields.length) {
    request.anchor = anchor;
  }
  const reply = await ask(request);
  if (reply.error) {
    return reply.error;
  }
  if (!reply.ok?.values?.length) {
    return reply.ok?.reason ?? "failed";
  }
  if ((await inPage(tabId, "fill", origin, page.signature, reply.ok.values)) !== true) {
    return "changed";
  }
  return reply.ok.values.some((value) => value.kind === "password") ? "filled" : "partly";
}
