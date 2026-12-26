"use strict";

const { dice } = require("./dice.js");
const { SITES } = require("./pages.js");
const { NAMES } = require("./chain.js");

const PAUSES = [0, 30, 200, 1000, 4500, 4500, 9000];

function chainOf(seed, { live = false } = {}) {
  const roll = dice(seed);
  const steps = [];
  const site = () => (roll.chance(0.7) ? home : roll.pick(Object.keys(SITES)));
  const home = roll.pick(Object.keys(SITES));
  const add = (op, details = {}, pause = roll.pick(PAUSES)) => steps.push({ op, ...details, pause, salt: roll.below(2 ** 31) });
  const number = () => roll.below(12);
  const page = (kind) => ({ site: site(), kind, shadow: roll.chance(0.12), trap: roll.chance(0.25) ? roll.below(3) : null, late: roll.chance(0.15), search: roll.chance(0.15), formless: roll.chance(0.12) });
  const outcome = () => roll.pick(["next", "next", "spa", "fail", "wipe"]);
  const have = () => add("have", { site: site(), username: roll.chance(0.12) ? null : roll.pick(NAMES), totp: roll.chance(0.2) }, 0);
  const typed = (at, details = {}) => add("type", { number: at, who: number(), wrong: roll.chance(0.6), ...details }, roll.pick([0, 30, 200, 1000]));
  const submit = () => (roll.chance(0.7) ? add("submit", { number: roll.below(2), outcome: outcome() }) : add("key", { key: "Enter", outcome: outcome() }));
  const choose = () => {
    add("click", { number: number() });
    add("pick", { number: number(), keys: roll.chance(0.4) });
  };
  const flows = [
    () => { add("open", page(roll.pick(["login", "account", "password"]))); choose(); if (roll.chance(0.6)) submit(); },
    () => { add("open", page(roll.pick(["login", "account"]))); typed(0); typed(1); submit(); add("answer", { number: roll.below(3) }); },
    () => { add("open", page(roll.pick(["signup", "register"]))); typed(0); if (roll.chance(0.5)) { add("click", { number: 1 }); add("pick", { number: 0, keys: roll.chance(0.4) }); } else { typed(1); typed(2); } submit(); add("answer", { number: roll.below(3) }); },
    () => { add("open", page("change")); typed(0, { wrong: false }); if (roll.chance(0.5)) { add("click", { number: 1 }); add("pick", { number: 0, keys: roll.chance(0.4) }); } else { typed(1); typed(2); } submit(); add("answer", { number: roll.below(3) }); },
    () => { add("open", page("identifier")); if (roll.chance(0.5)) choose(); else typed(0); add("submit", { number: 0, outcome: roll.pick(["next", "spa"]) }); if (roll.chance(0.5)) choose(); else typed(0); submit(); add("answer", { number: roll.below(3) }); },
    () => { const kind = roll.pick(["code", "card", "both"]); add("open", live && kind === "card" ? { ...page(roll.chance(0.7) ? "framed" : "card"), site: "local" } : page(kind)); choose(); },
    () => { add("click", { number: number() }); },
    () => { typed(roll.chance(0.3) ? null : number()); },
    () => { submit(); },
  ];
  const meddling = [
    () => add("lock"),
    () => add("lock"),
    () => add("unlock"),
    () => add("unlock"),
    () => add("unlock-menu"),
    () => add("restart", { gap: roll.pick([100, 1500, 6000]) }),
    () => add("helper"),
    () => add("slow"),
    () => add("sleep"),
    () => add("sleep"),
    () => add("reinstall"),
    () => add("elsewhere", { change: roll.pick(["add", "password", "delete"]), number: number(), site: site(), username: roll.pick(NAMES) }),
    () => add("elsewhere", { change: roll.pick(["add", "password", "delete"]), number: number(), site: site(), username: roll.pick(NAMES) }),
    () => add("popup", { number: number() }),
    () => add("page", { change: roll.pick(["hide", "remove", "keep", "empty", "turn"]), number: number(), kind: roll.pick(["login", "signup", "change", "code", "password"]) }),
    () => add("page", { change: roll.pick(["keep", "empty"]), number: number() }),
    () => add("tab", { ...page(roll.pick(["login", "signup", "account"])), number: number() }),
    () => add("close"),
    () => add("reload"),
    () => add("blank"),
    () => add("key", { key: roll.pick(["Tab", "ArrowDown", "ArrowUp", "Escape", "Enter"]), alt: roll.chance(0.1) }),
    () => add("key", { key: roll.pick(["Tab", "ArrowDown", "Enter"]) }),
    () => add("answer", { number: roll.below(3) }),
    () => add("wait"),
  ];
  for (let count = roll.below(5); count > 0; count -= 1) {
    have();
  }
  if (roll.chance(live ? 0.6 : 0.2)) {
    add("card", {}, 0);
  }
  const length = 2 + roll.below(5);
  for (let index = 0; index < length; index += 1) {
    const start = steps.length;
    (index ? roll.pick(flows) : flows[roll.below(6)])();
    for (let extra = roll.below(3); extra > 0; extra -= 1) {
      const before = steps.length;
      roll.pick(meddling)();
      const made = steps.splice(before);
      steps.splice(start + 1 + roll.below(steps.length - start), 0, ...made);
    }
  }
  return steps;
}

module.exports = { chainOf };
