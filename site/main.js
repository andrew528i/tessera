(() => {
  const still = window.matchMedia("(prefers-reduced-motion: reduce)");
  const wait = (millis) => new Promise((resolve) => setTimeout(resolve, millis));

  const whenSeen = (element, callback) => {
    if (!("IntersectionObserver" in window)) {
      callback();
      return;
    }
    const observer = new IntersectionObserver((entries) => {
      if (entries.some((entry) => entry.isIntersecting)) {
        observer.disconnect();
        callback();
      }
    }, { threshold: 0.45 });
    observer.observe(element);
  };

  const sampleCode = (step) => {
    let value = (step * 2654435761) >>> 0;
    value = ((value ^ (value >>> 15)) * 2246822519) >>> 0;
    const digits = String(value % 1000000).padStart(6, "0");
    return `${digits.slice(0, 3)} ${digits.slice(3)}`;
  };

  const setupCodes = () => {
    const card = document.querySelector("[data-demo='code']");
    if (!card) {
      return;
    }
    const digits = card.querySelector("[data-code]");
    const seconds = card.querySelector("[data-seconds]");
    const arc = card.querySelector("[data-arc]");
    const length = 2 * Math.PI * 15;
    arc.style.strokeDasharray = `${length}`;
    const tick = () => {
      const now = Date.now();
      const step = Math.floor(now / 30000);
      const left = 30 - Math.floor((now % 30000) / 1000);
      digits.textContent = sampleCode(step);
      seconds.textContent = String(left);
      arc.style.strokeDashoffset = `${length * (1 - left / 30)}`;
      card.classList.toggle("is-ending", left <= 5);
    };
    tick();
    setInterval(tick, 1000);
  };

  const setupNote = () => {
    const note = document.querySelector("[data-demo='note']");
    if (!note) {
      return;
    }
    const toast = note.querySelector("[data-toast]");
    const message = toast.querySelector("[data-message]");
    const undo = toast.querySelector("[data-undo]");
    let last = null;
    let timer = 0;
    const show = (box) => {
      const done = box.getAttribute("aria-checked") === "true";
      const item = box.textContent.trim();
      message.textContent = done ? `Marked "${item}" as done` : `Marked "${item}" as not done`;
      toast.hidden = false;
      last = box;
      clearTimeout(timer);
      timer = setTimeout(() => {
        toast.hidden = true;
      }, 6000);
    };
    note.querySelectorAll("[role='checkbox']").forEach((box) => {
      box.addEventListener("click", () => {
        box.setAttribute("aria-checked", box.getAttribute("aria-checked") === "true" ? "false" : "true");
        show(box);
      });
    });
    undo.addEventListener("click", () => {
      if (!last) {
        return;
      }
      last.setAttribute("aria-checked", last.getAttribute("aria-checked") === "true" ? "false" : "true");
      last.focus();
      toast.hidden = true;
      last = null;
    });
  };

  const setupHidden = () => {
    const demo = document.querySelector("[data-demo='hidden']");
    if (!demo) {
      return;
    }
    const field = demo.querySelector("[data-field]");
    const buttons = demo.querySelectorAll("[data-space]");
    const lists = demo.querySelectorAll("[data-list]");
    const status = demo.querySelector("[data-status]");
    let busy = false;
    const open = async (space) => {
      if (busy) {
        return;
      }
      busy = true;
      buttons.forEach((button) => button.setAttribute("aria-pressed", String(button.dataset.space === space)));
      demo.classList.add("is-locked");
      field.textContent = "";
      const count = 12;
      for (let index = 0; index < count; index += 1) {
        field.textContent += "\u2022";
        if (!still.matches) {
          await wait(45);
        }
      }
      if (!still.matches) {
        await wait(220);
      }
      lists.forEach((list) => {
        list.hidden = list.dataset.list !== space;
      });
      status.textContent = space === "hidden" ? "The hidden space is open" : "The ordinary vault is open";
      demo.classList.remove("is-locked");
      busy = false;
    };
    buttons.forEach((button) => button.addEventListener("click", () => open(button.dataset.space)));
  };

  const setupFill = () => {
    const demo = document.querySelector("[data-demo='fill']");
    if (!demo) {
      return;
    }
    const username = demo.querySelector("[data-username]");
    const password = demo.querySelector("[data-password]");
    const code = demo.querySelector("[data-otp]");
    const loginMenu = demo.querySelector("[data-menu='login']");
    const codeMenu = demo.querySelector("[data-menu='code']");
    const stepOne = demo.querySelector("[data-step='one']");
    const stepTwo = demo.querySelector("[data-step='two']");
    const done = demo.querySelector("[data-step='done']");
    const replay = demo.querySelector("[data-replay]");
    const pickLogin = loginMenu.querySelector("button");
    const pickCode = codeMenu.querySelector("button");
    const status = demo.querySelector("[data-status]");
    let run = 0;

    const reset = () => {
      run += 1;
      username.value = "";
      password.value = "";
      code.value = "";
      loginMenu.hidden = true;
      codeMenu.hidden = true;
      stepOne.hidden = false;
      stepTwo.hidden = true;
      done.hidden = true;
      demo.classList.remove("is-pressed");
      status.textContent = "";
    };

    const fillLogin = async () => {
      const current = run;
      loginMenu.hidden = true;
      username.value = "alex.morgan@example.com";
      password.value = "Lm3$8pQz!vN6@tY1";
      status.textContent = "Username and password filled";
      if (!still.matches) {
        await wait(700);
      }
      if (current !== run) {
        return;
      }
      demo.classList.add("is-pressed");
      if (!still.matches) {
        await wait(260);
      }
      if (current !== run) {
        return;
      }
      demo.classList.remove("is-pressed");
      stepOne.hidden = true;
      stepTwo.hidden = false;
      status.textContent = "The site asks for a one-time code";
    };

    const fillCode = () => {
      codeMenu.hidden = true;
      code.value = sampleCode(Math.floor(Date.now() / 30000)).replace(" ", "");
      stepTwo.hidden = true;
      done.hidden = false;
      status.textContent = "Signed in";
    };

    username.addEventListener("focus", () => {
      if (!username.value) {
        loginMenu.hidden = false;
      }
    });
    username.addEventListener("click", () => {
      if (!username.value) {
        loginMenu.hidden = false;
      }
    });
    code.addEventListener("focus", () => {
      if (!code.value) {
        codeMenu.hidden = false;
      }
    });
    code.addEventListener("click", () => {
      if (!code.value) {
        codeMenu.hidden = false;
      }
    });
    demo.addEventListener("keydown", (event) => {
      if (event.key === "Escape") {
        loginMenu.hidden = true;
        codeMenu.hidden = true;
      }
    });
    pickLogin.addEventListener("click", fillLogin);
    pickCode.addEventListener("click", fillCode);
    replay.addEventListener("click", () => {
      reset();
      play();
    });

    const play = async () => {
      if (still.matches) {
        return;
      }
      const current = run;
      await wait(600);
      if (current !== run) {
        return;
      }
      loginMenu.hidden = false;
      await wait(1300);
      if (current !== run) {
        return;
      }
      await fillLogin();
      await wait(900);
      if (current !== run) {
        return;
      }
      codeMenu.hidden = false;
      await wait(1300);
      if (current !== run) {
        return;
      }
      fillCode();
    };

    reset();
    whenSeen(demo, play);
  };

  const setupTabs = () => {
    const list = document.querySelector(".platform-tabs");
    if (!list) {
      return;
    }
    const tabs = [...list.querySelectorAll("[role='tab']")];
    const select = (chosen, focus) => {
      tabs.forEach((tab) => {
        const on = tab === chosen;
        tab.setAttribute("aria-selected", String(on));
        tab.tabIndex = on ? 0 : -1;
        document.getElementById(tab.getAttribute("aria-controls")).hidden = !on;
      });
      if (focus) {
        chosen.focus();
      }
    };
    tabs.forEach((tab, index) => {
      tab.addEventListener("click", () => select(tab, false));
      tab.addEventListener("keydown", (event) => {
        const moves = { ArrowRight: 1, ArrowLeft: -1 };
        if (event.key in moves) {
          event.preventDefault();
          select(tabs[(index + moves[event.key] + tabs.length) % tabs.length], true);
        } else if (event.key === "Home") {
          event.preventDefault();
          select(tabs[0], true);
        } else if (event.key === "End") {
          event.preventDefault();
          select(tabs[tabs.length - 1], true);
        }
      });
    });
    list.hidden = false;
    document.querySelector(".platform-panels").classList.add("is-tabbed");
    select(tabs[0], false);
  };

  setupTabs();
  setupCodes();
  setupNote();
  setupHidden();
  setupFill();
})();
