"use strict";

const fs = require("node:fs");
const path = require("node:path");
const vm = require("node:vm");
const { JSDOM, VirtualConsole } = require("jsdom");
const { implForWrapper } = require("jsdom/lib/generated/idl/webidl2js-api.js");
const { dice } = require("./dice.js");

const BROWSER = process.env.EXTENSION_DIR ?? path.join(__dirname, "../../browser");
const EPOCH = 1_800_000_000_000;
const HIDDEN_MILLIS = 2000;
const MOST_UNSEEN = 2;
const EXTENSION = "fmjicmdijbdlkanalofapibkigndflbh";
const ROOT = `chrome-extension://${EXTENSION}/`;
const FRAME_MILLIS = 100;
const KEY = "k".repeat(43);
const tracing = { on: false };
const manifest = JSON.parse(fs.readFileSync(path.join(BROWSER, "manifest.chromium.json"), "utf8"));
const messages = JSON.parse(fs.readFileSync(path.join(BROWSER, "_locales/en/messages.json"), "utf8"));
const scripts = new Map();

function script(name) {
  if (!scripts.has(name)) {
    scripts.set(name, new vm.Script(fs.readFileSync(path.join(BROWSER, name), "utf8"), { filename: name }));
  }
  return scripts.get(name);
}

const PAGES = Object.fromEntries(["menu.html", "popup.html"].map((name) => [name, fs.readFileSync(path.join(BROWSER, name), "utf8")]));

function runAll(name, context) {
  for (const [, source] of PAGES[name].matchAll(/<script src="([^"]+)"/g)) {
    script(source).runInContext(context);
  }
}

const copy = (value) => (value === undefined ? undefined : JSON.parse(JSON.stringify(value)));
const drained = () => new Promise((done) => setImmediate(done));

function lockManager() {
  const last = new Map();
  return {
    request: (name, run) => {
      const turn = (last.get(name) ?? Promise.resolve()).then(run);
      last.set(name, turn.catch(() => {}));
      return turn;
    },
  };
}

class World {
  constructor(bridge, seed) {
    this.bridge = bridge;
    this.now = 0;
    this.order = 0;
    this.events = [];
    this.dice = dice(seed);
    this.tabs = [];
    this.front = null;
    this.popup = null;
    this.local = new Map([["key", KEY]]);
    this.session = new Map();
    this.worker = null;
    this.waiting = new Set();
    this.locked = false;
    this.running = true;
    this.helper = true;
    this.slow = false;
    this.faults = [];
    this.heard = [];
    this.sent = [];
    this.clipboard = "";
    this.unlocks = 0;
    this.slows = true;
    this.locks = lockManager();
  }

  get active() {
    return this.front;
  }

  set active(tab) {
    const before = this.front;
    this.front = tab;
    if (before !== tab) {
      before?.turned();
      tab.turned();
    }
  }

  at(delay, run, owner = null) {
    const event = { at: this.now + Math.max(0, delay), order: this.order++, run, owner };
    let index = this.events.length;
    while (index > 0 && this.events[index - 1].at > event.at) {
      index -= 1;
    }
    this.events.splice(index, 0, event);
    return event;
  }

  async pass(millis) {
    const until = this.now + millis;
    await drained();
    while (this.events.length && this.events[0].at <= until) {
      const event = this.events.shift();
      this.now = Math.max(this.now, event.at);
      if (event.cancelled || event.owner?.dead) {
        continue;
      }
      event.run();
      await drained();
    }
    this.now = until;
  }

  latency(most = 12) {
    return this.slow && this.dice.chance(0.3) ? 200 + this.dice.below(1200) : 1 + this.dice.below(most);
  }

  hop() {
    return 1 + this.dice.below(this.slow ? 30 : 4);
  }

