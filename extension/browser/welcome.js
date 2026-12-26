"use strict";

const ASK_MILLIS = 2000;
const TOLD = { done: HOLDS_CARDS ? "aloneDoneCards" : "aloneDone", blocked: "aloneBlocked" };
let shown = "";

function present(state, draw) {
  if (state !== shown) {
    shown = state;
    draw();
  }
}

function connected(told, browser) {
  const area = showState("connected");
  if (told) {
    area.append(element("p", "hint", text(told, browser)));
  }
}

async function offerAlone() {
  const browser = await browserName();
  const area = showState(HOLDS_CARDS ? "aloneCards" : "alone", browser);
  const take = element("button", "primary", text("aloneYes"));
  const later = element("button", "quiet", text("notNow"));
  for (const button of [take, later]) {
    button.type = "button";
  }
  take.addEventListener("click", async (event) => {
    if (!event.isTrusted || take.disabled) {
      return;
    }
    take.disabled = true;
    const outcome = await aloneTaken().catch(() => "blocked");
    take.disabled = false;
    if (outcome !== "refused") {
      connected(TOLD[outcome], browser);
    }
  });
  later.addEventListener("click", async (event) => {
    if (event.isTrusted) {
      await aloneKept();
      connected();
    }
  });
  area.append(take, element("p", "hint", text("aloneAsks", browser)), later);
  take.focus();
}

async function connect() {
  const reply = await ask({ op: "pair", name: await browserName() });
  if (reply.ok?.paired) {
    if (await aloneOpen()) {
      offerAlone();
    } else {
      connected();
    }
    return;
  }
  if (reply.ok) {
    present(reply.ok.code, () => showPairing(reply.ok.code));
  } else {
    present(reply.error, () => showState(reply.error));
  }
  setTimeout(connect, ASK_MILLIS);
}

translate();
connect();
