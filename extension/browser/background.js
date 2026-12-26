"use strict";

if (typeof importScripts === "function") {
  importScripts("page.js", "common.js", "cards.js", "passkeys.js");
}

const REMEMBER_MILLIS = 5 * 60 * 1000;
const TOP_READY_MILLIS = 3000;
const TOP_POLL_MILLIS = 200;
const MENU = extension.runtime.getURL("menu.html");
const POPUP = extension.runtime.getURL("popup.html");
const LOGIN_ROLES = new Set(["username", "password", "new_password", "code"]);
const PROMPT_MILLIS = 2 * 60 * 1000;
const QUESTIONS = new Set(["save", "either", "update", "locked"]);
const AWAY_MILLIS = 8000;
const AWAY_POLL_MILLIS = 500;
const AWAY = new Set(["not_running", "failed"]);
const OLDER = new Set(["invalid", "outdated"]);
const FOLLOW_MILLIS = 20 * 1000;
const HELD_MILLIS = 30 * 1000;
const clearing = new Map();
const submissions = new Map();

async function session(name, tabId) {
  const key = `${name}:${tabId}`;
  return (await extension.storage.session.get(key))[key] ?? null;
}

async function keep(name, tabId, value) {
  const key = `${name}:${tabId}`;
  if (value === null) {
    await extension.storage.session.remove(key);
  } else {
    await extension.storage.session.set({ [key]: value });
    if (!(await extension.tabs.get(tabId).catch(() => null))) {
      await extension.storage.session.remove(key);
    }
  }
}

function fromPage(sender) {
  return sender.id === extension.runtime.id && sender.tab && sender.frameId === 0 && pageOrigin(sender.url) !== null;
}

function fromMenu(sender) {
  if (sender.id !== extension.runtime.id || !sender.tab || typeof sender.url !== "string") {
    return false;
  }
  const url = new URL(sender.url);
  return url.protocol === new URL(MENU).protocol && url.pathname === "/menu.html";
}

function fromPopup(sender) {
  return sender.id === extension.runtime.id && !sender.tab && sender.url === POPUP;
}

async function signIn(tabId) {
  const record = await session("signin", tabId);
  return record && Date.now() - record.at < REMEMBER_MILLIS ? record : null;
}

async function remember(tabId, origin, login, partial) {
  await keep("coded", tabId, null);
  const entry = { id: login.id, username: login.username || null, totp: Boolean(login.totp), partial };
  const typed = entry.username ? null : await signIn(tabId);
  const { name = null, opened = null } = typed?.origin === origin ? typed : {};
  await keep("signin", tabId, { origin, entry, name, opened, at: Date.now() });
}

async function rememberName(tabId, origin, name, opened) {
  const { entry = null } = (await signIn(tabId)) ?? {};
  const same = entry?.username?.toLowerCase() === name.toLowerCase();
  await keep("signin", tabId, { origin, entry: same ? entry : null, name, opened, at: Date.now() });
}

async function forgetName(tabId, opened) {
  const record = await signIn(tabId);
  if (record?.name && record.opened !== opened) {
    await keep("signin", tabId, record.entry ? { ...record, name: null } : null);
  }
}

function phoneFirst(logins, phone) {
  return phone ? [...logins].sort((left, right) => phoneLike(right.username) - phoneLike(left.username)) : logins;
}

function blankPage(origin) {
  return { origin, logins: [], cards: [], continued: null, partial: false };
}

async function keepPage(tabId, page) {
  const tab = await extension.tabs.get(tabId).catch(() => null);
  if (tab && pageOrigin(tab.url) === page.origin) {
    await keep("page", tabId, page);
  }
}