  timers(window, owner) {
    const known = new Map();
    const start = (handler, millis = 0, repeat = false, args = []) => {
      const id = known.size + 1;
      const schedule = () => {
        known.set(id, this.at(Math.max(1, Number(millis) || 0), () => {
          if (repeat) {
            schedule();
          }
          try {
            handler(...args);
          } catch (error) {
            this.failed(owner, error);
          }
        }, owner));
      };
      schedule();
      return id;
    };
    const stop = (id) => {
      const event = known.get(id);
      if (event) {
        event.cancelled = true;
      }
    };
    window.setTimeout = (handler, millis, ...args) => start(handler, millis, false, args);
    window.setInterval = (handler, millis, ...args) => start(handler, millis, true, args);
    window.clearTimeout = stop;
    window.clearInterval = stop;
    window.requestAnimationFrame = (handler) => start(() => handler(this.now), FRAME_MILLIS);
    window.cancelAnimationFrame = stop;
  }

  trace(who, what) {
    if (tracing.on) {
      process.stderr.write(`${String(this.now).padStart(8)} ${who}: ${String(typeof what === "string" ? what : JSON.stringify(what)).slice(0, 400)}\n`);
    }
  }

  failed(owner, error) {
    const words = String(error?.stack ?? error);
    if (owner?.dead || owner?.orphan) {
      return;
    }
    this.faults.push(`an error nobody caught in ${owner?.name ?? "the extension"}: ${words.split("\n").slice(0, 3).join(" ")}`);
  }

  native(message) {
    if (!this.helper) {
      return null;
    }
    if (message.op !== "judge") {
      if (!this.running) {
        return { error: "not_running" };
      }
      if (message.op === "unlock") {
        this.unlocks += 1;
        return { ok: this.locked ? "opened" : "unlocked" };
      }
      if (this.locked) {
        return { error: "locked" };
      }
    }
    const reply = this.bridge({ native: message });
    this.heard.push({ message, reply });
    this.trace("helper", { op: message.op, reply });
    return reply;
  }

  pending(label, owner, millis) {
    const entry = { label, owner, since: this.now };
    this.waiting.add(entry);
    const done = () => this.waiting.delete(entry);
    return { entry, done, millis };
  }

  deliver(target, message, sender, resolve, reject) {
    const listeners = target.listeners;
    if (target.dead || !listeners.length) {
      reject(new Error("Could not establish connection. Receiving end does not exist."));
      return;
    }
    let answered = false;
    let waits = false;
    const reply = (value) => {
      if (!answered) {
        answered = true;
        target.answering?.delete(reject);
        this.at(this.hop(), () => resolve(copy(value)));
      }
    };
    for (const listener of listeners) {
      try {
        waits = listener(copy(message), sender, reply) === true || waits;
      } catch (error) {
        this.failed(target, error);
      }
    }
    if (!answered && !waits) {
      answered = true;
      this.at(this.hop(), () => resolve(undefined));
    } else if (!answered) {
      target.answering?.add(reject);
    }
  }

