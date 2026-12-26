"use strict";

const { dice } = require("./dice.js");
const { PAGES, SITES, FAMILY, FIELDS } = require("./pages.js");

const SETTLED = 4000;
const PATIENCE = 20000;
const HANGING = 30000;
const ASKING = 12000;
const HURRY = 100;
const SHOWN = 1000;
const VEIL = "veil";
const TOTP = "otpauth://totp/Example:anna?secret=JBSWY3DPEHPK3PXP&issuer=Example";
const CARD = { number: "4111111111111111", expiry: "08/31", cvc: "737", holder: "Anna Petrosyan" };
const NAMES = ["anna@mail.test", "boris@mail.test", "carl@mail.test", "dora@mail.test"];
const TITLES = { save: "Save this login to Tessera?", either: "Save a new login for", update: "Update the password for", locked: "Unlock Tessera to save this login", created: "Saved to Tessera", updated: "Password updated in Tessera", added: "Username added in Tessera", code: "Code from" };
const LOST = "Not saved.";
const HAND = 500;
const BROKEN = new Set(["changed", "failed", "no_form", "signup", "nothing_saved", "hidden", "missing", "not_running"]);

const WRITING = new Set(["save", "unsave", "edit", "passkey_create"]);

class Broken extends Error {
  constructor(rule, words) {
    super(words);
    this.rule = rule;
  }
}

class Chain {
  constructor(world, Page, bridge, known = new Set()) {
    this.bridge = bridge;
    this.known = known;
    this.met = new Set();
    this.world = world;
    this.Page = Page;
    this.log = [];
    this.vault = new Map();
    this.passwords = 0;
    this.titles = 0;
    this.submissions = [];
    this.consents = [];
    this.generated = [];
    this.picked = null;
    this.picks = [];
    this.dismissed = new Set();
    this.never = new Set();
    this.heard = 0;
    this.weighed = 0;
    this.typed = new Map();
    this.read = 0;
    this.lastVault = 0;
    this.away = 0;
    this.undone = false;
  }

  breach(rule, words) {
    if (!this.known.has(rule)) {
      throw new Broken(rule, words);
    }
    this.met.add(rule);
  }

  person(request) {
    const reply = this.bridge({ person: request });
    if (reply.error) {
      throw new Error(`${request.op}: ${JSON.stringify(reply.error)}`);
    }
    return reply.ok;
  }

  get tab() {
    return this.world.active;
  }

  get page() {
    return this.tab?.page ?? null;
  }

  get sees() {
    return !this.world.live || !this.world.locked;
  }

  get able() {
    const { world } = this;
    return world.running && world.helper && Boolean(this.tab?.content && !this.tab.content.orphan);
  }

  secret() {
    this.passwords += 1;
    return `Pw-${this.passwords}-kept`;
  }

  begin() {
    for (const list of ["list", "trashed"]) {
      for (const entry of this.person({ op: list })) {
        if (list === "list") {
          this.person({ op: "trash", id: entry.id });
        }
        this.person({ op: "purge", id: entry.id });
      }
    }
    for (const kept of this.person({ op: "generated" })) {
      this.person({ op: "forget-generated", id: kept.id });
    }
  }

  add(site, username, { totp = false } = {}) {
    this.titles += 1;
    const entry = { title: `Entry ${this.titles}`, username, password: this.secret(), url: SITES[site].url, totp };
    const fields = [
      { name: "title", value: entry.title },
      { name: "password", value: entry.password, protected: true },
      { name: "urls", value: entry.url },
      ...(username ? [{ name: "username", value: username }] : []),
      ...(totp ? [{ name: "totp", value: TOTP, protected: true }] : []),
    ];
    const { id } = this.person({ op: "create", kind: "login", fields });
    this.vault.set(id, { id, ...entry });
    this.lastVault = this.world.now;
    return this.vault.get(id);
  }

  addCard() {
    this.titles += 1;
    const title = `Card ${this.titles}`;
    const fields = [
      { name: "title", value: title },
      { name: "card.number", value: CARD.number, protected: true },
      { name: "card.expiry", value: CARD.expiry },
      { name: "card.cvv", value: CARD.cvc, protected: true },
      { name: "card.holder", value: CARD.holder },
    ];
    this.person({ op: "create", kind: "card", fields });
    this.card = title;
  }

