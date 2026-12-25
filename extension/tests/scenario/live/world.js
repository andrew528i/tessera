"use strict";

const { FIELDS, SITES } = require("../pages.js");
const { dice } = require("../dice.js");
const { pause } = require("./browsers.js");

const FRAME_MILLIS = 200;

class LivePage {
  constructor(chain, { site, kind, shadow = false, trap = null, late = false, search = false, formless = false }) {
    this.chain = chain;
    this.site = site;
    this.kind = kind;
    this.options = { shadow, trap, late, search, formless };
    this.uid = null;
    this.nonce = String(Math.random());
    this.builds = 0;
    this.touchedAt = 0;
    this.outcome = "next";
    this.expected = new Map();
    this.mirror = new Map();
    this.changed = new Map();
    this.known = new Map();
    this.pressed = [];
    this.root = null;
  }

  learn(seen) {
    const { world } = this.chain;
    if (this.builds !== seen.builds || this.kind !== seen.kind) {
      this.touchedAt = world.now;
    }
    Object.assign(this, { kind: seen.kind, builds: seen.builds, root: true });
    const there = new Set();
    for (const state of seen.fields) {
      there.add(state.key);
      let field = this.known.get(state.key);
      if (!field) {
        field = { key: state.key, localName: "input", dataset: { kind: state.kind, group: state.group }, stamp: -1 };
        this.known.set(state.key, field);
      }
      if (field.stamp !== state.stamp) {
        field.stamp = state.stamp;
        this.expected.set(field, state.expected);
      }
      Object.assign(field, { id: state.id, value: state.value, hidden: state.hidden, hides: state.unseen, focused: state.focused, box: state.box, isConnected: true });
      this.mirror.set(field, state.mirror);
      this.changed.set(field, state.changed ?? undefined);
    }
    for (const [key, field] of this.known) {
      if (!there.has(key)) {
        field.isConnected = false;
      }
    }
    this.pressed = seen.buttons.map(({ text, box }) => ({ textContent: text, box }));
  }

  fields() {
    return [...this.known.values()].filter((field) => field.isConnected);
  }

  visible() {
    return this.fields().filter((field) => !FIELDS[field.dataset.kind].trap && !field.hidden);
  }

  unseen(field) {
    return field.hides;
  }

  buttons() {
    return this.pressed;
  }

  async change(call) {
    await this.tab.browser.run(`window.scenario?.${call}`);
    this.touchedAt = this.chain.world.now;
    await this.tab.look();
  }

  promise(outcome) {
    return this.tab.browser.run(`window.scenario?.promise(${JSON.stringify(outcome)})`);
  }

  build(kind) {
    return this.change(`build(${JSON.stringify(kind)})`);
  }

  replace(keep) {
    return this.change(`replace(${keep})`);
  }

  hide(field) {
    return field.key.startsWith("frame-") ? null : this.change(`hide(${JSON.stringify(field.key)})`);
  }

  remove(field) {
    return field.key.startsWith("frame-") ? null : this.change(`remove(${JSON.stringify(field.key)})`);
  }
}

class LiveTab {
  constructor(world, handle) {
    this.world = world;
    this.browser = world.browser;
    this.handle = handle;
    this.page = null;
    this.menu = null;
    this.content = { orphan: false };
    this.loading = false;
    this.closed = false;
    this.seen = { frames: [], notices: [] };
    this.sent = 0;
  }

  async load(page) {
    this.page = page;
    page.tab = this;
    this.content = { orphan: false };
    this.sent = 0;
    this.menu = null;
    const options = encodeURIComponent(JSON.stringify({ site: page.site, kind: page.kind, ...page.options }));
    await this.browser.open(`${SITES[page.site].url}/page.html?run=${this.world.run}&nonce=${page.nonce}#${options}`);
    await this.look();
  }

  async look() {
    if (!this.page) {
      return;
    }
    const seen = await this.browser.run("window.scenario ? window.scenario.look() : null").catch(() => null);
    if (!seen || (this.page.uid === null && seen.nonce !== this.page.nonce)) {
      return;
    }
    const { chain } = this.page;
    if (this.page.uid !== seen.uid) {
      if (this.page.uid !== null) {
        this.page = new LivePage(chain, { site: seen.site, kind: seen.kind, ...seen.options });
        this.page.tab = this;
        this.content = { orphan: false };
      }
      this.page.uid = seen.uid;
      this.page.builds = seen.builds;
    }
    for (const { kind, values, outcome } of seen.sent.slice(this.sentHere(seen))) {
      this.page.outcome = outcome;
      chain.submitted(this.page, kind, values);
    }
    this.world.counted.set(`${this.handle} ${this.page.site}`, seen.sent.length);
    this.page.learn(seen);
    const view = (await this.browser.view().catch(() => null)) ?? { frames: [], notices: [], menu: null };
    this.seen = view;
    const [frame] = view.frames;
    if (!frame) {
      this.menu = null;
    } else if (this.menu?.src !== frame.src) {
      this.menu = new LiveMenu(this, frame);
    }
    if (this.menu && frame) {
      this.menu.shown = view.menu ?? { state: "loading", rows: [], unlock: null };
      this.menu.box = frame.box;
    }
  }