  api(owner, sender) {
    const send = (label, run) =>
      new Promise((resolve, reject) => {
        if (owner.dead) {
          return;
        }
        const { done } = this.pending(label, owner);
        const settle = (finish) => (value) => {
          done();
          if (!owner.dead) {
            finish(value);
          }
        };
        owner.arrives = Math.max(owner.arrives ?? 0, this.now + this.hop());
        this.at(owner.arrives - this.now, () => run(settle(resolve), settle(reject)));
      });
    const area = (map) => ({
      get: async (keys) => {
        const wanted = typeof keys === "string" ? [keys] : keys;
        return Object.fromEntries(wanted.filter((key) => map().has(key)).map((key) => [key, copy(map().get(key))]));
      },
      set: async (values) => {
        for (const [key, value] of Object.entries(copy(values))) {
          map().set(key, value);
        }
      },
      remove: async (keys) => {
        for (const key of [].concat(keys)) {
          map().delete(key);
        }
      },
    });
    const listen = (list) => ({ addListener: (listener) => list.push(listener) });
    const tabOf = (id) => this.tabs.find((tab) => tab.id === id && !tab.closed);
    const api = {
      runtime: {
        id: EXTENSION,
        getURL: (name) => `${ROOT}${name}`,
        onMessage: listen(owner.listeners),
        sendMessage: (message) => {
          if (owner.orphan) {
            throw new Error("Extension context invalidated.");
          }
          const sent = copy(message);
          if (owner.kind === "worker") {
            this.clipboard = sent.op === "clear" && this.clipboard === sent.value ? "" : this.clipboard;
            return Promise.resolve();
          }
          const from = sender();
          if (owner.kind === "menu" && ["menu-items", "menu-state"].includes(message.op) && this.active !== owner.tab && this.now - owner.tab.turnedAt > HIDDEN_MILLIS) {
            owner.tab.unseen += 1;
            if (owner.tab.unseen > MOST_UNSEEN) {
              this.faults.push(`the menu of a hidden tab keeps asking "${message.op}"`);
            }
          }
          this.sent.push({ from: owner.kind, message: sent });
          this.trace(owner.name, sent);
          return send(`${owner.name} asked "${message.op}"`, (resolve, reject) => {
            this.wake();
            const watch = (value) => {
              if (owner.kind !== "popup") {
                this.sent.push({ from: "worker", to: owner.kind, answering: sent.op, message: copy(value) ?? null });
              }
              resolve(value);
            };
            this.deliver(this.worker, sent, from, watch, reject);
          });
        },
        sendNativeMessage: (host, message) =>
          send(`${owner.name} asked the helper for "${message.op}"`, (resolve, reject) => {
            const reply = this.native(copy(message));
            this.at(this.latency(20), () => (reply ? resolve(reply) : reject(new Error("Specified native messaging host not found."))));
          }),
        onInstalled: listen(owner.installed ?? []),
        onUpdateAvailable: { addListener() {} },
        getManifest: () => copy(manifest),
      },
      i18n: {
        getMessage: (name, values = []) => {
          const found = messages[name];
          const given = [].concat(values);
          const place = (text) => text.replace(/\$(\d)/g, (_, index) => given[index - 1] ?? "");
          return found ? found.message.replace(/\$(\w+)\$/g, (whole, key) => place(found.placeholders?.[key.toLowerCase()]?.content ?? whole)) : "";
        },
        getUILanguage: () => "en",
      },
      permissions: { contains: async () => false, request: async () => false },
      offscreen: { hasDocument: async () => true, closeDocument: async () => {} },
      storage: { session: area(() => this.session), local: area(() => this.local) },
      tabs: {
        create: async ({ url }) => ({ id: -1, url }),
        get: async (id) => {
          const tab = tabOf(id);
          if (!tab) {
            throw new Error(`No tab with id: ${id}.`);
          }
          return { id, url: tab.url };
        },
        query: async ({ url }) => (url ? this.tabs.filter((tab) => !tab.closed && tab.content) : [this.active]).map((tab) => ({ id: tab.id, url: tab.url })),
        sendMessage: (id, message) =>
          send(`the worker told the page "${message.op}"`, (resolve, reject) => {
            const target = tabOf(id)?.content;
            if (!target || target.orphan) {
              reject(new Error("Could not establish connection. Receiving end does not exist."));
              return;
            }
            const sent = copy(message);
            this.sent.push({ from: "worker", to: "content", message: sent });
            this.trace("the worker to the page", sent);
            this.deliver(target, sent, { id: EXTENSION }, resolve, reject);
          }),
        onRemoved: listen(owner.removed ?? []),
      },
      scripting: {
        executeScript: ({ target }) => {
          throw new Error(`unexpected script for ${target.tabId}`);
        },
      },
    };
    api.scripting.executeScript = ({ target, args, files }) =>
      send(`the worker ran "${files ?? args[0]}" in the page`, (resolve, reject) => {
        const tab = tabOf(target.tabId);
        if (!tab?.content || tab.loading) {
          reject(new Error("Cannot access contents of the page."));
          return;
        }
        if (files) {
          if (files.includes("content.js")) {
            tab.inject(files);
          }
          resolve([]);
          return;
        }
        const run = tab.content.orphan ? null : tab.window.tesseraPage;
        if (!run) {
          resolve([{ result: undefined }]);
          return;
        }
        const result = args[0] === "elements" ? null : copy(run(...copy(args)));
        this.at(this.hop(), () => resolve([{ result }]));
      });
    return api;
  }

  basics(window, owner) {
    this.timers(window, owner);
    window.Date.now = () => EPOCH + Math.floor(this.now);
    return window;
  }

