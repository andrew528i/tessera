"use strict";

const fs = require("node:fs");
const path = require("node:path");
const { Chain, Broken, VEIL } = require("./chain.js");
const { chainOf } = require("./generate.js");
const { Page, SITES } = require("./pages.js");
const { World, KEY, tracing } = require("./world.js");

const SHORT_SEED = 20261225;
const chains = Number(process.env.SCENARIO_CHAINS ?? 150);
const seconds = Number(process.env.SOAK_SECONDS ?? 0);
const first = Number(process.env.SCENARIO_SEED ?? SHORT_SEED);
const known = new Set((process.env.SCENARIO_KNOWN ?? "").split(",").filter(Boolean));
const wanted = process.env.SCENARIO_SAVED;
const saved = path.join(__dirname, "saved.json");
const { stderr } = process;

const buffer = Buffer.alloc(1 << 20);
let rest = "";

function bridge(request) {
  fs.writeSync(1, `${JSON.stringify(request)}\n`);
  while (!rest.includes("\n")) {
    const count = fs.readSync(0, buffer);
    if (!count) {
      throw new Error("the bridge is closed");
    }
    rest += buffer.toString("utf8", 0, count);
  }
  const end = rest.indexOf("\n");
  const line = rest.slice(0, end);
  rest = rest.slice(end + 1);
  return JSON.parse(line);
}

let running = null;
process.on("unhandledRejection", (error) => {
  if (!/context invalidated|port closed/i.test(String(error?.message))) {
    running?.world.faults.push(`a refused promise nobody caught: ${String(error?.stack ?? error).split("\n").slice(0, 3).join(" ")}`);
  }
});

async function attempt(steps, seed) {
  const chain = new Chain(new World(bridge, seed), Page, bridge, known);
  running = chain;
  try {
    await chain.run(steps);
    return { chain };
  } catch (error) {
    if (!(error instanceof Broken)) {
      stderr.write(`seed ${seed}\n${chain.log.join("\n")}\n`);
      throw error;
    }
    return { chain, error, last: chain.current ?? steps.length - 1 };
  } finally {
    chain.world.end();
    running = null;
  }
}

async function shorten(steps, seed, found) {
  let best = { steps: steps.slice(0, found.last + 1), found };
  const again = async (candidate) => {
    const result = await attempt(candidate, seed);
    if (result.error?.rule !== found.error.rule) {
      return false;
    }
    best = { steps: candidate.slice(0, result.last + 1), found: result };
    return true;
  };
  if (!(await again(best.steps))) {
    best = { steps, found };
  }
  for (let size = Math.ceil(best.steps.length / 2); size >= 1; size = size === 1 ? 0 : Math.ceil(size / 2)) {
    for (let at = 0; at < best.steps.length; ) {
      if (!(await again([...best.steps.slice(0, at), ...best.steps.slice(at + size)]))) {
        at += size;
      }
    }
  }
  for (let at = 0; at < best.steps.length; at += 1) {
    const step = best.steps[at];
    const plain = { ...step, pause: 4500, shadow: false, trap: null, late: false, search: false, formless: false };
    if (JSON.stringify(plain) !== JSON.stringify(step)) {
      await again(best.steps.with(at, plain));
    }
  }
  return best;
}

async function report(steps, seed, found, name) {
  const best = await shorten(steps, seed, found);
  const { error, chain } = best.found;
  stderr.write(`\nBROKEN [${error.rule}] ${error.message}\n${name}\n  ${chain.log.join("\n  ")}\n`);
  if (process.env.SCENARIO_TRACE) {
    tracing.on = true;
    await attempt(best.steps, seed);
    tracing.on = false;
  }
  if (process.env.SCENARIO_CHAIN) {
    stderr.write(`${JSON.stringify({ name: error.rule, seed, steps: best.steps })}\n`);
  }
}

function pair() {
  const asked = bridge({ native: { op: "pair", name: "Chromium", token: KEY } });
  bridge({ person: { op: "browser-answer", code: asked.ok.code, allow: true } });
}

function veil() {
  const hidden = (request) => {
    const reply = bridge({ hidden: request });
    if (reply.error) {
      throw new Error(JSON.stringify(reply.error));
    }
  };
  for (const [name, { url }] of Object.entries(SITES)) {
    hidden({ op: "create", kind: "login", fields: [{ name: "title", value: `${VEIL} ${name}` }, { name: "username", value: `${VEIL}@${name}.test` }, { name: "password", value: `${VEIL}-word`, protected: true }, { name: "urls", value: url }] });
  }
  hidden({ op: "create", kind: "card", fields: [{ name: "title", value: `${VEIL} card` }, { name: "card.number", value: "5555555555554444", protected: true }, { name: "card.holder", value: VEIL }] });
}

async function main() {
  const began = Date.now();
  const totals = new Map();
  let steps = 0;
  let count = 0;
  let broken = 0;
  pair();
  veil();
  const regressions = process.env.SCENARIO_SEED && !seconds ? [] : JSON.parse(fs.readFileSync(saved, "utf8")).filter(({ name }) => !wanted || name.includes(wanted));
  for (const { name, seed, steps: kept } of regressions) {
    const found = await attempt(kept, seed);
    if (found.error) {
      broken += 1;
      await report(kept, seed, found, `the saved chain, replay: SCENARIO_SAVED="${name}"`);
    }
  }
  for (let seed = first; seconds ? Date.now() - began < seconds * 1000 : count < (wanted ? 0 : chains); seed += 1) {
    const chain = chainOf(seed);
    const found = await attempt(chain, seed);
    count += 1;
    steps += found.chain.log.length;
    for (const rule of [...found.chain.met, ...(found.error ? [found.error.rule] : [])]) {
      totals.set(rule, (totals.get(rule) ?? 0) + 1);
    }
    if (found.error) {
      broken += 1;
      if (totals.get(found.error.rule) <= 3) {
        await report(chain, seed, found, `seed ${seed}, replay: SCENARIO_SEED=${seed} SCENARIO_CHAINS=1`);
      }
    }
  }
  const words = [...totals].map(([rule, times]) => `${rule} ${times}`).join(", ") || "no rule broken";
  stderr.write(`extension scenarios: ${regressions.length} saved chains, ${count} random chains, ${steps} steps in ${Math.round((Date.now() - began) / 1000)} s: ${words}\n`);
  process.exitCode = broken || !(count + regressions.length) ? 1 : 0;
}

main().then(
  () => process.exit(),
  (error) => {
    stderr.write(`${error.stack}\n`);
    process.exit(2);
  },
);
