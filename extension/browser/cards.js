"use strict";

const LATE_MILLIS = 4000;
const LATE_POLL_MILLIS = 300;
const TAKEN_MILLIS = 250;
const MOST_WRITES = 2;
const SPLIT_FIELDS = 3;
const pause = (millis) => new Promise((done) => setTimeout(done, millis));

async function everyFrame(tabId, func, args = [], frameIds = null) {
  try {
    const target = frameIds ? { tabId, frameIds } : { tabId, allFrames: true };
    return (await extension.scripting.executeScript({ target, func, args })).filter((found) => found?.result !== undefined && found.result !== null);
  } catch {
    return [];
  }
}

async function kinFrames(tabId, { frameId, origin }) {
  const nonce = crypto.randomUUID();
  const [others, [clicked]] = await Promise.all([everyFrame(tabId, tesseraFrameKin, [nonce, origin, false]), everyFrame(tabId, tesseraFrameKin, [nonce, origin, true], [frameId])]);
  if (!clicked?.result) {
    return [];
  }
  return [frameId, ...others.filter((found) => found.result && found.frameId !== frameId).map((found) => found.frameId)];
}

function joinPages(pages) {
  const single = pages.length === 1;
  const places = [];
  const joined = { signature: "", form: { fields: [], screen: pages[0].page.form.screen, buttons: pages[0].page.form.buttons, forms: single ? pages[0].page.form.forms : [], headings: [] }, places, typed: 0 };
  for (const { frameId, page } of pages) {
    const shift = places.length;
    const kept = page.form.fields.map((field, index) => index).filter((index) => !page.veiled[index]);
    for (const index of kept) {
      joined.form.fields.push(single ? page.form.fields[index] : { ...page.form.fields[index], group: 0 });
      places.push({ frameId, index, signature: page.signature, open: page.open[index], filled: page.filled[index], focused: page.form.fields[index].focused });
    }
    for (const { text: heading, at } of single ? page.form.headings : []) {
      const next = kept.findIndex((index) => index >= at);
      if (next >= 0) {
        joined.form.headings.push({ text: heading, at: shift + next });
      }
    }
    joined.signature += `${frameId}:${page.signature}:${kept.join()};`;
    joined.typed = Math.max(joined.typed, page.typed);
  }
  return joined;
}

async function cardForm(tabId, target, alone = false) {
  const frames = target.frameId === 0 || alone ? [target.frameId] : await kinFrames(tabId, target);
  const pages = await Promise.all(frames.map(async (frameId) => ({ frameId, page: await inFrame(tabId, frameId, "describe") })));
  const found = pages.filter(({ page }) => page?.origin === target.origin);
  const clicked = found.find(({ frameId }) => frameId === target.frameId);
  if (!clicked || (target.opened && target.opened !== clicked.page.opened)) {
    return null;
  }
  return { ...joinPages(found), opened: clicked.page.opened };
}

function cardRequest(target, card, form) {
  const request = { op: "fill_card", origin: target.origin, id: card.id, form: form.form };
  const clicked = form.places.findIndex((place) => place.frameId === target.frameId && place.index === target.anchor);
  const anchor = clicked >= 0 && target.anchor !== null ? clicked : form.places.findIndex((place) => place.filled);
  return anchor >= 0 ? { ...request, anchor } : request;
}

async function cardValues(target, card, form) {
  const reply = await ask(cardRequest(target, card, form));
  const values = (reply.ok?.values ?? []).map((value) => ({ role: "card_unknown", ...value }));
  const frameOf = (value) => form.places[value.index].frameId;
  const forms = [];
  for (const frameId of [...new Set(form.places.map((place) => place.frameId))].sort((left, right) => left - right)) {
    const roles = values.filter((value) => frameOf(value) === frameId && value.role.startsWith("card_")).map((value) => value.role);
    if (!forms.length || roles.some((role) => forms.at(-1).roles.has(role))) {
      forms.push({ frames: new Set(), roles: new Set() });
    }
    forms.at(-1).frames.add(frameId);
    roles.forEach((role) => forms.at(-1).roles.add(role));
  }
  const clicked = forms.find((found) => found.frames.has(target.frameId));
  return { ...reply, values: values.filter((value) => clicked?.frames.has(frameOf(value))) };
}

async function writeCard(tabId, target, form, values, writes) {
  const frames = new Map();
  for (const value of values) {
    const place = form.places[value.index];
    const batch = frames.get(place.frameId) ?? { signature: place.signature, values: [] };
    batch.values.push({ ...value, index: place.index });
    frames.set(place.frameId, batch);
    writes.set(value.role, (writes.get(value.role) ?? 0) + 1);
  }
  let written = true;
  for (const [frameId, batch] of frames) {
    written = (await inFrame(tabId, frameId, "fill", target.origin, batch.signature, batch.values)) === true && written;
  }
  return written;
}