  wake() {
    if (this.worker && !this.worker.dead) {
      return;
    }
    const worker = { name: "the worker", kind: "worker", listeners: [], removed: [], installed: [], answering: new Set(), dead: false };
    this.worker = worker;
    const context = vm.createContext({ console, URL, structuredClone, TextEncoder, TextDecoder, btoa, atob, crypto: globalThis.crypto });
    context.globalThis = context;
    this.basics(vm.runInContext("globalThis", context), worker);
    context.navigator = { userAgentData: { brands: [{ brand: "Chromium" }] }, clipboard: this.clipboards(), locks: this.locks };
    context.chrome = this.api(worker, () => ({ id: EXTENSION, url: `${ROOT}background.js` }));
    context.importScripts = (...names) => names.forEach((name) => script(name).runInContext(context));
    script("background.js").runInContext(context);
  }

  clipboards() {
    return {
      readText: async () => this.clipboard,
      writeText: async (text) => {
        this.clipboard = text;
      },
    };
  }

  lock() {
    this.locked = true;
  }

  unlock() {
    this.locked = false;
  }

  async restart(gap) {
    this.running = false;
    await this.pass(gap);
    this.running = true;
    this.locked = true;
  }

  turnHelper(there) {
    this.helper = there;
  }

  turnTo(tab) {
    this.active = tab;
  }

  busy() {
    return [...this.waiting].some((entry) => entry.owner === this.worker) || Boolean(this.worker?.answering.size);
  }

  sleep() {
    if (this.worker && !this.worker.dead && !this.busy()) {
      this.worker.dead = true;
      return true;
    }
    return false;
  }

  reinstall() {
    const refused = this.worker ? [...this.worker.answering] : [];
    if (this.worker) {
      this.worker.dead = true;
    }
    for (const tab of this.tabs) {
      if (tab.content) {
        tab.content.orphan = true;
        tab.content.listeners.length = 0;
      }
      tab.menu?.close();
    }
    this.closePopup();
    this.waiting.clear();
    this.session.clear();
    refused.forEach((reject) => reject(new Error("The message port closed before a response was received.")));
    this.wake();
    this.worker.installed.forEach((listener) => listener({ reason: "update" }));
  }

  dom(html, url, owner, prepare) {
    const console = new VirtualConsole();
    console.on("log", (...words) => this.trace(owner.name, words.join(" ")));
    console.on("jsdomError", (error) => {
      if (error.type !== "not-implemented") {
        this.failed(owner, error.cause ?? error);
      }
    });
    const dom = new JSDOM(html, { url, runScripts: "outside-only", virtualConsole: console, contentType: "text/html" });
    const window = dom.window;
    this.basics(window, owner);
    Object.defineProperty(window, "performance", { value: { now: () => this.now, timeOrigin: EPOCH + this.now + this.order / 1000 }, configurable: true });
    layout(window);
    const shown = () => !owner.tab || this.active === owner.tab;
    Object.defineProperty(window.document, "hidden", { get: () => !shown() });
    Object.defineProperty(window.document, "visibilityState", { get: () => (shown() ? "visible" : "hidden") });
    prepare?.(window);
    return dom;
  }

  async openPopup() {
    this.closePopup();
    const tab = this.active;
    const owner = { name: "the popup", kind: "popup", listeners: [], dead: false };
    const dom = this.dom(PAGES["popup.html"], `${ROOT}popup.html`, owner);
    const window = dom.window;
    window.chrome = this.api(owner, () => ({ id: EXTENSION, url: `${ROOT}popup.html` }));
    Object.defineProperty(window.navigator, "clipboard", { value: this.clipboards(), configurable: true });
    Object.defineProperty(window.navigator, "locks", { value: this.locks, configurable: true });
    window.close = () => this.closePopup();
    this.popup = { window, owner, tab };
    runAll("popup.html", dom.getInternalVMContext());
    await this.pass(1500);
    return this.popupRows().map((row) => ({ title: row.querySelector(".title").textContent, subtitle: row.querySelector(".subtitle").textContent, fills: Boolean(row.querySelector("button.primary")) }));
  }

  popupRows() {
    return this.popup ? [...this.popup.window.document.querySelectorAll("#list:not([hidden]) .row")] : [];
  }

  popupFill(index) {
    this.active.fire(this.popupRows()[index].querySelector("button.primary"), "MouseEvent", "click");
  }

