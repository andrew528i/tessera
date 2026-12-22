"use strict";

const HOST = "dev.panzer.tessera";
const CLEAR_SECONDS = 15;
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

async function ask(message) {
  try {
    return (await extension.runtime.sendNativeMessage(HOST, message)) ?? { error: "failed" };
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

async function fillTab(tabId, origin, id, { anchor = null, card = false } = {}) {
  const page = await inPage(tabId, "describe");
  if (!page || page.origin !== origin) {
    return "changed";
  }
  const request = { op: card ? "fill_card" : "fill", origin, id, form: page.form };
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
  return (await inPage(tabId, "fill", origin, page.signature, reply.ok.values)) === true ? "filled" : "changed";
}