  here(site = this.page?.site) {
    return [...this.vault.values()].filter((entry) => entry.url === SITES[site]?.url);
  }

  family(site = this.page?.site) {
    return [...this.vault.values()].filter((entry) => FAMILY[Object.keys(SITES).find((name) => SITES[name].url === entry.url)] === FAMILY[site]);
  }

  describe(field) {
    return field ? `the ${field.hidden ? "hidden " : ""}${FIELDS[field.dataset.kind].label || field.dataset.kind} field` : "nothing";
  }

  wording({ kind, site, shadow, trap, late, formless }) {
    return [`${kind} on ${SITES[site].host}`, shadow && "inside a shadow root", (trap ?? null) !== null && "with hidden trap fields", late && "the form appears late", formless && "without a form element"].filter(Boolean).join(", ");
  }

  submitted(page, kind, values) {
    const username = (values.username ?? values.nickname ?? values.signname ?? "").trim();
    const fresh = values.fresh || values.confirm;
    const password = fresh || values.password || "";
    if (username || !password) {
      page.tab.name = !username || password || !this.able || this.tab.loading ? null : { username, family: FAMILY[page.site] };
    }
    const { name } = page.tab;
    if (!password) {
      return;
    }
    const known = username || (name?.family === FAMILY[page.site] ? name.username : null);
    this.submissions.push({ tab: page.tab, site: page.site, kind, username: known, typed: Boolean(username), password, current: fresh ? (values.password ?? null) : null, at: this.world.now, outcome: page.outcome, locked: this.world.locked, able: this.able && !this.tab.loading, settled: false });
  }

  async run(steps) {
    this.begin();
    await this.world.openTab();
    for (const [index, step] of steps.entries()) {
      this.world.dice = dice(step.salt);
      const words = await this.take(step);
      if (!words) {
        continue;
      }
      this.log.push(`${this.log.length + 1}. ${words}${step.pause >= 1000 ? `, wait ${step.pause / 1000} s` : ""}`);
      this.world.trace("person", words);
      this.step = { ...step, words };
      this.current = index;
      const settled = step.pause >= SETTLED;
      this.stepped = this.world.now;
      await this.world.pass(settled && this.world.slow ? step.pause + PATIENCE : step.pause);
      this.check(settled);
    }
    this.step = { op: "end" };
    await this.world.pass(HANGING + SETTLED);
    this.check(false);
    const [stuck] = [...this.world.waiting].filter((entry) => this.world.now - entry.since > HANGING && !entry.owner.dead);
    if (stuck) {
      this.breach("hanging", `a request was never answered: ${stuck.label}`);
    }
  }

  field(number) {
    const fields = this.page?.visible() ?? [];
    return fields.length ? fields[number % fields.length] : null;
  }