  closePopup() {
    if (this.popup) {
      this.retire(this.popup.owner);
      this.popup = null;
    }
  }

  retire(owner) {
    owner.dead = true;
    for (const reject of owner.answering ?? []) {
      this.at(1, () => reject(new Error("The message port closed before a response was received.")));
    }
    for (const entry of [...this.waiting]) {
      if (entry.owner === owner) {
        this.waiting.delete(entry);
      }
    }
  }

  openTab() {
    const tab = new Tab(this);
    this.tabs.push(tab);
    this.active = tab;
    return tab;
  }

  closeTab(tab) {
    tab.unload();
    tab.closed = true;
    this.wake();
    this.worker.removed.forEach((listener) => listener(tab.id));
    this.active = this.tabs.find((other) => !other.closed) ?? this.openTab();
  }

  end() {
    this.events.length = 0;
    this.closePopup();
    this.tabs.forEach((tab) => tab.unload());
    if (this.worker) {
      this.worker.dead = true;
    }
  }
}

function hiddenBy(node) {
  for (let at = node; at; at = at.parentElement ?? at.getRootNode().host ?? null) {
    const style = at.style;
    if (at.hidden || (style && (style.display === "none" || style.visibility === "hidden" || style.opacity === "0"))) {
      return true;
    }
  }
  return false;
}

function layout(window) {
  const places = new WeakMap();
  let next = 0;
  const box = (node) => {
    if (node.localName === "iframe") {
      const size = (name) => parseFloat(node.style[name]) || 0;
      return new window.DOMRect(size("left"), size("top"), size("width"), size("height"));
    }
    for (let at = node; at; at = at.parentElement ?? at.getRootNode().host ?? null) {
      if (at.hidden || at.style?.display === "none") {
        return new window.DOMRect(0, 0, 0, 0);
      }
    }
    if (!places.has(node)) {
      places.set(node, next++);
    }
    const far = node.dataset?.far ? -9999 : 0;
    return new window.DOMRect(40 + far, 60 + (places.get(node) % 9) * 50, 240, 30);
  };
  window.DOMRect ??= class {
    constructor(x, y, width, height) {
      Object.assign(this, { x, y, width, height, left: x, top: y, right: x + width, bottom: y + height });
    }
  };
  const { Element, HTMLElement, HTMLInputElement, Document } = window;
  Element.prototype.getBoundingClientRect = function () {
    return box(this);
  };
  Element.prototype.checkVisibility = function () {
    return this.isConnected && !hiddenBy(this);
  };
  Element.prototype.scrollIntoView = function () {};
  Object.defineProperty(HTMLElement.prototype, "innerText", {
    configurable: true,
    get() {
      return hiddenBy(this) ? "" : this.textContent;
    },
    set(value) {
      this.textContent = value;
    },
  });
  if (!("inputMode" in HTMLInputElement.prototype)) {
    Object.defineProperty(HTMLElement.prototype, "inputMode", { configurable: true, get() { return this.getAttribute("inputmode") ?? ""; } });
  }
  window.getComputedStyle = (node) => {
    const style = node.style ?? {};
    const value = (name, usual) => style[name] || usual;
    return {
      display: node.hidden ? "none" : value("display", "block"),
      visibility: value("visibility", "visible"),
      opacity: value("opacity", "1"),
      filter: value("filter", "none"),
      content: "none",
      clip: "auto",
      clipPath: "none",
      transform: "none",
      position: value("position", "static"),
      overflowX: "visible",
      overflowY: "visible",
      paddingBottom: "0px",
      getPropertyValue: () => "",
    };
  };
  Document.prototype.elementFromPoint = function () {
    return this.querySelector("tessera-inline") ?? this.body;
  };
  window.IntersectionObserverEntry = class {
    get isVisible() {
      return true;
    }
  };
  window.IntersectionObserver = class {
    constructor(report) {
      this.report = report;
    }

    observe() {
      window.setTimeout(() => this.report([{ isVisible: true }]), 1);
    }

    disconnect() {}
  };
}

let tabs = 0;

class Tab {
  constructor(world) {
    this.world = world;
    this.id = ++tabs;
    this.url = "about:blank";
    this.content = null;
    this.window = null;
    this.menu = null;
    this.page = null;
    this.roots = [];
    this.loading = false;
    this.closed = false;
    this.acted = -Infinity;
    this.turnedAt = -Infinity;
    this.unseen = 0;
  }