  sentHere(seen) {
    return Math.min(seen.sent.length, this.world.counted.get(`${this.handle} ${this.page.site}`) ?? 0);
  }

  async click(target) {
    if (target.key) {
      await this.browser.run(`window.scenario?.show(${JSON.stringify(target.key)})`);
      await this.look();
    }
    const inPage = Boolean(target.key || target.textContent);
    if (inPage && this.menu && !this.openSpot(target.box)) {
      await this.browser.key("Escape");
      await this.look();
    }
    const spot = inPage && this.openSpot(target.box);
    const { left, top, width, height } = target.box;
    await this.browser.click(spot ? spot.x : left + Math.min(30, width / 2), top + height / 2);
    await this.look();
  }

  openSpot(box) {
    const covers = [...this.seen.frames.map((frame) => frame.box), ...this.seen.notices.map((notice) => notice.box)];
    const y = box.top + box.height / 2;
    const free = [0.12, 0.5, 0.95].map((share) => box.left + box.width * share);
    const x = free.find((at) => covers.every((cover) => at < cover.left || at > cover.left + cover.width || y < cover.top || y > cover.top + cover.height));
    return x === undefined ? null : { x, y };
  }

  async clickBeside() {
    await this.browser.click(900, 700);
    await this.look();
  }

  async key(name, alt = false) {
    await this.browser.key(name, alt);
    await this.look();
  }

  async type(text) {
    await this.browser.type(text);
    await pause(this.focused()?.key.startsWith("frame-") ? FRAME_MILLIS : 0);
    await this.look();
  }

  focused() {
    return this.page?.fields().find((field) => field.focused) ?? null;
  }

  inline() {
    return this.seen;
  }

  notice() {
    const [notice] = this.seen.notices;
    if (!notice) {
      return null;
    }
    const { title, detail, buttons } = notice;
    return { title, detail, buttons: buttons.map(({ text }) => text), press: (index) => this.click(buttons[index]) };
  }
}

class LiveMenu {
  constructor(tab, frame) {
    this.tab = tab;
    this.src = frame.src;
    this.box = frame.box;
    this.born = tab.world.now;
    this.owner = { dead: false };
    this.shown = { state: "loading", rows: [], unlock: null };
  }

  view() {
    const node = ({ box }) => ({ box: { ...box, left: box.left + this.box.left, top: box.top + this.box.top } });
    return { state: this.shown.state, rows: this.shown.rows.map((row) => ({ ...row, node: node(row) })), unlock: this.shown.unlock && node(this.shown.unlock) };
  }

  press(node) {
    return this.tab.click(node);
  }
}

class LiveWorld {
  constructor(browser, daemon, seed) {
    this.browser = browser;
    this.daemon = daemon;
    this.dice = dice(seed);
    this.began = Date.now();
    this.run = `${seed}-${this.began}`;
    this.tabs = [];
    this.active = null;
    this.popup = null;
    this.locked = false;
    this.running = true;
    this.helper = true;
    this.slow = false;
    this.slows = false;
    this.live = true;
    this.faults = [];
    this.heard = [];
    this.sent = [];
    this.waiting = new Set();
    this.counted = new Map();
  }

  get now() {
    return Date.now() - this.began;
  }

  trace() {}

  at(delay, run) {
    setTimeout(run, delay);
  }

  async pass(millis) {
    await pause(millis);
    await this.active?.look();
  }

  async openTab() {
    const tab = new LiveTab(this, this.tabs.length ? await this.browser.newTab() : await this.browser.firstTab());
    this.tabs.push(tab);
    this.active = tab;
    return tab;
  }

  async turnTo(tab) {
    await this.browser.turnTo(tab.handle);
    this.active = tab;
    await tab.look();
  }

  async closeTab(tab) {
    await this.browser.closeTab();
    tab.closed = true;
    await this.turnTo(this.tabs.find((other) => !other.closed));
  }

  lock() {
    this.daemon.lock();
    this.locked = true;
  }

  unlock() {
    this.daemon.unlock();
    this.locked = false;
  }

  async restart(gap) {
    this.running = false;
    await this.daemon.restart(gap);
    this.running = true;
    this.locked = true;
  }

  turnHelper(there) {
    this.daemon.helper(there);
    this.helper = there;
  }

  sleep() {
    return this.browser.sleep();
  }

  async reinstall() {
    await this.browser.reload();
    await this.active?.look();
  }

  async openPopup() {
    return [];
  }

  closePopup() {}

  async end() {
    for (const tab of this.tabs.slice(1).filter((other) => !other.closed)) {
      await this.browser.turnTo(tab.handle);
      await this.browser.closeTab();
    }
    await this.browser.turnTo(this.tabs[0].handle);
    await this.browser.open("about:blank");
    await this.browser.forget();
  }
}

module.exports = { LivePage, LiveWorld };