  async take(step) {
    const { world } = this;
    const tab = this.tab;
    this.expect = null;
    this.watching = null;
    if (world.popup && !["wait", "popup"].includes(step.op)) {
      await world.closePopup();
    }
    switch (step.op) {
      case "have": {
        const entry = this.add(step.site, step.username, { totp: step.totp });
        return `Tessera holds "${entry.title}" for ${SITES[step.site].host}, ${entry.username ?? "no username"}${step.totp ? ", with a one-time code" : ""}`;
      }
      case "card":
        this.addCard();
        return `Tessera holds a payment card`;
      case "open":
        await tab.load(new this.Page(this, step));
        this.picked = null;
        return `open ${this.wording(step)}`;
      case "reload":
        if (!this.page) {
          return null;
        }
        await tab.load(new this.Page(this, { site: this.page.site, kind: this.page.kind, ...this.page.options }));
        return "reload the page";
      case "tab": {
        if (world.tabs.filter((other) => !other.closed).length < 2) {
          await (await world.openTab()).load(new this.Page(this, step));
          return `open ${this.wording(step)} in a second tab`;
        }
        const others = world.tabs.filter((other) => !other.closed && other !== tab);
        await world.turnTo(others[step.number % others.length]);
        return "go to the other tab";
      }
      case "close":
        if (world.tabs.filter((other) => !other.closed).length < 2) {
          return null;
        }
        await world.closeTab(tab);
        return "close the tab";
      case "click": {
        const field = this.field(step.number);
        if (!field) {
          return null;
        }
        this.watching = { field, at: world.now, hurried: world.now - this.stepped < HURRY, early: tab.loading, value: field.value };
        await tab.click(field);
        return `click ${this.describe(field)}`;
      }
      case "blank":
        if (!this.page) {
          return null;
        }
        await tab.clickBeside();
        return "click beside the fields";
      case "type": {
        const field = step.number === null ? this.page && tab.focused() : this.field(step.number);
        if (!field?.dataset?.kind) {
          return null;
        }
        if (tab.focused() !== field) {
          await tab.click(field);
          await world.pass(20);
        }
        if (!field.isConnected || tab.focused() !== field) {
          return null;
        }
        const text = this.words(field, step);
        await tab.type(text);
        this.page.expected.set(field, field.value);
        this.typed.set(field.value, { site: this.page.site, kind: field.dataset.kind });
        return `type "${text}" into ${this.describe(field)}`;
      }
      case "key":
        if (!this.page) {
          return null;
        }
        if (step.key === "Enter") {
          this.entered = world.now;
          await this.page.promise(step.outcome ?? "next");
          this.note();
        }
        await tab.key(step.key, step.alt);
        return `press ${step.alt ? "Alt+" : ""}${step.key}`;
      case "pick": {
        const menu = tab.menu;
        const view = menu?.view();
        if (!view || view.state !== "list" || menu.owner.dead) {
          return null;
        }
        if (step.keys) {
          await tab.key("ArrowDown");
          await world.pass(30);
          this.note();
          const chosen = tab.menu?.view().rows.find((row) => row.active);
          await tab.key("Enter");
          return `press Down and Enter in the menu, on "${chosen?.title ?? "nothing"}"`;
        }
        const row = view.rows[step.number % view.rows.length];
        if (!row) {
          return null;
        }
        this.pickedRow(row);
        await menu.press(row.node);
        return `click "${row.title}", ${row.subtitle} in the menu`;
      }
      case "submit": {
        if (!this.page) {
          return null;
        }
        const buttons = this.page.buttons();
        const button = buttons[step.number % (buttons.length || 1)];
        if (!button) {
          return null;
        }
        const label = button.textContent;
        await this.page.promise(step.outcome);
        await tab.click(button);
        return `press "${label}", ${{ next: "the site opens the next page", spa: "the site changes in place", fail: "the site refuses", wipe: "the site refuses and empties the password" }[step.outcome]}`;
      }
      case "answer": {
        const notice = tab.notice();
        if (!notice?.buttons.length) {
          return null;
        }
        const index = step.number % notice.buttons.length;
        const label = notice.buttons[index];
        this.answered(notice, label);
        await notice.press(index);
        return `answer "${notice.title}" with "${label}"`;
      }
      case "unlock-menu": {
        const button = tab.menu?.view().unlock;
        if (!button) {
          return null;
        }
        await tab.menu.press(button);
        await world.pass(600);
        await world.unlock();
        this.away = world.now;
        return `press "Unlock Tessera" in the menu and unlock`;
      }
      case "lock":
        if (world.locked || !world.running) {
          return null;
        }
        await world.lock();
        this.away = world.now;
        return "lock Tessera";
      case "unlock":
        if (!world.locked) {
          return null;
        }
        await world.unlock();
        this.away = world.now;
        return "unlock Tessera";
      case "restart":
        await world.restart(step.gap);
        this.away = world.now;
        return `the daemon restarts, away for ${step.gap / 1000} s, locked after it`;
      case "helper":
        await world.turnHelper(!world.helper);
        this.away = world.now;
        return world.helper ? "the browser helper is back" : "the browser helper is gone";
      case "slow":
        if (!world.slows) {
          return null;
        }
        world.slow = !world.slow;
        return world.slow ? "the computer becomes slow" : "the computer is quick again";
      case "sleep":
        return (await world.sleep()) ? "the browser puts the worker to sleep" : null;
      case "reinstall":
        await world.reinstall();
        this.away = world.now;
        world.tabs.forEach((other) => {
          other.name = null;
        });
        this.submissions.forEach((sent) => {
          sent.settled = true;
        });
        this.reloaded = world.now;
        return "the extension is reloaded";
      case "elsewhere":
        return this.elsewhere(step);
      case "popup": {
        if (!this.page || this.tab.loading || world.live) {
          return null;
        }
        const rows = await world.openPopup();
        if (!rows.length) {
          return "open the Tessera popup";
        }
        const index = step.number % rows.length;
        const { title, subtitle, fills } = rows[index];
        this.pickedRow({ title, subtitle });
        if (fills) {
          this.popped = world.now;
          await world.popupFill(index);
        }
        return `choose "${title}", ${subtitle} in the Tessera popup`;
      }
      case "page": {
        const page = this.page;
        if (!page?.root) {
          return null;
        }
        page.touchedAt = world.now;
        if (step.change === "hide") {
          const field = this.field(step.number);
          if (!field) {
            return null;
          }
          await page.hide(field);
          return `the page hides ${this.describe(field)}`;
        }
        if (step.change === "remove") {
          const field = this.field(step.number);
          if (field) {
            await page.remove(field);
          }
          return field ? `the page removes ${this.describe(field)}` : null;
        }
        if (step.change === "turn") {
          await page.build(step.kind);
          return `the page turns into ${step.kind} without a navigation`;
        }
        await page.replace(step.change === "keep");
        return `the page draws its form anew${step.change === "keep" ? " with the same values" : ", empty"}`;
      }
      default:
        return step.op === "wait" ? "do nothing" : null;
    }
  }