  turned() {
    this.turnedAt = this.world.now;
    this.unseen = 0;
    for (const window of [this.window, this.menu?.window]) {
      window?.document.dispatchEvent(new window.Event("visibilitychange"));
    }
  }

  unload() {
    this.menu?.close();
    if (this.content) {
      this.world.retire(this.content);
      this.window.close();
    }
    this.content = null;
    this.window = null;
  }

  load(page) {
    const world = this.world;
    this.unload();
    this.page = page;
    this.url = page.url;
    this.roots = [];
    this.loading = true;
    const content = { name: "the page script", kind: "content", listeners: [], answering: new Set(), dead: false, tab: this };
    this.content = content;
    const dom = world.dom(page.html, page.url, content);
    const window = dom.window;
    this.window = window;
    this.context = dom.getInternalVMContext();
    window.chrome = world.api(content, () => ({ id: EXTENSION, tab: { id: this.id }, frameId: 0, url: this.url }));
    const attach = window.Element.prototype.attachShadow;
    const tab = this;
    window.Element.prototype.attachShadow = function (options) {
      const root = attach.call(this, options);
      if (this.localName === "tessera-inline") {
        tab.roots.push({ host: this, root });
        const append = root.append;
        root.append = function (...nodes) {
          append.apply(root, nodes);
          nodes.filter((node) => node.localName === "iframe").forEach((node) => new Menu(tab, node));
        };
      }
      return root;
    };
    window.document.hasFocus = () => world.active === tab && !world.popup && !tab.menu?.focused;
    Object.defineProperty(window.navigator, "userActivation", { configurable: true, value: { get isActive() { return world.now - tab.acted < 5000; } } });
    page.start(window, this);
    script("early.js").runInContext(dom.getInternalVMContext());
    world.at(world.slow ? 700 : 20, () => {
      this.loading = false;
      if (!content.orphan) {
        for (const name of manifest.content_scripts.find(({ js }) => js.includes("content.js")).js) {
          script(name).runInContext(dom.getInternalVMContext());
        }
      }
    }, content);
  }

  inject(files) {
    const content = { name: "the page script", kind: "content", listeners: [], answering: new Set(), dead: false, tab: this };
    this.menu?.close();
    this.world.retire(this.content);
    this.content = content;
    this.world.timers(this.window, content);
    this.window.chrome = this.world.api(content, () => ({ id: EXTENSION, tab: { id: this.id }, frameId: 0, url: this.url }));
    files.forEach((name) => script(name).runInContext(this.context));
  }

  fire(target, kind, type, details = {}) {
    const window = target.ownerDocument?.defaultView ?? target.defaultView ?? target;
    const event = new window[kind](type, { bubbles: true, cancelable: true, composed: true, ...details });
    const inner = implForWrapper(event);
    inner.isTrusted = true;
    implForWrapper(target)._dispatch(inner);
    return !event.defaultPrevented;
  }

  focused() {
    let active = this.window.document.activeElement;
    while (active?.shadowRoot?.activeElement) {
      active = active.shadowRoot.activeElement;
    }
    return active;
  }

  click(target) {
    this.acted = this.world.now;
    this.fire(target, this.window.PointerEvent ? "PointerEvent" : "MouseEvent", "pointerdown");
    if (!target.isConnected) {
      return;
    }
    if (this.fire(target, "MouseEvent", "mousedown")) {
      if (["input", "select", "button"].includes(target.localName)) {
        target.focus();
      } else {
        this.focused()?.blur?.();
      }
    }
    this.fire(target, "MouseEvent", "mouseup");
    this.fire(target, "MouseEvent", "click");
  }

  clickBeside() {
    this.click(this.window.document.body);
  }