async function inline({ form, opened, signature }, sender) {
  const tabId = sender.tab.id;
  const origin = pageOrigin(sender.url);
  const record = await signIn(tabId);
  const memory = record?.entry ? { ...record.entry, origin: record.origin } : null;
  const phoneField = form.fields.some((field) => field.type === "tel" || field.inputmode === "tel");
  const early = phoneField ? await ask({ op: "logins", origin }) : null;
  const phoneLogins = Boolean(early?.ok?.some((login) => phoneLike(login.username)));
  const judged = await ask({ op: "judge", origin, form: { ...form, phone_logins: phoneLogins }, ...(memory ? { previous: memory.origin } : {}) });
  if (judged.error) {
    await keepPage(tabId, blankPage(origin));
    return { roles: form.fields.map((field) => (field.type === "password" ? "password" : null)), problem: judged.error, retry: true };
  }
  const roles = judged.ok.roles;
  if (roles.includes("username") || judged.ok.sign_ups.length) {
    inTurn(tabId, () => forgetName(tabId, opened));
  }
  const wantsLogin = roles.some((role) => LOGIN_ROLES.has(role));
  const wantsCard = secureOrigin(origin) && roles.some(cardRole);
  if (!wantsLogin && !wantsCard) {
    return { roles: roles.map((role) => (cardRole(role) ? null : role)) };
  }
  const logins = wantsLogin ? (early ?? (await ask({ op: "logins", origin }))) : { ok: [] };
  const cards = wantsCard ? await ask({ op: "cards" }) : { ok: [] };
  const failure = logins.error ?? cards.error;
  if (failure === "locked") {
    await keepPage(tabId, { ...blankPage(origin), locked: true });
    const offered = (role) => LOGIN_ROLES.has(role) || (wantsCard && Boolean(role?.startsWith("card_")));
    return { roles: roles.map((role) => (offered(role) ? role : null)), locked: true, retry: true };
  }
  if (failure) {
    await keepPage(tabId, blankPage(origin));
    const offered = (role) => LOGIN_ROLES.has(role) || (wantsCard && Boolean(role?.startsWith("card_")));
    return { roles: roles.map((role) => (offered(role) ? role : null)), problem: failure, retry: true };
  }
  const passkeys = wantsLogin ? ((await conditionalPasskeys(tabId, origin))?.passkeys.length ?? 0) : 0;
  const continued = memory && judged.ok.continues ? logins.ok.find((login) => login.id === memory.id) : undefined;
  await keepPage(tabId, { origin, logins: phoneFirst(logins.ok, phoneLogins), phone: phoneLogins, cards: cards.ok, continued: continued?.id ?? null, partial: Boolean(memory?.partial) });
  const codes = logins.ok.filter((login) => login.totp);
  const target = continued ? (continued.totp ? continued : null) : codes.length === 1 ? codes[0] : null;
  const done = await session("coded", tabId);
  const coding = Boolean(judged.ok.sure_code && target && !(done && done.origin === origin && done.id === target.id && Date.now() - done.at < REMEMBER_MILLIS));
  if (coding) {
    await keep("coded", tabId, { origin, id: target.id, at: Date.now() });
    autoCode(tabId, origin, { opened, signature, form, codes: roles.flatMap((role, index) => (role === "code" ? [index] : [])) }, target).catch(() => {});
  }
  return {
    coding,
    generate: roles.includes("new_password"),
    roles: roles.map((role) => (cardRole(role) && !wantsCard ? null : role)),
    logins: logins.ok.length + passkeys,
    codes: logins.ok.some((login) => login.totp),
    cards: cards.ok.length,
    never: await neverFor(origin),
    continued: continued ? { totp: continued.totp } : null,
  };
}

async function putCode(tabId, origin, page, login) {
  const reply = await ask(fillRequest(origin, login, page, null));
  const values = (reply.ok?.values ?? []).filter((value) => page.codes.includes(value.index));
  if (values.length !== page.codes.length) {
    return false;
  }
  return (await inPage(tabId, "untouched", origin, page.signature, page.codes)) === true && (await inPage(tabId, "fill", origin, page.signature, values)) === true;
}

async function settledCode(tabId, origin, opened) {
  const page = await settledPage(tabId, origin, opened);
  const judged = page && (await ask({ op: "judge", origin, form: page.form }));
  return judged?.ok?.sure_code ? { ...page, codes: judged.ok.roles.flatMap((role, index) => (role === "code" ? [index] : [])) } : null;
}

async function autoCode(tabId, origin, started, login) {
  const tell = () => {
    ask({ op: "used", id: login.id });
    extension.tabs.sendMessage(tabId, { op: "code-filled", title: login.title || new URL(origin).host, username: login.username ?? "" }, { frameId: 0 }).catch(() => {});
  };
  const at = await putCode(tabId, origin, started, login);
  if (at) {
    tell();
  }
  const settled = await settledCode(tabId, origin, started.opened);
  if (settled && (await putCode(tabId, origin, settled, login)) && !at) {
    tell();
  }
}

