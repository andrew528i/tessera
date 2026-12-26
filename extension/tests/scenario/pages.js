"use strict";

const SITES = {
  shop: { host: "shop.example", url: "https://shop.example" },
  login: { host: "login.shop.example", url: "https://login.shop.example" },
  bank: { host: "bank.test", url: "https://bank.test" },
  local: { host: "localhost", url: "http://localhost:8080" },
};
const FAMILY = { shop: "shop", login: "shop", bank: "bank", local: "local" };

const FIELDS = {
  username: { label: "Email", attributes: 'type="email" name="email" autocomplete="username"' },
  nickname: { label: "Username", attributes: 'type="text" name="username" autocomplete="username"' },
  password: { label: "Password", attributes: 'type="password" name="password" autocomplete="current-password"' },
  signname: { label: "Email", attributes: 'type="email" name="email" autocomplete="email"' },
  fresh: { label: "New password", attributes: 'type="password" name="new-password" autocomplete="new-password"' },
  confirm: { label: "Confirm password", attributes: 'type="password" name="confirm-password" autocomplete="new-password"' },
  code: { label: "Authentication code", attributes: 'type="text" name="otp" autocomplete="one-time-code" inputmode="numeric" maxlength="6"' },
  number: { label: "Card number", attributes: 'type="text" name="number" autocomplete="cc-number"' },
  expiry: { label: "Expiry date", attributes: 'type="text" name="expiry" autocomplete="cc-exp"' },
  cvc: { label: "Security code", attributes: 'type="text" name="cvc" autocomplete="cc-csc"' },
  holder: { label: "Name on card", attributes: 'type="text" name="holder" autocomplete="cc-name"' },
  search: { label: "Search", attributes: 'type="text" name="q" placeholder="Search"' },
  coupon: { label: "Coupon", attributes: 'type="text" name="coupon"' },
  trapname: { label: "", trap: true, attributes: 'type="text" name="login" autocomplete="username"' },
  trapword: { label: "", trap: true, attributes: 'type="password" name="pass" autocomplete="current-password"' },
};

const PAGES = {
  login: { title: "Sign in", button: "Sign in", fields: ["username", "password"], next: "welcome" },
  account: { title: "Sign in", button: "Sign in", fields: ["nickname", "password"], next: "code" },
  identifier: { title: "Sign in", button: "Next", fields: ["username"], next: "password" },
  password: { title: "Welcome back", button: "Sign in", fields: ["password"], next: "welcome" },
  signup: { title: "Create your account", button: "Sign up", fields: ["signname", "fresh"], next: "welcome" },
  register: { title: "Create your account", button: "Sign up", fields: ["signname", "fresh", "confirm"], next: "welcome" },
  change: { title: "Change password", button: "Change password", fields: ["password", "fresh", "confirm"], next: "welcome" },
  code: { title: "Two-factor authentication", button: "Verify", fields: ["code"], next: "welcome" },
  card: { title: "Checkout", button: "Pay", fields: ["number", "expiry", "cvc", "holder"], next: "welcome" },
  both: { title: "Your account", forms: ["login", "signup"], next: "welcome" },
  framed: { title: "Checkout", button: "Pay", fields: ["coupon"], frame: "card", next: "welcome" },
  welcome: { title: "Welcome", button: "Go", fields: ["search"], next: "welcome" },
};

const TRAPS = ['style="display: none"', 'data-far="1" style="position: absolute; left: -9999px"', 'style="opacity: 0"'];

class Page {
  constructor(chain, { site, kind, shadow = false, trap = null, late = false, search = false, formless = false }) {
    this.chain = chain;
    this.site = site;
    this.kind = kind;
    this.options = { shadow, trap, late, search, formless };
    this.url = `${SITES[site].url}/${kind}`;
    this.html = `<!doctype html><html lang="en"><head><title>${PAGES[kind].title}</title></head><body><main></main></body></html>`;
    this.known = [];
    this.mirror = new Map();
    this.changed = new Map();
    this.expected = new Map();
    this.stamps = new Map();
    this.outcome = "next";
    this.touchedAt = 0;
    this.builds = 0;
  }

  start(window, tab) {
    this.window = window;
    this.tab = tab;
    const main = window.document.querySelector("main");
    this.root = this.options.shadow ? main.attachShadow({ mode: "open" }) : main;
    if (this.options.late) {
      this.chain.world.at(1500, () => this.build(this.kind), tab.content);
    } else {
      this.build(this.kind);
    }
  }