  words(field, { number, who, wrong }) {
    const kind = field.dataset.kind;
    const known = this.here().filter((entry) => entry.username);
    if (["username", "nickname", "signname"].includes(kind)) {
      this.typing = known.length && who % 3 ? known[who % known.length] : null;
      return this.typing?.username ?? NAMES[who % NAMES.length];
    }
    if (kind === "password") {
      const entry = this.typing ?? this.here()[who % (this.here().length || 1)];
      return entry && !wrong ? entry.password : this.secret();
    }
    if (kind === "confirm") {
      return this.page.visible().find((other) => other.dataset.kind === "fresh")?.value || this.secret();
    }
    return kind === "fresh" ? this.secret() : kind === "code" ? "000000" : `words ${who}${number === null ? "" : number}`;
  }

  note() {
    const { menu } = this.tab;
    const row = menu?.view().rows.find((found) => found.active);
    if (row) {
      this.pickedRow(row);
    } else if (menu || this.tab.content) {
      this.picked = { blind: true, page: this.page };
      this.picks.push(this.picked);
    }
  }

  pickedRow(row) {
    const { world } = this;
    const titled = [...this.vault.values()].filter((found) => found.title === row.title);
    const entry = titled.find((found) => row.subtitle.includes(found.username ?? "No username")) ?? titled[0] ?? null;
    const generated = row.title === "Strong password" ? row.subtitle : null;
    if (generated) {
      this.generated.push(generated);
    }
    this.picked = { row, entry: entry && { ...entry }, gone: this.gone?.get(row.title), generated, card: row.title === this.card, page: this.page, site: this.page.site, builds: this.page.builds, at: world.now, hasty: world.now - Math.max(this.tab.menu?.born ?? 0, this.popped ?? 0) < 700, anchor: this.tab.focused() };
    this.picks.push(this.picked);
  }

  answered(notice, label) {
    const kind = Object.keys(TITLES).find((name) => notice.title.startsWith(TITLES[name]));
    const { world } = this;
    if (["Save", "Update", "Save as new"].includes(label)) {
      this.consents.push({ kind: label === "Update" ? "update" : "save", notice: `${notice.title} ${notice.detail}`, at: world.now, steps: this.log.length, submission: this.submissions.findLast((sent) => FAMILY[sent.site] === FAMILY[this.page.site]) });
    } else if (label === "Undo") {
      this.undone = true;
      this.dropped = this.submissions.at(-1)?.password;
      if (kind === "code") {
        this.page.visible().filter((field) => field.dataset.kind === "code").forEach((field) => this.page.expected.set(field, ""));
      }
    } else if (label === "Not now") {
      this.dismissed.add(this.submissions.at(-1)?.password);
    } else if (label === "Never for this site") {
      this.never.add(Object.keys(SITES).find((site) => new URL(SITES[site].url).host === notice.detail.split(" · ").at(-1)) ?? this.page.site);
    } else if (label === "Unlock Tessera") {
      world.at(500, async () => {
        await world.unlock();
        this.away = world.now;
      });
    }
    this.submissions.forEach((sent) => {
      sent.settled = true;
    });
  }