async function fillGenerated(tabId, origin, password, opened) {
  const page = await inPage(tabId, "describe");
  if (!page || page.origin !== origin || page.opened !== opened) {
    return "changed";
  }
  const judged = await ask({ op: "judge", origin, form: page.form });
  if (judged.error) {
    return judged.error;
  }
  const roles = judged.ok.roles;
  const values = roles.flatMap((role, index) => (role === "new_password" ? [{ index, kind: "password", value: password }] : []));
  if (!values.length) {
    return "no_form";
  }
  const typed = async (index) => (index >= 0 ? ((await inPage(tabId, "read", origin, page.signature, [index])) || [])[0] || null : null);
  const username = (await typed(judged.ok.sign_ups[0] ?? roles.indexOf("username")))?.trim() || null;
  const kept = await ask({ op: "keep_generated", origin, password });
  const older = OLDER.has(kept.error);
  if (kept.error && !older) {
    return kept.error;
  }
  const made = older ? await ask({ op: "save", origin, save: { username, password, signup: true }, as_new: true }) : null;
  if (made?.error) {
    return made.error;
  }
  if ((await inPage(tabId, "fill", origin, page.signature, values)) !== true) {
    return "changed";
  }
  const current = await typed(roles.indexOf("password"));
  if (made) {
    await announce(tabId, origin, { kind: made.ok.outcome, title: made.ok.title, username: username ?? "", saved: made.ok.id });
  } else if (!roles.includes("password")) {
    await decide(tabId, origin, { username, password, signup: true });
  } else if (current) {
    await decide(tabId, origin, { username: null, password, current, changing: true });
  }
  return "filled";
}

async function fillAgain(tabId, origin, login, frameId, started) {
  const filled = await inFrame(tabId, frameId, "describe");
  if (filled?.origin !== origin) {
    return;
  }
  for (const deadline = Date.now() + LATE_MILLIS; Date.now() < deadline; ) {
    await pause(LATE_POLL_MILLIS);
    const page = await inFrame(tabId, frameId, "describe");
    if (page?.signature !== filled.signature || Math.max(page.typed, page.acted) > started) {
      return;
    }
    if (page.open.some((open, index) => open && filled.filled[index])) {
      await fillTab(tabId, origin, login, { opened: filled.opened, frameId });
      return;
    }
  }
}

async function sameSite(origin, previous) {
  const judged = await ask({ op: "judge", origin, form: { fields: [] }, previous });
  return Boolean(judged.ok?.continues);
}

async function withdraw(tabId, username) {
  const shown = await session("prompt", tabId);
  if (shown && QUESTIONS.has(shown.kind) && (!username || !shown.username || shown.username.toLowerCase() === username.toLowerCase())) {
    await keep("prompt", tabId, null);
    extension.tabs.sendMessage(tabId, { op: "prompt-gone", id: shown.id }, { frameId: 0 }).catch(() => {});
  }
}

async function neverFor(origin) {
  const { never = [] } = await extension.storage.local.get("never");
  return never.includes(new URL(origin).host);
}

function stillAsked(tabId, id) {
  return extension.tabs.sendMessage(tabId, { op: "prompt-open", id }, { frameId: 0 }).then((open) => open === true, () => false);
}

async function announce(tabId, origin, value, answers = null) {
  const shown = { failed: false, ...value, answers, id: crypto.randomUUID(), origin, host: new URL(origin).host, at: Date.now() };
  const open = await session("prompt", tabId);
  if (open && open.id !== answers && QUESTIONS.has(open.kind) && !QUESTIONS.has(shown.kind) && (Date.now() - (open.again ?? open.at) < PROMPT_MILLIS || (await stillAsked(tabId, open.id)))) {
    showPrompt(tabId, shown);
    return;
  }
  await keep("prompt", tabId, shown);
  showPrompt(tabId, shown);
  forgetLater(tabId, shown.id);
}

function forgetLater(tabId, id) {
  setTimeout(async () => {
    const kept = await session("prompt", tabId);
    if (kept?.id !== id || Date.now() - (kept.again ?? kept.at) < PROMPT_MILLIS) {
      return;
    }
    if (await stillAsked(tabId, id)) {
      forgetLater(tabId, id);
    } else {
      await keep("prompt", tabId, null);
    }
  }, PROMPT_MILLIS);
}

function showPrompt(tabId, shown) {
  const { save, next, again, ...visible } = shown;
  extension.tabs.sendMessage(tabId, { ...visible, op: "prompt", prompt: visible.kind }, { frameId: 0 }).catch(() => {});
}

function inTurn(tabId, run) {
  const running = (submissions.get(tabId) ?? Promise.resolve()).then(run).catch(() => null);
  submissions.set(tabId, running);
  running.finally(() => {
    if (submissions.get(tabId) === running) {
      submissions.delete(tabId);
      updateWhenSettled().catch(() => {});
    }
  });
  return running;
}

function submitted(message, sender) {
  return inTurn(sender.tab.id, () => judgeSubmission(message, sender));
}

async function askPatiently(request) {
  const until = Date.now() + AWAY_MILLIS;
  let reply = await ask(request);
  while (AWAY.has(reply.error) && Date.now() < until) {
    await pause(AWAY_POLL_MILLIS);
    reply = await ask(request);
  }
  return reply;
}