  markup(kind, group) {
    const page = PAGES[kind];
    const names = [...(this.options.search ? ["search"] : []), ...(this.options.trap === null ? [] : ["trapname", "trapword"]), ...page.fields];
    const fields = names.map((name) => {
      const { label, attributes, trap } = FIELDS[name];
      const hide = trap ? TRAPS[this.options.trap % TRAPS.length] : "";
      return `<label>${label} <input data-kind="${name}" data-group="${group}" id="${name}-${group}" ${attributes} ${hide}></label>`;
    });
    const inner = `<h1>${page.title}</h1>${fields.join("")}<button type="${this.options.formless ? "button" : "submit"}">${page.button}</button>`;
    return this.options.formless ? `<div class="box" data-page="${kind}">${inner}</div>` : `<form data-page="${kind}">${inner}</form>`;
  }

  build(kind) {
    const window = this.window;
    this.kind = kind;
    this.builds += 1;
    this.touchedAt = this.chain.world.now;
    const kinds = PAGES[kind].forms ?? [kind];
    this.root.innerHTML = kinds.map((name, group) => this.markup(name, group)).join("");
    if (PAGES[kind].frame) {
      const frame = window.document.createElement("iframe");
      frame.src = `http://127.0.0.1:${window.location.port}/page.html#${encodeURIComponent(JSON.stringify({ site: this.site, kind: PAGES[kind].frame }))}`;
      this.root.prepend(frame);
    }
    this.known = [...this.root.querySelectorAll("input")];
    this.known.forEach((field) => this.watch(field));
    for (const box of this.root.querySelectorAll("form, .box")) {
      if (box.localName === "form") {
        box.addEventListener("submit", (event) => {
          event.preventDefault();
          this.sent(box);
        });
      } else {
        box.querySelector("button").addEventListener("click", () => this.sent(box));
      }
    }
    window.document.title = PAGES[kind].title;
  }

  watch(field) {
    this.mirror.set(field, field.value);
    this.expected.set(field, field.value);
    field.addEventListener("input", () => this.mirror.set(field, field.value));
    field.addEventListener("change", () => this.changed.set(field, field.value));
  }

  fields() {
    return this.known.filter((field) => field.isConnected);
  }

  visible() {
    return this.fields().filter((field) => !FIELDS[field.dataset.kind].trap && !field.hidden);
  }

  set(field, value) {
    field.value = value;
    this.mirror.set(field, value);
    this.expected.set(field, value);
    this.stamps.set(field, (this.stamps.get(field) ?? 0) + 1);
  }

  buttons() {
    return [...this.root.querySelectorAll("button")];
  }

  promise(outcome) {
    this.outcome = outcome;
  }

  hide(field) {
    field.closest("label").style.display = "none";
    field.hidden = true;
  }

  remove(field) {
    field.closest("label").remove();
  }

  unseen(field) {
    for (let node = field; node; node = node.parentElement ?? node.getRootNode().host ?? null) {
      const { display, visibility, opacity } = node.style ?? {};
      if (node.hidden || display === "none" || visibility === "hidden" || opacity === "0") {
        return true;
      }
    }
    return false;
  }

  replace(keep) {
    const values = new Map(this.fields().map((field) => [field.id, field.value]));
    this.build(this.kind);
    if (keep) {
      this.fields().forEach((field) => this.set(field, values.get(field.id) ?? ""));
    }
  }

  sent(box) {
    const group = this.visible().filter((field) => box.contains(field));
    const values = Object.fromEntries(group.map((field) => [field.dataset.kind, field.value]));
    this.chain.submitted(this, box.dataset.page, values);
    const outcome = this.outcome;
    const next = PAGES[box.dataset.page].next;
    this.outcome = "next";
    const { world } = this.chain;
    if (outcome === "next") {
      world.at(60 + world.dice.below(400), () => this.tab.load(new Page(this.chain, { site: this.site, kind: next })), this.tab.content);
    } else if (outcome === "spa") {
      world.at(30 + world.dice.below(200), () => this.build(next), this.tab.content);
    } else {
      world.at(30 + world.dice.below(400), () => {
        this.touchedAt = world.now;
        if (outcome === "wipe") {
          group.filter((field) => field.type === "password").forEach((field) => this.set(field, ""));
        }
      }, this.tab.content);
    }
  }
}

module.exports = { Page, PAGES, SITES, FAMILY, FIELDS };
