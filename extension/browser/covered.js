"use strict";

function tesseraUncovered(frame, host, width, height) {
  if (!frame || !host.isConnected || document.visibilityState !== "visible") {
    return false;
  }
  for (let node = frame; node; node = node.parentElement ?? node.getRootNode().host) {
    const look = getComputedStyle(node);
    if (look.opacity !== "1" || look.visibility !== "visible" || look.display === "none" || (look.filter !== "none" && node !== frame)) {
      return false;
    }
    if (node === document.documentElement) {
      break;
    }
  }
  const box = frame.getBoundingClientRect();
  if (box.width < width || box.height < height) {
    return false;
  }
  return [[0.5, 0.5], [0.2, 0.3], [0.8, 0.8]].every(([x, y]) => document.elementFromPoint(box.left + box.width * x, box.top + box.height * y) === host);
}
