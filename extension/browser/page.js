"use strict";

function tesseraPage(mode, origin, signature, values) {
  const skipped = new Set(["hidden", "submit", "button", "reset", "image", "file", "checkbox", "radio", "range", "color", "search"]);
  const clip = (text, length = 200) => String(text ?? "").replace(/\s+/g, " ").trim().slice(0, length);
  const top = location.origin;
  const roots = [];
  const forms = [];
  const fields = [];
  const walk = (root) => {
    roots.push(root);
    for (const node of root.querySelectorAll("*")) {
      if (node.shadowRoot) {
        walk(node.shadowRoot);
      }
      if (node.localName === "iframe") {
        try {
          const inner = node.contentDocument;
          if (inner && inner.location.origin === top) {
            walk(inner);
          }
        } catch {
          continue;
        }
      }
      if ((node.localName === "input" && !skipped.has(node.type)) || node.localName === "select") {
        fields.push(node);
      }
    }
  };
  const shown = (field) => {
    if (field.disabled || field.readOnly) {
      return false;
    }
    const box = field.getBoundingClientRect();
    const view = field.ownerDocument.defaultView;
    if (box.width < 2 || box.height < 2 || box.right + view.scrollX <= 0 || box.bottom + view.scrollY <= 0) {
      return false;
    }
    return field.checkVisibility({ opacityProperty: true, visibilityProperty: true });
  };
  walk(document);
  const inputs = fields.filter(shown).slice(0, 200);
  const kind = (field) => (field.localName === "select" ? "select" : field.type);
  const page = (globalThis.tesseraDocument ??= crypto.randomUUID());
  const signed = [page, ...inputs.map((field) => [kind(field), field.name, field.id].join("\u0001"))].join("\u0002");
  const containers = [];
  const group = (field) => {
    if (field.form) {
      if (!forms.includes(field.form)) {
        forms.push(field.form);
      }
      return forms.indexOf(field.form);
    }
    for (let node = field.parentElement; node && node !== field.ownerDocument.body; node = node.parentElement) {
      if (node.querySelector("button, input[type=submit], [role=button]")) {
        if (!containers.includes(node)) {
          containers.push(node);
        }
        return 1000 + containers.indexOf(node);
      }
    }
    return -1;
  };
  const phoneHints = (field) => {
    if (field.localName !== "input" || !(field.type === "tel" || /tel|phone|mobile/i.test(`${field.name} ${field.id} ${field.getAttribute("autocomplete") ?? ""}`))) {
      return [];
    }
    const found = [];
    const pattern = field.getAttribute("pattern");
    if (pattern) {
      found.push(pattern);
    }
    for (let node = field, depth = 0; node && depth < 3; node = node.parentElement, depth += 1) {
      const attributes = [...node.attributes].filter((attribute) => attribute.name.startsWith("data-") || attribute.name === "class");
      found.push(attributes.map((attribute) => `${attribute.name}=${attribute.value}`).join(" "));
      for (const side of ["::before", "::after"]) {
        const content = getComputedStyle(node, side).content;
        if (/\+\s?\d{1,4}/.test(content)) {
          found.push(content.replace(/^"|"$/g, ""));
        }
      }
    }
    for (const hidden of (field.form ?? field.ownerDocument).querySelectorAll("input[type=hidden]")) {
      if (/dial|calling|country.?code|phone.?code/i.test(`${hidden.name} ${hidden.id}`) && /^\+?\d{1,4}$/.test(hidden.value.trim())) {
        found.push(`${hidden.name || hidden.id}=${hidden.value.trim()}`);
      }
    }
    return [...new Set(found.map((text) => clip(text)).filter(Boolean))].slice(0, 8);
  };
  const words = (node) => clip(node.innerText || node.value || node.getAttribute("aria-label") || "", 100);
  const texts = (root, selector, length) => clip([...root.querySelectorAll(selector)].map(words).join(" "), length);
  const label = (field) => {
    const named = [...(field.labels ?? [])].map((node) => node.innerText);
    const by = field.getAttribute("aria-labelledby");
    if (by) {
      named.push(...by.split(/\s+/).map((id) => field.getRootNode().getElementById?.(id)?.innerText ?? ""));
    }
    return clip(named.join(" "));
  };

  const bareDial = /^\s*\(?\s*(\+\s?\d{1,4})\s*\)?[\s-]*$/;
  const leadingDial = /^\s*\(?\s*(\+\s?\d{1,4})(?=[\s\-()_]|$)/;
  const besideDial = /^\D{0,12}?\(?\s*(\+\s?\d{1,4})\s*\)?\W{0,3}$/;
  const ownDial = (field) => field.value.match(bareDial) ?? (field.value ? null : field.placeholder.match(leadingDial));
  const dialOf = (field) => {
    if (field.localName !== "input" || !["tel", "text", "number", ""].includes(field.type)) {
      return "";
    }
    const own = ownDial(field);
    if (own) {
      return own[1].replace(/\s/g, "");
    }
    const box = field.getBoundingClientRect();
    let scope = field.parentElement;
    for (let depth = 0; scope && depth < 3; depth += 1, scope = scope.parentElement) {
      for (const node of scope.querySelectorAll("*")) {
        if (node.contains(field) || node.children.length > 2 || node.closest("select, option, ul[role=listbox], [role=listbox]")) {
          continue;
        }
        const fixed = node.localName === "input" && (node.readOnly || node.disabled) ? node.value : node.innerText;
        const found = (fixed ?? "").trim().match(besideDial);
        if (!found) {
          continue;
        }
        const near = node.getBoundingClientRect();
        if (near.width > 0 && near.bottom > box.top && near.top < box.bottom && near.right <= box.left + box.width / 2) {
          return found[1].replace(/\s/g, "");
        }
      }
    }
    return "";
  };

  if (mode === "elements") {
    return inputs;
  }

  const headings = () =>
    roots
      .flatMap((root) => [...root.querySelectorAll("h1, h2, h3, h4, h5, h6, legend, [role=heading]")])
      .slice(0, 200)
      .map((node) => ({
        text: clip(node.innerText, 60),
        at: inputs.findIndex((field) => field.getRootNode() === node.getRootNode() && node.compareDocumentPosition(field) & Node.DOCUMENT_POSITION_FOLLOWING),
      }))
      .filter((heading) => heading.text && heading.at >= 0);

  if (mode === "describe") {
    const described = inputs.map((field) => ({
      type: kind(field),
      name: clip(field.name),
      id: clip(field.id),
      autocomplete: clip(field.getAttribute("autocomplete")),
      placeholder: clip(field.placeholder),
      label: label(field),
      aria_label: clip(field.getAttribute("aria-label")),
      title: clip(field.title),
      inputmode: clip(field.inputMode),
      max_length: field.localName === "select" ? -1 : Math.max(field.maxLength, -1),
      dial: dialOf(field),
      dial_beside: Boolean(dialOf(field)) && !ownDial(field),
      hints: phoneHints(field),
      selected: field.localName === "select" ? field.selectedIndex : -1,
      focused: field.getRootNode().activeElement === field || document.activeElement === field,
      group: group(field),
      options: field.localName === "select" ? [...field.options].slice(0, 400).map((option) => ({ value: clip(option.value), text: clip(option.text) })) : [],
    }));
    return {
      origin: top,
      document: page,
      signature: signed,
      form: {
        fields: described,
        screen: clip([document.title, ...roots.map((root) => texts(root, "h1, h2, legend", 400))].join(" "), 1000),
        buttons: clip(roots.map((root) => texts(root, "button, input[type=submit], [role=button]", 400)).join(" "), 1000),
        forms: [
          ...forms.map((form, index) => ({ group: index, buttons: texts(form, "button, input[type=submit], [role=button]", 500) })),
          ...containers.map((node, index) => ({ group: 1000 + index, buttons: texts(node, "button, input[type=submit], [role=button]", 500) })),
        ].slice(0, 200),
        headings: headings(),
      },
    };
  }

  if (mode === "wiped") {
    const filled = globalThis.tesseraFilled;
    if (!filled || location.origin !== origin || (globalThis.tesseraTyped ?? 0) > filled.at) {
      return false;
    }
    const lost = filled.indexes.filter((index) => !inputs[index] || inputs[index].value === "").length;
    return lost > 0 && lost * 2 >= filled.indexes.length;
  }

  if (location.origin !== origin || signed !== signature) {
    return false;
  }
  if (mode === "read") {
    return values.map((index) => inputs[index]?.value ?? "");
  }
  if (mode === "untouched") {
    return values.every((index) => inputs[index]?.value === "" && !globalThis.tesseraTypedFields?.has(inputs[index]));
  }
  const targets = values.map(({ index, kind: wanted, value, prefix, code, national }) => ({ field: inputs[index], wanted, value, prefix, code, national }));
  const fits = ({ field, wanted, value }) => {
    if (!field) {
      return false;
    }
    if (wanted === "select") {
      return field.localName === "select" && Number.isInteger(Number(value)) && Number(value) < field.options.length;
    }
    return field.localName === "input" && (wanted !== "password" || field.type === "password" || field.type === "text");
  };
  if (!targets.every(fits)) {
    return false;
  }
  const digits = (text) => String(text).replace(/\D/g, "");
  const write = (field, value) => {
    Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value").set.call(field, value);
    field.dispatchEvent(new Event("input", { bubbles: true, composed: true }));
  };
  globalThis.tesseraFilledFields = new WeakSet(targets.map(({ field }) => field));
  for (const { field, wanted, value, prefix, code, national } of targets) {
    if (wanted === "select") {
      if (field.selectedIndex === Number(value)) {
        continue;
      }
      field.selectedIndex = Number(value);
      field.dispatchEvent(new Event("input", { bubbles: true, composed: true }));
    } else {
      field.focus();
      write(field, value);
      if (prefix && !digits(field.value).startsWith(digits(prefix))) {
        write(field, `${prefix.trim()} ${value}`);
      } else if (code && national && digits(field.value).startsWith(`${code}${code}`)) {
        write(field, national);
      }
    }
    field.dispatchEvent(new Event("change", { bubbles: true, composed: true }));
  }
  const typedTargets = targets.filter(({ wanted }) => wanted !== "select");
  const resting = typedTargets.find(({ field }) => field.type === "password")?.field ?? typedTargets.at(-1)?.field;
  if (resting) {
    resting.focus();
    if (["text", "password", "search", "tel", "url"].includes(resting.type)) {
      resting.setSelectionRange(resting.value.length, resting.value.length);
    }
  }
  globalThis.tesseraFilled = {
    at: performance.now(),
    indexes: targets.filter(({ wanted }) => wanted !== "select").map(({ field }) => inputs.indexOf(field)),
  };
  return true;
}