async function fillCard(tabId, target, card, writes) {
  let form = await cardForm(tabId, target);
  if (!form) {
    return "changed";
  }
  target.opened = form.opened;
  let reply = await cardValues(target, card, form);
  if (reply.error) {
    return reply.error;
  }
  let values = reply.values;
  if (!values.length) {
    return reply.ok.reason ?? "failed";
  }
  const first = values.filter((value) => value.first);
  if (first.length && first.length < values.length) {
    if (!(await writeCard(tabId, target, form, first, writes))) {
      return "changed";
    }
    const later = { ...target, anchor: null };
    form = await settled(() => cardForm(tabId, later));
    if (!form) {
      return "changed";
    }
    reply = await cardValues(later, card, form);
    if (reply.error) {
      return reply.error;
    }
    values = reply.values.filter((value) => !value.first);
  }
  if (values.length && !(await writeCard(tabId, target, form, values, writes))) {
    return "changed";
  }
  return values.some((value) => value.role === "card_number") ? numberTaken(tabId, target, card, writes) : "filled";
}

async function numberTaken(tabId, target, card, writes) {
  const later = { ...target, anchor: null };
  for (let tries = 0; tries < MOST_WRITES; tries += 1) {
    await pause(TAKEN_MILLIS);
    const form = await cardForm(tabId, later);
    if (!form) {
      return "filled";
    }
    const refused = (await cardValues(later, card, form)).values.filter((value) => value.role === "card_number" && form.places[value.index].open);
    if (!refused.length) {
      return "filled";
    }
    if (tries + 1 < MOST_WRITES) {
      await writeCard(tabId, target, form, refused, writes);
    }
  }
  return "by_hand";
}

async function fillLateFields(tabId, target, card, writes, started) {
  const later = { ...target, anchor: null };
  let last = "";
  const deadline = Date.now() + LATE_MILLIS;
  while (Date.now() < deadline) {
    await pause(LATE_POLL_MILLIS);
    const form = await cardForm(tabId, later);
    if (!form || form.typed > started) {
      return;
    }
    const state = form.signature + form.places.map((place) => Number(place.open)).join("");
    if (state === last) {
      continue;
    }
    last = state;
    const expected = (role) => role.startsWith("card_") || target.frameId !== 0 || writes.has(role);
    const values = (await cardValues(later, card, form)).values.filter((value) => form.places[value.index].open && expected(value.role) && (writes.get(value.role) ?? 0) < MOST_WRITES);
    if (values.length && (await writeCard(tabId, target, form, values, writes))) {
      last = "";
    }
  }
}

function cardRole(role) {
  return Boolean(role && (role.startsWith("card_") || role.startsWith("billing_")));
}

async function clickedCardField(tabId, target) {
  for (const alone of [true, false]) {
    const form = await cardForm(tabId, target, alone);
    const at = form?.places.findIndex((place) => place.frameId === target.frameId && place.focused) ?? -1;
    if (at < 0) {
      return null;
    }
    const judged = await ask({ op: "judge", origin: target.origin, form: form.form });
    const role = judged.ok?.roles[at];
    if (cardRole(role)) {
      return { role, anchor: form.places[at].index, opened: form.opened };
    }
    if (form.places.length > SPLIT_FIELDS) {
      return null;
    }
  }
  return null;
}

async function framePlace(tabId) {
  const path = (await everyFrame(tabId, tesseraFramePath)).map((found) => found.result).filter((found) => found.box).sort((left, right) => left.depth - right.depth);
  if (!path.length || path.some((found, index) => found.depth !== index || !found.shown)) {
    return null;
  }
  return path.slice(1).reduce((sum, { box }) => ({ left: sum.left + box.left, top: sum.top + box.top }), { left: 0, top: 0 });
}

async function payingPage(tabId, origin) {
  const pages = (await everyFrame(tabId, tesseraPage, ["describe"])).map((found) => found.result);
  const fields = pages.flatMap((page, group) => page.form.fields.filter((field, index) => !page.veiled[index]).map((field) => ({ ...field, group }))).slice(0, 200);
  if (!fields.length) {
    return false;
  }
  const judged = await ask({ op: "judge", origin, form: { fields } });
  return Boolean(judged.ok?.roles.some((role) => role?.startsWith("card_")));
}