async function judgeSubmission(message, sender) {
  const tabId = sender.tab.id;
  const origin = pageOrigin(sender.url);
  if (!message.form || !Array.isArray(message.values) || (await neverFor(origin))) {
    return null;
  }
  const judged = await askPatiently({ op: "judge", origin, form: message.form });
  if (judged.error) {
    return null;
  }
  const value = (index) => (index >= 0 && typeof message.values[index] === "string" ? message.values[index] : "");
  const roles = judged.ok.roles;
  const first = (role) => value(roles.findIndex((found, index) => found === role && value(index)));
  const typedName = (first("username") || value(judged.ok.sign_ups.find((index) => value(index)) ?? -1)).trim();
  const [password, fresh] = [first("password"), first("new_password")];
  if (!password && !fresh) {
    if (typedName) {
      await rememberName(tabId, origin, typedName, message.opened);
    }
    return null;
  }
  const record = typedName ? null : await signIn(tabId);
  const earlier = record && (await sameSite(origin, record.origin)) ? record : null;
  const known = (earlier?.entry && password ? earlier.entry.username : null) ?? earlier?.name ?? null;
  const save = fresh && password
    ? { username: typedName || null, password: fresh, current: password, changing: true }
    : { username: typedName || known || null, password: fresh || password, signup: Boolean(fresh) };
  if (message.held) {
    await keep("held", tabId, { origin, save, known, at: Date.now() });
    return null;
  }
  await keep("held", tabId, null);
  await decide(tabId, origin, save, { known });
  return null;
}

function released(tabId, wanted) {
  return inTurn(tabId, () => judgeHeld(tabId, wanted));
}

async function judgeHeld(tabId, wanted) {
  const held = await session("held", tabId);
  await keep("held", tabId, null);
  if (wanted && held && Date.now() - held.at < HELD_MILLIS) {
    await decide(tabId, held.origin, held.save, held);
  }
  return null;
}

function differing(found, save) {
  const username = save.username ?? "";
  return { kind: save.signup && !username ? "either" : "update", entry: found.entry, title: found.title, username: found.username || username, save };
}

async function decide(tabId, origin, save, { known = null, answers = null } = {}) {
  const username = save.username ?? "";
  const checked = await askPatiently({ op: "save_check", origin, save });
  const found = checked.ok;
  if (checked.error === "locked") {
    await announce(tabId, origin, { kind: "locked", username, save, known }, answers);
    return;
  }
  if (!found) {
    return;
  }
  if (save.changing && !found.entry) {
    await decide(tabId, origin, { ...save, username: save.username ?? known, changing: false, current: null }, { answers });
    return;
  }
  if (found.entry && !found.same) {
    await announce(tabId, origin, differing(found, save), answers);
  } else if (save.signup) {
    await withdraw(tabId, username);
    await store(tabId, origin, { kind: "save", username, save, id: answers });
  } else if (found.entry) {
    await withdraw(tabId, username);
  } else if (username) {
    await announce(tabId, origin, { kind: "save", username, save }, answers);
  }
}

async function put(request) {
  const reply = await ask(request);
  const { unless_known: guarded, ...plain } = request;
  return guarded && OLDER.has(reply.error) ? ask(plain) : reply;
}

async function store(tabId, origin, question, update, again = false) {
  const { save, username } = question;
  const checked = update || question.asNew ? {} : await ask({ op: "save_check", origin, save });
  const found = checked.ok;
  if (found?.entry && found.same && (found.username || !username)) {
    await settleQuestion(tabId, question.id);
    return;
  }
  if (found?.entry && !found.same) {
    await announce(tabId, origin, differing(found, save), question.id);
    return;
  }
  const how = update ? { update } : question.asNew ? { as_new: true } : found?.entry ? {} : { as_new: true, unless_known: true };
  const reply = checked.error ? checked : await put({ op: "save", origin, save, ...how });
  if (reply.error === "changed_meanwhile" && how.unless_known && !again) {
    await store(tabId, origin, question, update, true);
    return;
  }
  const say = (value) => announce(tabId, origin, value, question.id ?? null);
  if (reply.error === "locked") {
    await say({ kind: "locked", username, save, next: { question, update } });
  } else if (reply.error) {
    await say({ ...question, failed: true });
  } else if (reply.ok.outcome !== "unchanged") {
    await say({ kind: reply.ok.outcome, title: reply.ok.title, username, saved: reply.ok.outcome === "created" ? reply.ok.id : null });
  } else {
    await settleQuestion(tabId, question.id);
  }
}

async function settleQuestion(tabId, id) {
  if (id && (await session("prompt", tabId))?.id === id) {
    await keep("prompt", tabId, null);
  }
}

