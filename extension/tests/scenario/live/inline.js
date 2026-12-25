"use strict";

function inlineView(root) {
  const box = (node) => {
    const { left, top, width, height } = node.getBoundingClientRect();
    return { left, top, width, height };
  };
  return {
    frames: [...root.querySelectorAll("iframe")].map((frame) => ({ src: frame.src, box: box(frame) })),
    notices: [...root.querySelectorAll(".notice")].map((notice) => ({
      box: box(notice),
      title: notice.querySelector("strong")?.textContent ?? "",
      detail: notice.querySelector("span")?.textContent ?? "",
      buttons: [...notice.querySelectorAll("button")].map((button) => ({ text: button.textContent, box: box(button) })),
    })),
  };
}

function menuView(page) {
  const list = page.getElementById("list");
  const state = page.getElementById("state");
  if (page.readyState !== "complete" || !list || !state) {
    return null;
  }
  const box = (node) => {
    const { left, top, width, height } = node.getBoundingClientRect();
    return { left, top, width, height };
  };
  const unlock = page.getElementById("unlock");
  return {
    state: state.hidden ? "list" : state.dataset.state,
    rows: list.hidden ? [] : [...list.children].map((row) => ({ title: row.querySelector(".title")?.textContent, subtitle: row.querySelector(".subtitle")?.textContent, active: row.getAttribute("aria-selected") === "true", box: box(row) })),
    unlock: unlock ? { box: box(unlock) } : null,
  };
}

module.exports = { inlineView, menuView };
