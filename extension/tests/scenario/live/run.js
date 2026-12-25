"use strict";

const { spawn } = require("node:child_process");
const fs = require("node:fs");
const http = require("node:http");
const os = require("node:os");
const path = require("node:path");
const { Chain, Broken, VEIL } = require("../chain.js");
const { chainOf } = require("../generate.js");
const { SITES } = require("../pages.js");
const { Firefox, Chromium, until, pause } = require("./browsers.js");
const { LivePage, LiveWorld } = require("./world.js");
const { openVault } = require("./vault.js");

const MASTER = "correct horse battery";
const HIDDEN = "another battery staple";
const PAIRING_MILLIS = 6000;
const { BROWSER = "firefox", TESSERAD, TESSERA_HOST, EXTENSION, CHROMIUM = "chromium", SHOTS, LANE = "0" } = process.env;
const seconds = Number(process.env.SOAK_SECONDS ?? 600);
const chains = Number(process.env.SCENARIO_CHAINS ?? Infinity);
const first = Number(process.env.SCENARIO_SEED ?? Date.now());
const known = new Set((process.env.SCENARIO_KNOWN ?? "").split(",").filter(Boolean));
const port = 8790 + Number(LANE);

Object.assign(SITES, {
  shop: { host: `shop.localhost:${port}`, url: `http://shop.localhost:${port}` },
  login: { host: `login.shop.localhost:${port}`, url: `http://login.shop.localhost:${port}` },
  bank: { host: `bank.localhost:${port}`, url: `http://bank.localhost:${port}` },
  local: { host: `localhost:${port}`, url: `http://localhost:${port}`, secure: true },
});
Object.entries(SITES).forEach(([name, site]) => {
  site.secure = name === "local";
});

const files = { "/page.html": "page.html", "/page.js": "page.js", "/pages.js": "../pages.js" };
const server = http.createServer((request, response) => {
  const name = files[new URL(request.url, "http://x").pathname];
  response.writeHead(name ? 200 : 404, { "content-type": name?.endsWith(".js") ? "text/javascript" : "text/html", "cache-control": "no-store" });
  response.end(name ? fs.readFileSync(path.join(__dirname, name)) : "");
});

class Daemon {
  constructor() {
    this.folder = fs.mkdtempSync(path.join(os.tmpdir(), "tessera-scenario-"));
    this.socket = path.join(this.folder, "t.sock");
    this.host = path.join(this.folder, "tessera-browser-host");
    fs.writeFileSync(this.host, `#!/bin/sh\nTESSERA_SOCKET=${this.socket} exec ${TESSERA_HOST} "$@"\n`, { mode: 0o755 });
    this.person = openVault(this.socket);
  }

  async start() {
    this.process = spawn(TESSERAD, ["--state", path.join(this.folder, "state"), "--socket", this.socket, "--owner", String(os.userInfo().uid)], { stdio: "ignore" });
    running.push(this.process);
    await until("the daemon", () => fs.existsSync(this.socket));
    await pause(300);
    this.fresh = true;
  }

  ask(request) {
    const reply = this.person(request, this.fresh);
    this.fresh = false;
    return reply;
  }

  must(request) {
    const reply = this.ask(request);
    if (reply.error) {
      throw new Error(`${request.op}: ${JSON.stringify(reply.error)}`);
    }
    return reply.ok;
  }

  lock() {
    this.must({ op: "lock" });
  }

  unlock() {
    this.must({ op: "unlock", password: MASTER });
  }

  async restart(gap) {
    const gone = new Promise((done) => this.process.once("exit", done));
    this.process.kill();
    await gone;
    fs.rmSync(this.socket, { force: true });
    await pause(gap);
    await this.start();
  }

  helper(there) {
    const aside = `${this.host}.aside`;
    if (there === fs.existsSync(aside)) {
      fs.renameSync(there ? aside : this.host, there ? this.host : aside);
    }
  }
}

