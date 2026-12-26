"use strict";

const { spawn } = require("node:child_process");
const fs = require("node:fs");
const net = require("node:net");
const os = require("node:os");
const path = require("node:path");
const { inlineView, menuView } = require("./inline.js");

const CHROMIUM_ID = "fmjicmdijbdlkanalofapibkigndflbh";
const FIREFOX_ID = "tessera@panzer.dev";
const HOST = "dev.panzer.tessera";
const RECEIPT_MILLIS = 3000;
const KEYS = { ArrowDown: ["\ue015", 40], ArrowUp: ["\ue013", 38], Enter: ["\ue007", 13], Escape: ["\ue00c", 27], Tab: ["\ue004", 9] };
const pause = (millis) => new Promise((done) => setTimeout(done, millis));

async function until(what, check, millis = 30000) {
  for (const deadline = Date.now() + millis; ; await pause(100)) {
    const value = await Promise.resolve().then(check).catch(() => null);
    if (value) {
      return value;
    }
    if (Date.now() > deadline) {
      throw new Error(`timed out waiting for ${what}`);
    }
  }
}

class Firefox {
  constructor({ extension, host, environment, port }) {
    this.profile = fs.mkdtempSync(path.join(os.tmpdir(), "tessera-scenario-firefox-"));
    const prefs = {
      "marionette.port": port,
      "browser.shell.checkDefaultBrowser": false,
      "browser.aboutwelcome.enabled": false,
      "browser.startup.homepage_override.mstone": "ignore",
      "datareporting.policy.dataSubmissionEnabled": false,
      "toolkit.telemetry.reportingpolicy.firstRun": false,
      "app.update.disabledForTesting": true,
      "extensions.autoDisableScopes": 0,
      "extensions.webextensions.remote": false,
      "signon.rememberSignons": false,
    };
    fs.writeFileSync(path.join(this.profile, "user.js"), Object.entries(prefs).map(([name, value]) => `user_pref(${JSON.stringify(name)}, ${JSON.stringify(value)});\n`).join(""));
    for (const folder of [".mozilla/native-messaging-hosts", ".config/mozilla/native-messaging-hosts"]) {
      const target = path.join(os.homedir(), folder);
      fs.mkdirSync(target, { recursive: true });
      fs.writeFileSync(path.join(target, `${HOST}.json`), JSON.stringify({ name: HOST, description: "Tessera browser helper", path: host, type: "stdio", allowed_extensions: [FIREFOX_ID] }));
    }
    this.said = [];
    this.extension = extension;
    this.port = port;
    this.counter = 0;
    this.answers = new Map();
    this.process = spawn("firefox", ["--headless", "--marionette", "--remote-allow-system-access", "--no-remote", "--profile", this.profile, "about:blank"], { env: { ...environment, MOZ_REMOTE_ALLOW_SYSTEM_ACCESS: "1", MOZ_HEADLESS_WIDTH: "1280", MOZ_HEADLESS_HEIGHT: "900" }, stdio: "ignore" });
  }

  async start() {
    const socket = await until("Firefox", () => new Promise((done, fail) => {
      const tried = net.connect(this.port, "127.0.0.1", () => done(tried));
      tried.on("error", fail);
    }));
    let buffer = Buffer.alloc(0);
    socket.on("data", (chunk) => {
      buffer = Buffer.concat([buffer, chunk]);
      for (let colon = buffer.indexOf(58); colon > 0; colon = buffer.indexOf(58)) {
        const length = Number(buffer.subarray(0, colon));
        if (buffer.length < colon + 1 + length) {
          return;
        }
        const message = JSON.parse(buffer.subarray(colon + 1, colon + 1 + length));
        buffer = buffer.subarray(colon + 1 + length);
        if (Array.isArray(message)) {
          const [, counter, error, result] = message;
          const { done, fail } = this.answers.get(counter);
          this.answers.delete(counter);
          if (error) {
            fail(new Error(`${error.error}: ${error.message}`));
          } else {
            done(result);
          }
        }
      }
    });
    this.socket = socket;
    await this.call("WebDriver:NewSession", { capabilities: {}, strictFileInteractability: false });
    await this.call("Addon:Install", { path: this.extension, temporary: true });
    await pause(1500);
  }

