"use strict";

chrome.runtime.onMessage.addListener((message, sender, reply) => {
  if (message?.op !== "clear" || sender.id !== chrome.runtime.id) {
    return false;
  }
  const area = document.getElementById("clipboard");
  area.value = "";
  area.focus();
  document.execCommand("paste");
  if (area.value === message.value) {
    const empty = (event) => {
      event.clipboardData.setData("text/plain", "");
      event.preventDefault();
    };
    document.addEventListener("copy", empty, { once: true });
    document.execCommand("copy");
  }
  area.value = "";
  reply(true);
  return false;
});
