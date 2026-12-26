"use strict";

const ALONE = { permissions: ["privacy"] };
const HOLDS_CARDS = extension.runtime.getURL("").startsWith("chrome-extension:");
const MINE = new Set(["controllable_by_this_extension", "controlled_by_this_extension"]);

function savingSettings() {
  const services = extension.privacy?.services ?? {};
  return ["passwordSavingEnabled", "autofillCreditCardEnabled"].map((name) => services[name]).filter(Boolean);
}

async function savingLeft() {
  const found = await Promise.all(savingSettings().map(async (setting) => ({ setting, ...(await setting.get({})) })));
  return found.filter(({ value }) => value);
}

async function aloneOpen() {
  const { alone } = await extension.storage.local.get("alone");
  if (alone) {
    return false;
  }
  if (!(await extension.permissions.contains(ALONE))) {
    return true;
  }
  return (await savingLeft()).some(({ levelOfControl }) => MINE.has(levelOfControl));
}

async function aloneTaken() {
  if (!(await extension.permissions.request(ALONE))) {
    return "refused";
  }
  for (const { setting, levelOfControl } of await savingLeft()) {
    if (MINE.has(levelOfControl)) {
      await setting.set({ value: false });
    }
  }
  const outcome = (await savingLeft()).length ? "blocked" : "done";
  await extension.storage.local.set({ alone: outcome });
  return outcome;
}

function aloneKept() {
  return extension.storage.local.set({ alone: "kept" });
}