  call(name, parameters = {}) {
    this.counter += 1;
    const body = JSON.stringify([0, this.counter, name, parameters]);
    return new Promise((done, fail) => {
      this.answers.set(this.counter, { done, fail });
      this.socket.write(`${Buffer.byteLength(body)}:${body}`);
    });
  }

  async script(source, { args = [], sandbox = null, chrome = false } = {}) {
    if (chrome) {
      await this.call("Marionette:SetContext", { value: "chrome" });
    }
    try {
      return (await this.call("WebDriver:ExecuteScript", { script: source, args, ...(sandbox ? { sandbox } : {}) })).value;
    } finally {
      if (chrome) {
        await this.call("Marionette:SetContext", { value: "content" });
      }
    }
  }

  async pair() {
    await this.script(`const { extension } = WebExtensionPolicy.getByID("${FIREFOX_ID}"); const page = [...extension.views].find((view) => view.viewType === "background").xulBrowser.contentWindow; page.wrappedJSObject.ask(Cu.cloneInto({ op: "pair", name: "Firefox" }, page)); return true;`, { chrome: true });
  }

  forget() {
    return this.script(`const { extension } = WebExtensionPolicy.getByID("${FIREFOX_ID}"); const page = [...extension.views].find((view) => view.viewType === "background")?.xulBrowser.contentWindow; if (!page) return true; const { storage } = page.wrappedJSObject.browser; return storage.session.clear().then(() => storage.local.remove("never")).then(() => true);`, { chrome: true });
  }

  run(source) {
    return this.script(`return (${source});`);
  }

  view() {
    return this.script(
      `const inlineView = ${inlineView}; const menuView = ${menuView};` +
        "const root = document.querySelector('tessera-inline')?.openOrClosedShadowRoot; if (!root) return null;" +
        "const view = inlineView(root); const page = root.querySelector('iframe')?.contentDocument; return { ...view, menu: page ? menuView(page) : null };",
      { sandbox: "system" },
    );
  }

  async open(url) {
    await this.call("WebDriver:Navigate", { url }).catch(() => {});
  }

  async click(x, y) {
    const actions = [{ type: "pointerMove", x: Math.round(x), y: Math.round(y), origin: "viewport" }, { type: "pointerDown", button: 0 }, { type: "pointerUp", button: 0 }];
    await this.call("WebDriver:PerformActions", { actions: [{ type: "pointer", id: "mouse", parameters: { pointerType: "mouse" }, actions }] });
    await this.call("WebDriver:ReleaseActions");
  }

  async keys(...values) {
    const down = values.map((value) => ({ type: "keyDown", value }));
    const up = values.toReversed().map((value) => ({ type: "keyUp", value }));
    await this.call("WebDriver:PerformActions", { actions: [{ type: "key", id: "keyboard", actions: [...down, ...up] }] });
    await this.call("WebDriver:ReleaseActions");
  }

  key(name, alt) {
    return this.keys(...(alt ? ["\ue00a"] : []), KEYS[name][0]);
  }

  async type(text) {
    await this.keys("\ue009", "a");
    for (const character of text) {
      await this.keys(character);
    }
  }

  async newTab() {
    const { handle } = await this.call("WebDriver:NewWindow", { type: "tab", focus: true });
    await this.turnTo(handle);
    return handle;
  }

  async firstTab() {
    return (await this.call("WebDriver:GetWindowHandle")).value;
  }

  turnTo(handle) {
    return this.call("WebDriver:SwitchToWindow", { handle, focus: true });
  }

  async closeTab() {
    await this.call("WebDriver:CloseWindow");
  }

  async sleep() {
    return this.script(`const { extension } = WebExtensionPolicy.getByID("${FIREFOX_ID}"); return extension.terminateBackground({ disableResetIdleForTest: true }).then(() => true);`, { chrome: true });
  }

  async reload() {
    await this.script(`const { AddonManager } = ChromeUtils.importESModule("resource://gre/modules/AddonManager.sys.mjs"); return AddonManager.getAddonByID("${FIREFOX_ID}").then((addon) => addon.reload()).then(() => true);`, { chrome: true });
    await pause(1500);
  }