async function retried(message, sender) {
  const tabId = sender.tab.id;
  const shown = await session("prompt", tabId);
  if (!shown || shown.id !== message.id || shown.kind !== "locked" || (await ask({ op: "state" })).error) {
    return null;
  }
  if (shown.next) {
    await store(tabId, shown.origin, { ...shown.next.question, id: shown.id }, shown.next.update);
  } else {
    await decide(tabId, shown.origin, shown.save, { known: shown.known, answers: shown.id });
    await settleQuestion(tabId, shown.id);
  }
  return { done: true };
}

async function pending(sender) {
  const tabId = sender.tab.id;
  await released(tabId, true);
  const shown = await session("prompt", tabId);
  if (!shown || Date.now() - shown.at > PROMPT_MILLIS || (shown.seen && !QUESTIONS.has(shown.kind))) {
    await keep("prompt", tabId, null);
    return null;
  }
  if (Date.now() - shown.at < FOLLOW_MILLIS || (await sameSite(pageOrigin(sender.url), shown.origin))) {
    await keep("prompt", tabId, { ...shown, again: Date.now() });
    forgetLater(tabId, shown.id);
    showPrompt(tabId, shown);
  }
  return null;
}

async function seen(message, sender) {
  const shown = await session("prompt", sender.tab.id);
  if (shown && shown.id === message.id && !shown.seen) {
    await keep("prompt", sender.tab.id, { ...shown, seen: true });
  }
  return null;
}

async function answered(message, sender) {
  const tabId = sender.tab.id;
  const shown = await session("prompt", tabId);
  if (!shown || shown.id !== message.id) {
    return null;
  }
  if (!["save", "update", "unlock"].includes(message.answer)) {
    await keep("prompt", tabId, null);
  }
  if (message.answer === "save" && shown.kind === "save") {
    await store(tabId, shown.origin, shown);
  } else if (message.answer === "save" && shown.kind === "either") {
    await store(tabId, shown.origin, { ...shown, kind: "save", username: "", asNew: true });
  } else if (message.answer === "update" && (shown.kind === "update" || shown.kind === "either")) {
    await store(tabId, shown.origin, shown, shown.entry);
  } else if (message.answer === "never" && shown.kind === "save") {
    const { never = [] } = await extension.storage.local.get("never");
    await extension.storage.local.set({ never: [...new Set([...never, shown.host])] });
  } else if (message.answer === "unlock" && shown.kind === "locked") {
    return ask({ op: "unlock" });
  } else if (message.answer === "undo" && shown.saved) {
    if ((await ask({ op: "unsave", id: shown.saved })).error) {
      await announce(tabId, shown.origin, { ...shown, failed: true });
    }
  }
  return null;
}

async function visible(tabId, token) {
  try {
    return (await extension.tabs.sendMessage(tabId, { op: "check", token }, { frameId: 0 })) === true;
  } catch {
    return false;
  }
}

async function dropMenu(tabId, token) {
  const menu = await session("menu", tabId);
  if (menu && (!token || menu.token === token)) {
    await keep("menu", tabId, null);
    tellFrame(tabId, menu, { op: "frame-closed" });
  }
  return null;
}

function tellFrame(tabId, menu, message) {
  if (menu.frame) {
    extension.tabs.sendMessage(tabId, message, { frameId: menu.frame.frameId }).catch(() => {});
  }
}

async function close(tabId, token, filled = false) {
  await dropMenu(tabId, token);
  extension.tabs.sendMessage(tabId, { op: "close", token, filled }, { frameId: 0 }).catch(() => {});
}

async function choose(message, sender) {
  const tabId = sender.tab.id;
  const menu = await session("menu", tabId);
  const page = await session("page", tabId);
  if (!menu || menu.token !== message.token || !page) {
    return { error: "changed" };
  }
  if (!(await visible(tabId, menu.token))) {
    return { error: "hidden" };
  }
  const tab = await extension.tabs.get(tabId);
  if (pageOrigin(tab.url) !== page.origin) {
    await close(tabId, menu.token);
    return { error: "changed" };
  }
  if (menu.kind === "generate") {
    const outcome = menu.generated && message.id === "generated" ? ((await inTurn(tabId, () => fillGenerated(tabId, page.origin, menu.generated, menu.opened))) ?? "failed") : "not_found";
    if (outcome === "filled") {
      await close(tabId, menu.token, true);
      return { ok: true };
    }
    return { error: outcome };
  }
  const card = menu.kind === "card";
  const signed = card || menu.frame ? null : await menuPasskey(tabId, page.origin, message.id);
  if (signed) {
    if (signed.ok) {
      await close(tabId, menu.token, true);
    }
    return signed;
  }
  const chosen = (card ? page.cards : page.logins).find((found) => found.id === message.id);
  if (!chosen) {
    return { error: "not_found" };
  }
  const started = Date.now();
  const writes = new Map();
  const target = menu.frame ?? { frameId: 0, origin: page.origin, anchor: menu.anchor, opened: menu.opened };
  const outcome = card ? await fillCard(tabId, target, chosen, writes) : await fillTab(tabId, target.origin, chosen, target);
  if (outcome === "filled" || outcome === "partly") {
    ask({ op: "used", id: chosen.id });
    if (card) {
      fillLateFields(tabId, target, chosen, writes, started).catch(() => {});
    } else {
      await remember(tabId, target.origin, chosen, outcome === "partly");
      fillAgain(tabId, target.origin, chosen, target.frameId, started).catch(() => {});
    }
    await close(tabId, menu.token, true);
    return { ok: true };
  }
  if (outcome === "locked") {
    await keepPage(tabId, { ...page, locked: true });
  }
  return { error: outcome };
}