  key(name, alt = false) {
    this.acted = this.world.now;
    const target = this.focused();
    if (!target) {
      return;
    }
    const allowed = this.fire(target, "KeyboardEvent", "keydown", { key: name, altKey: alt });
    if (allowed && name === "Enter" && target.localName === "input") {
      const button = (target.form ?? this.window.document).querySelector("button[type=submit], button:not([type])");
      if (target.form && button) {
        this.fire(button, "MouseEvent", "click");
      }
    } else if (allowed && name === "Tab") {
      const fields = this.page.fields().filter((field) => field.isConnected && !hiddenBy(field));
      fields[(fields.indexOf(target) + 1) % fields.length]?.focus();
    }
    if (this.window && target.isConnected) {
      this.fire(this.focused() ?? target, "KeyboardEvent", "keyup", { key: name });
    }
  }

  type(text) {
    this.acted = this.world.now;
    const field = this.focused();
    if (field?.localName !== "input") {
      return null;
    }
    const setter = Object.getOwnPropertyDescriptor(this.window.HTMLInputElement.prototype, "value").set;
    setter.call(field, "");
    const parts = text.length > 3 ? [text.slice(0, 1), text.slice(0, 3), text] : [text];
    for (const part of parts) {
      if (this.fire(field, "KeyboardEvent", "keydown", { key: part.at(-1) })) {
        setter.call(field, part);
        this.fire(field, "InputEvent", "input", { cancelable: false, inputType: "insertText", data: part.at(-1) });
      }
      this.fire(field, "KeyboardEvent", "keyup", { key: part.at(-1) });
    }
    return field;
  }

  inline() {
    const shown = this.roots.filter(({ host }) => host.isConnected);
    const frames = shown.flatMap(({ root }) => [...root.querySelectorAll("iframe")]);
    const notices = shown.flatMap(({ root }) => [...root.querySelectorAll(".notice")]);
    return { frames, notices };
  }

  notice() {
    const [notice] = this.inline().notices;
    if (!notice) {
      return null;
    }
    const buttons = [...notice.querySelectorAll("button")];
    return { node: notice, title: notice.querySelector("strong")?.textContent ?? "", detail: notice.querySelector("span")?.textContent ?? "", buttons: buttons.map((button) => button.textContent), press: (index) => this.fire(buttons[index], "MouseEvent", "click") };
  }
}


class Menu {
  constructor(tab, frame) {
    this.tab = tab;
    this.frame = frame;
    this.focused = false;
    this.born = tab.world.now;
    this.owner = { name: "the menu", kind: "menu", listeners: [], dead: false, tab };
    tab.menu?.close();
    tab.menu = this;
    const world = tab.world;
    const outer = this;
    const dom = world.dom(PAGES["menu.html"], frame.src, this.owner);
    this.window = dom.window;
    this.window.chrome = world.api(this.owner, () => ({ id: EXTENSION, tab: { id: tab.id }, frameId: 7, url: frame.src }));
    this.window.document.hasFocus = () => this.focused;
    Object.defineProperty(frame, "contentWindow", {
      configurable: true,
      value: {
        postMessage: (data) => {
          const sent = copy(data);
          world.at(1, () => {
            const event = new outer.window.MessageEvent("message", { data: sent, source: outer.window });
            outer.window.dispatchEvent(event);
          }, outer.owner);
        },
      },
    });
    world.at(world.latency(60), () => {
      runAll("menu.html", dom.getInternalVMContext());
      if (frame.isConnected) {
        frame.dispatchEvent(new tab.window.Event("load"));
      }
    }, this.owner);
    const remove = frame.remove;
    frame.remove = () => {
      remove.call(frame);
      this.close();
    };
  }

  close() {
    if (!this.owner.dead) {
      this.tab.world.retire(this.owner);
      this.window.close();
    }
    if (this.tab.menu === this) {
      this.tab.menu = null;
    }
  }

  view() {
    const page = this.window.document;
    const list = page.getElementById("list");
    const state = page.getElementById("state");
    const rows = list.hidden ? [] : [...list.children].map((row) => ({ node: row, title: row.querySelector(".title")?.textContent, subtitle: row.querySelector(".subtitle")?.textContent, active: row.getAttribute("aria-selected") === "true" }));
    return { state: state.hidden ? "list" : state.dataset.state, rows, unlock: page.getElementById("unlock") };
  }

  press(node) {
    this.focused = true;
    this.tab.acted = this.tab.world.now;
    this.tab.fire(node, "MouseEvent", "click");
  }
}

module.exports = { World, KEY, tracing };