  async shot(file) {
    fs.writeFileSync(file, Buffer.from((await this.call("WebDriver:TakeScreenshot", { full: false })).value, "base64"));
  }
}

class Chromium {
  constructor({ extension, host, environment, port, program }) {
    this.profile = fs.mkdtempSync(path.join(os.tmpdir(), "tessera-scenario-chromium-"));
    fs.mkdirSync(path.join(this.profile, "Default"));
    fs.writeFileSync(path.join(this.profile, "Default", "Preferences"), JSON.stringify({ extensions: { ui: { developer_mode: true } } }));
    for (const folder of [path.join(this.profile, "NativeMessagingHosts"), path.join(os.homedir(), ".config/BraveSoftware/Brave-Browser/NativeMessagingHosts")]) {
      fs.mkdirSync(folder, { recursive: true });
      fs.writeFileSync(path.join(folder, `${HOST}.json`), JSON.stringify({ name: HOST, description: "Tessera browser helper", path: host, type: "stdio", allowed_origins: [`chrome-extension://${CHROMIUM_ID}/`] }));
    }
    this.port = port;
    this.said = [];
    this.process = spawn(program, ["--headless=new", "--no-sandbox", `--remote-debugging-port=${port}`, "--remote-allow-origins=*", `--user-data-dir=${this.profile}`, `--load-extension=${extension}`, `--disable-extensions-except=${extension}`, "--no-first-run", "--no-default-browser-check", "--password-store=basic", "--disable-features=PasswordManager", "--window-size=1280,900", "about:blank"], { env: environment, stdio: "ignore" });
  }

  async targets() {
    return (await fetch(`http://127.0.0.1:${this.port}/json`)).json();
  }

  async start() {
    const first = await until("Chromium", async () => (await this.targets()).find((target) => target.type === "page" && target.url === "about:blank"));
    this.first = first.id;
    await this.turnTo(first.id);
  }

  async connect(target) {
    const socket = new WebSocket(target.webSocketDebuggerUrl);
    await new Promise((done, fail) => {
      socket.onopen = done;
      socket.onerror = () => fail(new Error("the DevTools connection was refused"));
    });
    const answers = new Map();
    let counter = 0;
    socket.onmessage = ({ data }) => {
      const reply = JSON.parse(data);
      if (["Runtime.consoleAPICalled", "Runtime.exceptionThrown", "Log.entryAdded"].includes(reply.method)) {
        const { args, exceptionDetails, entry } = reply.params;
        this.said.push(entry?.text ?? exceptionDetails?.exception?.description ?? args?.map((arg) => arg.value ?? arg.description).join(" "));
      }
      const waiting = answers.get(reply.id);
      if (waiting) {
        answers.delete(reply.id);
        if (reply.error) {
          waiting.fail(new Error(reply.error.message));
        } else {
          waiting.done(reply.result);
        }
      }
    };
    socket.onclose = () => answers.forEach(({ fail }) => fail(new Error("the DevTools connection closed")));
    return {
      call: (method, params = {}) =>
        new Promise((done, fail) => {
          counter += 1;
          answers.set(counter, { done, fail });
          socket.send(JSON.stringify({ id: counter, method, params }));
        }),
      close: () => socket.close(),
    };
  }

  async evaluate(session, expression) {
    const { result, exceptionDetails } = await session.call("Runtime.evaluate", { expression, returnByValue: true, awaitPromise: true });
    if (exceptionDetails) {
      throw new Error(exceptionDetails.exception?.description ?? exceptionDetails.text);
    }
    return result.value;
  }

  async worker(expression) {
    const target = await until("the worker", async () => {
      const found = (await this.targets()).find((candidate) => candidate.type === "service_worker" && candidate.url.includes(CHROMIUM_ID));
      return found;
    });
    const session = await this.connect(target);
    try {
      return await this.evaluate(session, expression);
    } finally {
      session.close();
    }
  }

  pair() {
    return until("the worker's scripts", () => this.worker(`pairingKey().then((token) => { chrome.runtime.sendNativeMessage("${HOST}", { op: "pair", name: "Chromium", token }); return true; })`));
  }