async function menuCopy(message, sender) {
  const tabId = sender.tab.id;
  const [menu, page] = [await session("menu", tabId), await session("page", tabId)];
  if (!menu || menu.token !== message.token || menu.kind !== "card" || !page?.cards.some((card) => card.id === message.id)) {
    return { error: "changed" };
  }
  return (await visible(tabId, menu.token)) ? ask({ op: "card_value", id: message.id, field: message.field }) : { error: "hidden" };
}

async function clickedLoginField(tabId, { frameId, origin }, top) {
  const page = (await sameSite(origin, top)) ? await inFrame(tabId, frameId, "describe") : null;
  const anchor = page?.origin === origin ? page.form.fields.findIndex((field) => field.focused) : -1;
  if (anchor < 0) {
    return null;
  }
  const role = (await ask({ op: "judge", origin, form: page.form })).ok?.roles[anchor];
  return ["username", "password", "code"].includes(role) ? { role, anchor, opened: page.opened } : null;
}

async function frameField(message, sender) {
  const { tab, frameId } = sender;
  const origin = pageOrigin(sender.url);
  const top = pageOrigin(tab.url);
  if (!secureOrigin(origin) || !secureOrigin(top)) {
    return null;
  }
  const toTop = async (values) => {
    for (const deadline = Date.now() + TOP_READY_MILLIS; Date.now() < deadline; await pause(TOP_POLL_MILLIS)) {
      const answer = await extension.tabs.sendMessage(tab.id, values, { frameId: 0 }).catch(() => null);
      if (typeof answer === "boolean") {
        return answer;
      }
    }
    return false;
  };
  if (!message.user && !(await toTop({ op: "frame-tabbed" }))) {
    return null;
  }
  const card = await clickedCardField(tab.id, { frameId, origin, anchor: null });
  const clicked = card ?? (await clickedLoginField(tab.id, { frameId, origin }, top));
  if (!clicked) {
    return null;
  }
  const saved = card ? await ask({ op: "cards" }) : await ask({ op: "logins", origin });
  const token = crypto.randomUUID();
  const frame = { frameId, origin, anchor: clicked.anchor, opened: clicked.opened };
  await dropMenu(tab.id);
  await keepPage(tab.id, { ...((await session("page", tab.id)) ?? blankPage(top)), origin: top, [card ? "cards" : "logins"]: saved.ok ?? [] });
  await keep("menu", tab.id, { token, anchor: null, kind: card ? "card" : "login", role: clicked.role, frame });
  const opened = await toTop({ op: "frame-menu", token, place: await framePlace(tab.id), box: message.box, known: Boolean(saved.ok?.length) || saved.error === "locked" });
  if (opened) {
    tellFrame(tab.id, { frame }, { op: "frame-opened" });
  } else {
    await dropMenu(tab.id, token);
  }
  return { opened: Boolean(opened) };
}

async function frameAction(message, sender) {
  const menu = await session("menu", sender.tab.id);
  if (menu?.frame?.frameId === sender.frameId) {
    const { op, key } = message;
    extension.tabs.sendMessage(sender.tab.id, { op, key, token: menu.token }, { frameId: 0 }).catch(() => {});
  }
  return null;
}

async function forget(value) {
  const due = Date.now() + CLEAR_SECONDS * 1000;
  clearing.set(value, due);
  await new Promise((done) => setTimeout(done, CLEAR_SECONDS * 1000));
  if (clearing.get(value) !== due) {
    return;
  }
  clearing.delete(value);
  if (extension.offscreen) {
    if (!(await extension.offscreen.hasDocument())) {
      await extension.offscreen.createDocument({ url: "offscreen.html", reasons: ["CLIPBOARD"], justification: "Clear a copied password from the clipboard" }).catch(() => {});
    }
    await extension.runtime.sendMessage({ op: "clear", value });
    if (!clearing.size) {
      await extension.offscreen.closeDocument().catch(() => {});
    }
    return;
  }
  if ((await navigator.clipboard.readText()) === value) {
    await navigator.clipboard.writeText("");
  }
}

