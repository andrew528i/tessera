"use strict";

function tesseraPage(mode, origin, signature, values) {
  const skipped = new Set(["hidden", "submit", "button", "reset", "image", "file", "checkbox", "radio", "range", "color", "search"]);
  const clip = (text, length = 200) => String(text ?? "").replace(/\s+/g, " ").trim().slice(0, length);
  const shown = (input) => {
    if (input.disabled || input.readOnly) {
      return false;
    }
    const box = input.getBoundingClientRect();
    if (box.width < 2 || box.height < 2 || box.right + window.scrollX <= 0 || box.bottom + window.scrollY <= 0) {
      return false;
    }
    return input.checkVisibility({ opacityProperty: true, visibilityProperty: true });
  };
  const inputs = [...document.querySelectorAll("input")].filter((input) => !skipped.has(input.type) && shown(input)).slice(0, 200);
  const signed = inputs.map((input) => [input.type, input.name, input.id].join("\u0001")).join("\u0002");

  if (mode === "describe") {
    const texts = (selector) => clip([...document.querySelectorAll(selector)].map((element) => element.innerText || element.value || "").join(" "), 1000);
    return {
      origin: location.origin,
      signature: signed,
      form: {
        fields: inputs.map((input) => ({
          type: input.type,
          name: clip(input.name),
          id: clip(input.id),
          autocomplete: clip(input.getAttribute("autocomplete")),
          placeholder: clip(input.placeholder),
          label: clip([...(input.labels ?? [])].map((label) => label.innerText).join(" ")),
          aria_label: clip(input.getAttribute("aria-label")),
          title: clip(input.title),
          inputmode: clip(input.inputMode),
          max_length: Math.max(input.maxLength, -1),
          focused: document.activeElement === input,
        })),
        screen: clip([document.title, texts("h1, h2, legend")].join(" "), 1000),
        buttons: texts("button, input[type=submit], [role=button]"),
      },
    };
  }

  if (location.origin !== origin || signed !== signature) {
    return false;
  }
  const targets = values.map(({ index, kind, value }) => ({ input: inputs[index], kind, value }));
  if (targets.some(({ input, kind }) => !input || (kind === "password") !== (input.type === "password"))) {
    return false;
  }
  const setValue = Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value").set;
  for (const { input, value } of targets) {
    input.focus();
    setValue.call(input, value);
    input.dispatchEvent(new Event("input", { bubbles: true }));
    input.dispatchEvent(new Event("change", { bubbles: true }));
  }
  return true;
}