  forget() {
    return this.worker('chrome.storage.session.clear().then(() => chrome.storage.local.remove("never"))');
  }

  run(source) {
    return this.evaluate(this.session, `(${source})`);
  }

  async view() {
    const { root } = await this.session.call("DOM.getDocument", { depth: -1, pierce: true });
    const found = [];
    const stack = [root];
    while (stack.length) {
      const node = stack.pop();
      if (node.localName === "tessera-inline") {
        found.push(...(node.shadowRoots ?? []));
      } else {
        stack.push(...(node.children ?? []), ...(node.shadowRoots ?? []));
      }
    }
    if (!found.length) {
      return null;
    }
    const { object } = await this.session.call("DOM.resolveNode", { backendNodeId: found[0].backendNodeId });
    const { result } = await this.session.call("Runtime.callFunctionOn", { objectId: object.objectId, functionDeclaration: `function () { const inlineView = ${inlineView}; return inlineView(this); }`, returnByValue: true });
    const view = result.value;
    const token = view.frames[0]?.src.split("#")[1];
    const target = token && (await this.targets()).find((candidate) => candidate.url.endsWith(`#${token}`));
    if (!target) {
      return { ...view, menu: null };
    }
    const session = await this.connect(target);
    try {
      return { ...view, menu: await this.evaluate(session, `(${menuView})(document)`) };
    } finally {
      session.close();
    }
  }

  async open(url) {
    await this.session.call("Page.navigate", { url });
  }

  async click(x, y) {
    for (const type of ["mouseMoved", "mousePressed", "mouseReleased"]) {
      await Promise.race([this.session.call("Input.dispatchMouseEvent", { type, x, y, button: "left", clickCount: 1 }), pause(RECEIPT_MILLIS)]);
    }
  }

  async key(name, alt) {
    const details = { key: name, code: name, windowsVirtualKeyCode: KEYS[name][1], modifiers: alt ? 1 : 0 };
    await this.session.call("Input.dispatchKeyEvent", { type: "keyDown", ...details, ...(name === "Enter" ? { text: "\r" } : {}) });
    await this.session.call("Input.dispatchKeyEvent", { type: "keyUp", ...details });
  }

  async type(text) {
    await this.session.call("Input.dispatchKeyEvent", { type: "rawKeyDown", key: "a", code: "KeyA", windowsVirtualKeyCode: 65, modifiers: 2, commands: ["selectAll"] });
    await this.session.call("Input.dispatchKeyEvent", { type: "keyUp", key: "a", code: "KeyA", windowsVirtualKeyCode: 65, modifiers: 2 });
    for (const character of text) {
      await this.session.call("Input.dispatchKeyEvent", { type: "char", text: character });
    }
  }

  async newTab() {
    const target = await (await fetch(`http://127.0.0.1:${this.port}/json/new?about:blank`, { method: "PUT" })).json();
    await this.turnTo(target.id);
    return target.id;
  }

  async firstTab() {
    return this.first;
  }

  async turnTo(handle) {
    this.session?.close();
    const target = await until("the tab", async () => (await this.targets()).find((candidate) => candidate.id === handle));
    this.session = await this.connect(target);
    this.handle = handle;
    for (const domain of ["Page", "Runtime", "DOM", "Log"]) {
      await this.session.call(`${domain}.enable`);
    }
    await this.session.call("Page.bringToFront");
    await this.session.call("Emulation.setFocusEmulationEnabled", { enabled: true });
  }

  async closeTab() {
    await fetch(`http://127.0.0.1:${this.port}/json/close/${this.handle}`);
  }

  async sleep() {
    const target = (await this.targets()).find((candidate) => candidate.type === "service_worker" && candidate.url.includes(CHROMIUM_ID));
    if (target) {
      await fetch(`http://127.0.0.1:${this.port}/json/close/${target.id}`);
    }
    return Boolean(target);
  }

  async reload() {
    await this.worker("chrome.runtime.reload()").catch(() => {});
    await pause(1500);
  }

  async shot(file) {
    fs.writeFileSync(file, Buffer.from((await this.session.call("Page.captureScreenshot", { format: "png" })).data, "base64"));
  }
}

module.exports = { Firefox, Chromium, until, pause };