function veil(daemon) {
  daemon.must({ op: "init-with-hidden", password: MASTER, hidden: HIDDEN });
  daemon.must({ op: "unlock", password: HIDDEN });
  for (const [name, { url }] of Object.entries(SITES)) {
    daemon.must({ op: "create", kind: "login", fields: [{ name: "title", value: `${VEIL} ${name}` }, { name: "username", value: `${VEIL}@${name}.test` }, { name: "password", value: `${VEIL}-word`, protected: true }, { name: "urls", value: url }] });
  }
  daemon.must({ op: "lock" });
  daemon.unlock();
}

const running = [];

async function main() {
  await new Promise((done) => server.listen(port, done));
  const daemon = new Daemon();
  await daemon.start();
  veil(daemon);
  const Browser = BROWSER === "firefox" ? Firefox : Chromium;
  const browser = new Browser({ extension: EXTENSION, host: daemon.host, port: 2850 + Number(LANE), program: CHROMIUM, environment: { ...process.env } });
  running.push(browser.process);
  await browser.start();
  await browser.pair();
  await until("the pairing request", () => daemon.must({ op: "browser-pending" }).length);
  for (const end = Date.now() + PAIRING_MILLIS; Date.now() < end; await pause(200)) {
    daemon.must({ op: "browser-pending" }).forEach(({ code }) => daemon.must({ op: "browser-answer", code, allow: true }));
  }
  await browser.turnTo(await browser.firstTab());
  const attempt = async (steps, seed) => {
    daemon.unlock();
    daemon.helper(true);
    const world = new LiveWorld(browser, daemon, seed);
    const chain = new Chain(world, LivePage, ({ person }) => daemon.ask(person), known);
    try {
      await chain.run(steps);
      return { chain };
    } catch (error) {
      if (SHOTS) {
        fs.mkdirSync(SHOTS, { recursive: true });
        await browser.shot(path.join(SHOTS, `${BROWSER}-${seed}.png`)).catch(() => {});
      }
      if (!(error instanceof Broken)) {
        process.stderr.write(`${BROWSER}, seed ${seed}: ${error.stack}\n  ${chain.log.join("\n  ")}\n`);
      }
      return { chain, error, last: chain.current ?? 0 };
    } finally {
      await world.end().catch(() => {});
    }
  };
  const began = Date.now();
  const totals = new Map();
  let [count, steps, broken] = [0, 0, 0];
  const kept = JSON.parse(fs.readFileSync(path.join(__dirname, "../saved.json"), "utf8"));
  const ahead = process.env.SCENARIO_SAVED === undefined ? [] : kept.filter(({ name }) => name.includes(process.env.SCENARIO_SAVED));
  for (let seed = first; (ahead.length || count < chains) && Date.now() - began < seconds * 1000; seed += ahead.length ? 0 : 1) {
    const saved = ahead.shift();
    const found = await attempt(saved?.steps ?? chainOf(seed, { live: true }), seed);
    count += 1;
    steps += found.chain.log.length;
    for (const rule of [...found.chain.met, ...(found.error ? [found.error.rule ?? "harness"] : [])]) {
      totals.set(rule, (totals.get(rule) ?? 0) + 1);
    }
    if (found.error) {
      broken += 1;
      if (found.error instanceof Broken) {
        process.stderr.write(`\nBROKEN [${found.error.rule}] ${found.error.message}\n${BROWSER}, ${saved ? `the saved chain "${saved.name}"` : `seed ${seed}`}\n  ${found.chain.log.join("\n  ")}\n${browser.said.slice(-6).map((line) => `  the console: ${line}\n`).join("")}`);
      }
    }
    browser.said.length = 0;
    if (process.env.SCENARIO_TRACE) {
      fs.appendFileSync(process.env.SCENARIO_TRACE, `${BROWSER}, ${saved?.name ?? seed}: ${found.error?.message ?? "fine"}\n  ${found.chain.log.join("\n  ")}\n`);
    }
  }
  const words = [...totals].map(([rule, times]) => `${rule} ${times}`).join(", ") || "no rule broken";
  process.stderr.write(`${BROWSER} scenarios: ${count} random chains, ${steps} steps in ${Math.round((Date.now() - began) / 1000)} s: ${words}\n`);
  running.forEach((process) => process.kill());
  process.exit(broken || !count ? 1 : 0);
}

main().catch((error) => {
  process.stderr.write(`${error.stack}\n`);
  running.forEach((process) => process.kill());
  process.exit(2);
});