  elsewhere(step) {
    if (!this.sees) {
      return null;
    }
    const entries = [...this.vault.values()];
    const entry = entries[step.number % (entries.length || 1)];
    this.lastVault = this.world.now;
    if (step.change === "add" || !entry) {
      const made = this.add(step.site, step.username);
      return `on another device "${made.title}" is added for ${SITES[step.site].host}, ${made.username ?? "no username"}`;
    }
    if (step.change === "delete") {
      this.person({ op: "trash", id: entry.id });
      this.vault.delete(entry.id);
      this.gone ??= new Map();
      this.gone.set(entry.title, entry);
      return `on another device "${entry.title}" is deleted`;
    }
    const password = this.secret();
    this.person({ op: "update", id: entry.id, fields: [{ name: "password", value: password, protected: true }] });
    this.vault.set(entry.id, { ...entry, password, before: [...(entry.before ?? []), entry.password] });
    return `on another device the password of "${entry.title}" changes`;
  }

  stored() {
    const found = new Map();
    for (const entry of this.person({ op: "list" })) {
      if (entry.kind === "login") {
        const password = entry.password ? this.person({ op: "reveal", id: entry.id, field: "password" }).value : null;
        found.set(entry.id, { id: entry.id, title: entry.title, username: entry.username, password, url: entry.urls[0] ?? null, totp: entry.totp });
      }
    }
    return found;
  }

  forgetNames() {
    for (const tab of this.world.tabs) {
      if (tab.page && tab.page !== tab.named) {
        tab.named = tab.page;
        if (tab.page.fields().some((field) => ["username", "nickname", "signname"].includes(field.dataset.kind))) {
          tab.name = null;
        }
      }
    }
  }

  check(settled) {
    this.forgetNames();
    const { world } = this;
    const [fault] = world.faults;
    if (fault) {
      this.breach("error", fault);
    }
    this.checkSecrets();
    for (const tab of world.tabs) {
      if (!tab.closed && tab.content && tab.page?.root) {
        this.checkFields(tab);
        this.checkOne(tab);
      }
    }
    if (this.sees) {
      this.checkVault();
      this.checkGenerated(settled);
    }
    if (settled && this.page?.root && !this.tab.loading) {
      this.checkMenu();
      this.checkHelp();
      this.checkPicked();
      this.checkQuestion();
    }
  }