async function menuOpened(message, sender) {
  if (!fromPage(sender) || typeof message.token !== "string") {
    return null;
  }
  const origin = pageOrigin(sender.url);
  if ((await session("page", sender.tab.id))?.origin !== origin) {
    await keepPage(sender.tab.id, blankPage(origin));
  }
  await keep("menu", sender.tab.id, {
    token: message.token,
    anchor: Number.isInteger(message.anchor) ? message.anchor : null,
    kind: ["card", "generate"].includes(message.kind) ? message.kind : "login",
    role: typeof message.role === "string" ? message.role : null,
    opened: message.opened,
  });
  return { ok: true };
}

async function menuItems(message, sender) {
  if (!fromMenu(sender)) {
    return null;
  }
  const menu = await session("menu", sender.tab.id);
  let page = await session("page", sender.tab.id);
  if (!menu || menu.token !== message.token || !page) {
    return null;
  }
  const openStill = async () => (await session("menu", sender.tab.id))?.token === menu.token;
  if (menu.kind === "generate") {
    const generated = await ask({ op: "generate" });
    if (generated.error === "locked") {
      return { locked: true, site: new URL(page.origin).host };
    }
    if (generated.error) {
      return { error: generated.error };
    }
    if (!(await openStill())) {
      return null;
    }
    await keep("menu", sender.tab.id, { ...menu, generated: generated.ok });
    return { kind: "generate", role: menu.role, site: new URL(page.origin).host, generated: generated.ok };
  }
  const card = menu.kind === "card";
  const origin = !card && menu.frame ? menu.frame.origin : page.origin;
  const site = new URL(origin).host;
  const reply = card ? await ask({ op: "cards" }) : await ask({ op: "logins", origin });
  if (!(await openStill())) {
    return null;
  }
  if (reply.error === "locked") {
    await keepPage(sender.tab.id, { ...page, locked: true });
    return { locked: true, site };
  }
  if (reply.error) {
    await keepPage(sender.tab.id, blankPage(page.origin));
    return { error: reply.error };
  }
  page = card ? { ...page, locked: false, cards: reply.ok } : { ...page, locked: false, logins: phoneFirst(reply.ok, page.phone) };
  await keepPage(sender.tab.id, page);
  const frame = card && menu.frame ? new URL(menu.frame.origin).host : null;
  const logins = card || menu.frame ? page.logins : await menuPasskeys(sender.tab.id, page.origin, page.logins);
  return { kind: menu.kind, role: menu.role, frame, site, logins, cards: page.cards, continued: page.continued, partial: page.partial };
}

async function menuState(message, sender) {
  const menu = fromMenu(sender) ? await session("menu", sender.tab.id) : null;
  return menu && menu.token === message.token ? ask({ op: "state" }) : null;
}

function openWelcome() {
  return extension.tabs.create({ url: extension.runtime.getURL("welcome.html") }).catch(() => {});
}

async function menuConnect(message, sender) {
  const menu = fromMenu(sender) ? await session("menu", sender.tab.id) : null;
  if (menu && menu.token === message.token) {
    await openWelcome();
  }
}

async function menuUnlock(message, sender) {
  const menu = fromMenu(sender) ? await session("menu", sender.tab.id) : null;
  if (!menu || menu.token !== message.token) {
    return null;
  }
  return ask({ op: "unlock" });
}

async function menuSize(message, sender) {
  const menu = fromMenu(sender) ? await session("menu", sender.tab.id) : null;
  if (menu && menu.token === message.token && Number.isFinite(message.height)) {
    extension.tabs.sendMessage(sender.tab.id, { op: "size", token: menu.token, height: message.height, telling: message.telling === true }, { frameId: 0 }).catch(() => {});
  }
  return null;
}

async function menuHighlight(message, sender) {
  const menu = fromMenu(sender) ? await session("menu", sender.tab.id) : null;
  if (menu && menu.token === message.token) {
    extension.tabs.sendMessage(sender.tab.id, { op: "highlight", token: menu.token }, { frameId: 0 }).catch(() => {});
    tellFrame(sender.tab.id, menu, { op: "frame-highlight" });
  }
  return null;
}

async function menuClose(message, sender) {
  const menu = fromMenu(sender) ? await session("menu", sender.tab.id) : null;
  if (menu && menu.token === message.token) {
    await close(sender.tab.id, menu.token);
  }
  return null;
}

