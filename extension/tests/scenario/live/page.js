"use strict";

(() => {
  const { Page, FIELDS } = module.exports;
  const options = JSON.parse(decodeURIComponent(location.hash.slice(1)));
  const run = new URLSearchParams(location.search).get("run");
  const sent = JSON.parse(sessionStorage.getItem(`sent ${run}`) ?? "[]");
  const framed = new Map();
  const world = {
    get now() {
      return performance.now();
    },
    at: (delay, run) => setTimeout(run, delay),
    dice: { below: (count) => Math.floor(Math.random() * count) },
  };
  const chain = {
    world,
    submitted: (page, kind, values) => {
      sent.push({ kind, values, outcome: page.outcome, number: sent.length });
      sessionStorage.setItem(`sent ${run}`, JSON.stringify(sent));
    },
  };
  const tab = {
    content: null,
    load: (page) => {
      location.href = `${location.origin}/page.html?run=${run}&${Math.random()}#${encodeURIComponent(JSON.stringify({ site: page.site, kind: page.kind, ...page.options }))}`;
    },
  };
  const page = new Page(chain, options);
  const uid = String(Math.random());
  page.start(window, tab);

  const deep = (root) => {
    const active = root.activeElement;
    return active?.shadowRoot?.activeElement ?? active;
  };

  function look() {
    const active = document.hasFocus() ? deep(document) : null;
    const fields = page.known.map((field, index) => ({ field, index })).filter(({ field }) => field.isConnected).map(({ field, index }) => {
      const box = field.getBoundingClientRect();
      return {
        key: `${page.builds}-${index}`,
        kind: field.dataset.kind,
        group: field.dataset.group,
        id: field.id,
        value: field.value,
        hidden: field.hidden,
        unseen: page.unseen(field),
        mirror: page.mirror.get(field),
        changed: page.changed.get(field) ?? null,
        expected: page.expected.get(field),
        stamp: page.stamps.get(field) ?? 0,
        focused: field === active,
        box: { left: box.left, top: box.top, width: box.width, height: box.height },
      };
    });
    for (const [frame, state] of framed) {
      if (frame.isConnected) {
        const outer = frame.getBoundingClientRect();
        fields.push(...state.fields.map((field) => ({ ...field, key: `frame-${field.key}`, group: "frame", box: { ...field.box, left: field.box.left + outer.left + 1, top: field.box.top + outer.top + 1 } })));
      }
    }
    return { uid, nonce: new URLSearchParams(location.search).get("nonce"), site: page.site, kind: page.kind, options: page.options, builds: page.builds, sent, fields, buttons: page.buttons().map((button) => ({ text: button.textContent, box: button.getBoundingClientRect().toJSON() })) };
  }

  const known = (key) => page.known[Number(key.split("-")[1])];
  window.scenario = {
    look,
    promise: (outcome) => page.promise(outcome),
    build: (kind) => page.build(kind),
    replace: (keep) => page.replace(keep),
    hide: (key) => page.hide(known(key)),
    remove: (key) => page.remove(known(key)),
    show: (key) => known(key)?.scrollIntoView({ block: "center" }),
  };
  addEventListener("message", (event) => {
    if (event.data?.scenario) {
      const frame = [...page.root.querySelectorAll("iframe")].find((candidate) => candidate.contentWindow === event.source);
      if (frame) {
        framed.set(frame, event.data.scenario);
      }
    }
  });
  if (parent !== window) {
    setInterval(() => parent.postMessage({ scenario: look() }, "*"), 60);
  }
})();