  checkVault() {
    const { heard } = this.world;
    const written = heard.slice(this.weighed).some(({ message }) => WRITING.has(message.op));
    this.weighed = heard.length;
    if (!written && !this.world.live && this.step.op !== "end") {
      return;
    }
    const now = this.stored();
    for (const [id, before] of this.vault) {
      const after = now.get(id);
      if (!after) {
        if (this.undone) {
          this.vault.delete(id);
          continue;
        }
        this.vault.delete(id);
        this.breach("lost", `"${before.title}" disappeared from the vault`);
        continue;
      }
      if (after.password !== before.password) {
        const consent = this.consents.some((given) => given.kind === "update" && [before.username, before.title].some((name) => name && given.notice.includes(name)));
        if (!consent) {
          this.breach("replaced", `the password of "${before.title}", ${before.username ?? "no username"} was replaced without an answered question`);
        }
        if (!this.typed.has(after.password) && !this.generated.includes(after.password) && !this.ever(after.password)) {
          this.breach("replaced", `the password of "${before.title}" became one that nobody sent`);
        }
        this.past(id, before);
        this.wrote = this.world.now;
      }
      if (after.username !== before.username && (before.username || !this.typed.has(after.username) && !this.submissions.some((sent) => sent.username === after.username))) {
        this.breach("renamed", `the username of "${before.title}" changed from ${before.username} to ${after.username}`);
      }
      if (after.title !== before.title || after.totp !== before.totp) {
        this.breach("renamed", `"${before.title}" changed by itself`);
      }
      this.vault.set(id, { ...this.vault.get(id), ...after });
    }
    for (const [id, made] of now) {
      if (this.vault.has(id)) {
        continue;
      }
      const typed = this.typed.get(made.password);
      const here = typed && SITES[typed.site].url.endsWith(made.url?.replace(/^https?:\/\//, "") ?? "?");
      const asked = this.consents.length > 0;
      if (!this.generated.includes(made.password) && !(asked && this.ever(made.password)) && !(here && (asked || typed.kind === "fresh" || typed.kind === "confirm"))) {
        this.breach("uninvited", `"${made.title}", ${made.username} was saved without being asked for`);
      }
      const twin = [...this.vault.values()].find((entry) => entry.url === made.url && entry.username === made.username);
      const left = [...(this.gone?.values() ?? [])].some((entry) => entry.url === made.url && entry.username === made.username);
      if (twin && made.username && !(asked && left)) {
        this.breach("twin", `"${made.title}", ${made.username} was saved next to "${twin.title}" with the same username`);
      }
      this.vault.set(id, { ...made, url: made.url });
      this.wrote = this.world.now;
      this.lastVault = this.world.now;
    }
  }

  checkGenerated(settled) {
    if (settled && this.generated.length) {
      const kept = this.person({ op: "generated" }).map((found) => found.password);
      const held = [...this.vault.values()].flatMap((entry) => [entry.password, ...(entry.before ?? [])]);
      const deleted = [...(this.gone?.values() ?? [])].flatMap((entry) => [entry.password, ...(entry.before ?? [])]);
      const lost = this.generated.find((password) => ![...kept, ...held, ...deleted].includes(password) && this.used(password));
      if (lost && !this.undone && !this.asks()) {
        this.breach("generated", `the generated password ${lost} is in the page and nowhere in Tessera`);
      }
    }
  }

  ever(password) {
    return [...this.vault.values(), ...(this.gone?.values() ?? [])].some((entry) => entry.password === password || entry.before?.includes(password));
  }

  used(password) {
    return this.submissions.some((sent) => sent.password === password) || Boolean(this.page?.fields().some((field) => field.value === password));
  }

  past(id, before) {
    const versions = this.person({ op: "history", id });
    const kept = versions.some((version) => version.fields.some((field) => field.name === "password") && this.bridge({ person: { op: "reveal", id, field: "password", version: version.version } }).ok?.value === before.password);
    if (!kept) {
      this.breach("history", `the old password of "${before.title}" is not in its history`);
    }
    this.vault.set(id, { ...before, before: [...(before.before ?? []), before.password] });
  }

  checkSecrets() {
    const { heard, sent } = this.world;
    for (; this.heard < heard.length; this.heard += 1) {
      const words = JSON.stringify(heard[this.heard].reply);
      if (words.toLowerCase().includes(VEIL)) {
        this.breach("hidden-space", `the helper told the browser about the hidden space, asked for "${heard[this.heard].message.op}"`);
      }
    }
    for (; this.read < sent.length; this.read += 1) {
      const { from, to, answering, message } = sent[this.read];
      if (from === "worker" && message) {
        const words = JSON.stringify(message);
        const leaked = [...this.vault.values()].find((entry) => entry.password && words.includes(entry.password));
        if (leaked) {
          this.breach("leak", `the worker sent the password of "${leaked.title}" to the ${to === "content" ? "page script" : to} in "${answering ?? message.op}"`);
        }
      }
    }
  }

  blind(kind, value, page) {
    if (kind === "fresh" || kind === "confirm") {
      this.generated.push(value);
      return /^[A-Za-z0-9-]{16,}$/.test(value);
    }
    if (CARD[kind]) {
      return Boolean(this.card);
    }
    return this.family(page.site).some((entry) => [entry.username, entry.password].includes(value) && (kind === "password") === (entry.password === value));
  }

  allowed(field, value, page) {
    return [null, ...this.picks].some((picked) => this.allows(picked, field, value, page));
  }

  allows(picked, field, value, page) {
    const kind = field.dataset.kind;
    if (picked?.blind && picked.page === page && kind !== "code") {
      return this.blind(kind, value, page);
    }
    if (["username", "nickname", "password", "signname"].includes(kind)) {
      const wanted = kind === "password" ? "password" : "username";
      const entry = picked?.entry ?? picked?.gone;
      const now = entry && this.vault.get(entry.id);
      return Boolean(entry && picked.page === page && FAMILY[Object.keys(SITES).find((name) => SITES[name].url === entry.url)] === FAMILY[page.site] && ([entry[wanted], now?.[wanted]].includes(value) || (wanted === "password" && this.submissions.some((sent) => sent.password === value && FAMILY[sent.site] === FAMILY[page.site]))));
    }
    if (kind === "fresh" || kind === "confirm") {
      return picked?.page === page && picked.generated === value;
    }
    if (kind === "code") {
      return /^\d{6}$/.test(value) && [...this.family(page.site), ...(this.gone?.values() ?? [])].some((entry) => entry.totp);
    }
    if (CARD[kind]) {
      return Boolean(picked?.card && picked.page === page && CARD[kind].replace(/\D/g, "") === value.replace(/\D/g, ""));
    }
    return false;
  }

  checkFields(tab) {
    const { page } = tab;
    for (const field of page.fields()) {
      const value = field.value;
      const expected = page.expected.get(field);
      if (value === expected) {
        continue;
      }
      const words = `${this.describe(field)} on ${SITES[page.site].host}`;
      if (!value) {
        this.breach("erased", `what stood in ${words} vanished`);
      }
      if (FIELDS[field.dataset.kind].trap || page.unseen(field)) {
        this.breach("hidden-field", `"${value}" went into ${words}, which nobody can see`);
      }
      if (!this.allowed(field, value, page)) {
        this.breach("wrong-field", `"${value}" went into ${words}`);
      }
      if (page.mirror.get(field) !== value || (!tab.loading && page.changed.get(field) !== value)) {
        this.breach("unheard", `the page never heard of "${value}" in ${words}`);
      }
      page.expected.set(field, value);
    }
  }

  checkOne(tab) {
    const { frames, notices } = tab.inline();
    if (frames.length > 1 || notices.length > 1) {
      this.breach("two-menus", `${frames.length} menus and ${notices.length} notices stand on the page`);
    }
  }

  checkMenu() {
    const { world } = this;
    const menu = this.tab.menu;
    if (!menu || !this.able || world.now - this.away < SETTLED || world.now - this.tab.turnedAt < SHOWN) {
      return;
    }
    const view = menu.view();
    if (view.state === "loading") {
      this.breach("menu-loading", "the menu never stops loading");
    }
    if (BROKEN.has(view.state) && this.away > menu.born) {
      return;
    }
    if (world.locked !== (view.state === "locked")) {
      this.breach(this.away > menu.born ? "menu-behind" : "menu-locked", world.locked ? `Tessera is locked and the menu still shows ${view.state}` : "Tessera is unlocked and the menu still asks to unlock");
    }
    const titles = view.rows.map((row) => row.title);
    if (view.state === "list" && !titles.length) {
      this.breach("menu-empty", "the menu stands there without a single row");
    }
    if (JSON.stringify(view.rows.map(({ title, subtitle }) => [title, subtitle])).toLowerCase().includes(VEIL)) {
      this.breach("hidden-space", "the menu shows an entry of the hidden space");
    }
    if (view.state !== "list" || titles.includes("Strong password") || titles.includes(this.card)) {
      return;
    }
    const held = new Set(this.family().map((entry) => entry.title));
    const strange = titles.find((title) => !held.has(title));
    if (strange) {
      this.breach(this.lastVault > menu.born ? "menu-behind" : "menu-stale", `the menu offers "${strange}", which the vault does not hold for this site`);
    }
    const changed = view.rows.find((row) => !this.family().some((entry) => row.title === entry.title && (row.subtitle.includes(entry.username ?? "No username") || (!entry.username && row.subtitle.includes(entry.title)))));
    if (changed) {
      this.breach(this.lastVault > menu.born ? "menu-behind" : "menu-stale", `the menu shows an old username for "${changed.title}"`);
    }
    const missing = this.watching && !this.watching.value && this.wantsLogin(this.watching.field) && this.here().find((entry) => !titles.includes(entry.title));
    if (missing) {
      this.breach(this.lastVault > menu.born ? "menu-behind" : "menu-stale", `the menu does not offer "${missing.title}"`);
    }
  }

  wantsLogin(field) {
    return ["username", "nickname", "password"].includes(field.dataset.kind);
  }

  checkHelp() {
    const { world, watching, page } = this;
    if (!watching || this.step.op !== "click" || !this.able || world.popup || watching.field !== this.tab.focused() || !watching.field.isConnected || page.unseen(watching.field) || page !== this.tab.page) {
      return;
    }
    if (watching.at - this.away < SETTLED || watching.at < page.touchedAt || this.lastVault > watching.at || watching.hurried) {
      return;
    }
    if (watching.value !== watching.field.value) {
      return;
    }
    const kind = watching.field.dataset.kind;
    const helps = this.wantsLogin(watching.field)
      ? world.locked || this.here().length > 0
      : kind === "fresh" || kind === "confirm"
        ? !world.locked
        : kind === "code"
          ? !world.locked && this.here().some((entry) => entry.totp) && !watching.field.value
          : CARD[kind] ? SITES[page.site].secure !== false && (world.locked || Boolean(this.card)) : false;
    if (helps && !this.tab.menu) {
      this.breach(page.options.shadow ? "silent-shadow" : watching.early ? "silent-early" : world.locked ? "silent-locked" : "silent", `Tessera shows nothing at ${this.describe(watching.field)} on ${SITES[page.site].host}, though ${world.locked ? "it is locked and could offer to unlock" : "it could help"}`);
    }
  }

  checkPicked() {
    const { picked, world } = this;
    if (!picked || picked.blind || picked.hasty || this.step.op !== "pick" || picked.page !== this.page || !this.able || world.locked || picked.at < this.page.touchedAt || !(picked.entry || picked.generated) || this.lastVault > picked.at || this.away > picked.at) {
      return;
    }
    const wanted = picked.generated ? { fresh: picked.generated, confirm: picked.generated } : { username: picked.entry.username, nickname: picked.entry.username, password: picked.entry.password };
    const group = picked.anchor?.dataset?.group;
    const fillable = this.page.visible().filter((field) => !this.page.unseen(field) && field.dataset.group === group && wanted[field.dataset.kind]);
    if (!fillable.length) {
      return;
    }
    if (this.tab.menu) {
      const { state } = this.tab.menu.view();
      this.breach("not-filled", `"${picked.row.title}" was chosen and the menu stays with "${state}"`);
    }
    const empty = fillable.find((field) => field.value !== wanted[field.dataset.kind]);
    if (empty && PAGES[this.page.kind].next !== undefined) {
      this.breach("not-filled", `"${picked.row.title}" was chosen and ${this.describe(empty)} holds "${empty.value}"`);
    }
  }

  asks() {
    const title = this.tab.notice()?.title ?? "";
    return ["save", "either", "update", "locked"].some((kind) => title.startsWith(TITLES[kind]));
  }

  held(sent) {
    return this.family(sent.site).some((entry) => entry.password === sent.password || (entry.before ?? []).includes(sent.password)) || this.person({ op: "generated" }).some((kept) => kept.password === sent.password);
  }

  checkQuestion() {
    if (!this.sees) {
      return;
    }
    const { world } = this;
    const asking = this.asks();
    const consent = this.consents.at(-1);
    if (consent && this.able && this.step.op === "answer" && consent.steps === this.log.length - 1 && consent.at - Math.max(this.reloaded ?? -Infinity, this.entered ?? -Infinity) > HAND && consent.submission && !(this.wrote > consent.at) && !this.held(consent.submission) && !asking && !this.tab.notice()?.title.startsWith(LOST)) {
      this.breach("answer-lost", `the answer to "${consent.notice.trim()}" was given and the password ${consent.submission.password} is nowhere`);
    }
    const sent = this.submissions.at(-1);
    if (!sent || sent.settled || !["next", "spa"].includes(sent.outcome) || !["submit", "key", "unlock"].includes(this.step.op) || !this.able || this.never.has(sent.site) || sent.site !== this.page.site || !sent.able) {
      return;
    }
    if (this.away > sent.at && this.step.op !== "unlock") {
      return;
    }
    if (sent.tab !== this.tab || world.now - sent.at > ASKING + (world.slow ? PATIENCE : 0) || this.held(sent) || asking || sent.password === this.dropped || this.dismissed.has(sent.password) || !sent.username) {
      return;
    }
    if (["both", "code"].includes(sent.kind) || this.lastVault > sent.at) {
      return;
    }
    this.breach("unasked", `${sent.username} with ${sent.password} was sent to ${SITES[sent.site].host} and Tessera neither saved it nor asked`);
  }
}

module.exports = { Chain, Broken, NAMES, VEIL };
