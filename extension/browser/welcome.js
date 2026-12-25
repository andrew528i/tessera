"use strict";

const ASK_MILLIS = 2000;
let shown = "";

function present(state, draw) {
  if (state !== shown) {
    shown = state;
    draw();
  }
}

async function connect() {
  const reply = await ask({ op: "pair", name: await browserName() });
  if (reply.ok?.paired) {
    present("connected", () => showState("connected"));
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
