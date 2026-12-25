"use strict";

(() => {
  const forward = (name) => (event) => {
    if (globalThis.tesseraEarly) {
      globalThis.tesseraEarly[name]?.(event);
    } else if (event.isTrusted && name === "pointerdown") {
      globalThis.tesseraFirst = event.composedPath()[0];
    }
  };
  addEventListener("keydown", forward("keydown"), true);
  addEventListener("pointerdown", forward("pointerdown"), true);
  globalThis.tesseraEarlyListening = true;
})();
