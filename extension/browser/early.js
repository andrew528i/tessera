"use strict";

(() => {
  const forward = (name) => (event) => globalThis.tesseraEarly?.[name]?.(event);
  addEventListener("keydown", forward("keydown"), true);
  addEventListener("pointerdown", forward("pointerdown"), true);
  globalThis.tesseraEarlyListening = true;
})();