extension.runtime.onMessage.addListener((message, sender, reply) => {
  const handle = () => {
    switch (message?.op) {
      case "inline":
        return fromPage(sender) ? inline(message, sender) : null;
      case "menu":
        return menuOpened(message, sender);
      case "menu-items":
        return menuItems(message, sender);
      case "menu-choose":
        return fromMenu(sender) ? choose(message, sender) : null;
      case "menu-state":
        return menuState(message, sender);
      case "menu-unlock":
        return menuUnlock(message, sender);
      case "menu-connect":
        return menuConnect(message, sender);
      case "menu-size":
        return menuSize(message, sender);
      case "menu-highlight":
        return menuHighlight(message, sender);
      case "menu-close":
        return menuClose(message, sender);
      case "menu-icons":
        return fromMenu(sender) && Array.isArray(message.hosts) ? ask({ op: "icons", hosts: message.hosts.slice(0, 50) }) : null;
      case "submitted":
        return fromPage(sender) ? submitted(message, sender) : null;
      case "released":
        return fromPage(sender) ? released(sender.tab.id, message.wanted === true) : null;
      case "rested":
        return fromPage(sender) ? ask({ op: "rested", visit: message.visit === true }).then(() => null) : null;
      case "pending":
        return fromPage(sender) ? pending(sender) : null;
      case "prompt-seen":
        return fromPage(sender) && typeof message.id === "string" ? inTurn(sender.tab.id, () => seen(message, sender)) : null;
      case "prompt-retry":
        return fromPage(sender) && typeof message.id === "string" ? inTurn(sender.tab.id, () => retried(message, sender)) : null;
      case "prompt-answer":
        return fromPage(sender) && typeof message.id === "string" ? inTurn(sender.tab.id, () => answered(message, sender)) : null;
      case "page-close":
        return fromPage(sender) && typeof message.token === "string" ? dropMenu(sender.tab.id, message.token) : null;
      case "menu-copy":
        return fromMenu(sender) ? menuCopy(message, sender) : null;
      case "frame-field":
        return fromFrame(sender) && sender.frameId !== 0 ? frameField(message, sender) : null;
      case "frame-key":
      case "frame-left":
      case "frame-dismiss":
        return fromFrame(sender) && sender.frameId !== 0 ? frameAction(message, sender) : null;
      case "filled":
        if (fromPopup(sender) && Number.isInteger(message.tabId) && message.login) {
          ask({ op: "used", id: message.login.id });
          fillAgain(message.tabId, message.origin, message.login, 0, Date.now()).catch(() => {});
          return remember(message.tabId, message.origin, message.login, Boolean(message.partial)).then(() => null);
        }
        return null;
      case "forget":
        if ((fromPopup(sender) || fromMenu(sender)) && typeof message.value === "string") {
          forget(message.value).catch(() => {});
          return { ok: true };
        }
        return null;
      default:
        return passkeyMessage(message, sender);
    }
  };
  const result = handle();
  if (result instanceof Promise) {
    result.then(reply, () => reply(null));
    return true;
  }
  reply(result);
  return false;
});

extension.tabs.onRemoved.addListener(async (tabId) => {
  for (const name of ["page", "signin", "menu", "prompt", "held", "coded", "passkey"]) {
    await keep(name, tabId, null).catch(() => {});
  }
  updateWhenSettled().catch(() => {});
});

if (extension.offscreen) {
  extension.runtime.onInstalled.addListener(async () => {
    const scripts = extension.runtime.getManifest().content_scripts.filter((script) => script.world !== "MAIN" && !script.js.includes("early.js"));
    for (const tab of await extension.tabs.query({ url: ["http://*/*", "https://*/*"], discarded: false })) {
      for (const { js, all_frames: allFrames } of scripts) {
        await extension.scripting.executeScript({ target: { tabId: tab.id, allFrames }, files: js }).catch(() => {});
      }
    }
  });
}

function unsettled(name, value) {
  const age = Date.now() - (value?.again ?? value?.at ?? 0);
  return (name.startsWith("prompt:") && QUESTIONS.has(value.kind) && age < PROMPT_MILLIS) || (name.startsWith("held:") && age < HELD_MILLIS) || (name.startsWith("signin:") && age < REMEMBER_MILLIS);
}

async function updateWhenSettled() {
  const kept = await extension.storage.session.get(null);
  if (kept.update && !Object.entries(kept).some(([name, value]) => unsettled(name, value))) {
    extension.runtime.reload();
  }
}

extension.runtime.onUpdateAvailable.addListener(async () => {
  await extension.storage.session.set({ update: true });
  await updateWhenSettled();
});

extension.runtime.onInstalled.addListener(({ reason }) => {
  if (reason === "install") {
    openWelcome();
  }
});
