#!/usr/bin/env python3
import argparse
import functools
import http.server
import json
import os
import pathlib
import subprocess
import tempfile
import threading
import time
import urllib.request

from e2e import Daemon, Quiet, wait
from real_sites import CHROMIUM_ID, Chromium, WebSocket, box, devtools_ready

PORT = 8772
SITE = f"http://127.0.0.1:{PORT}"
FRESH = f"http://127.0.0.3:{PORT}"
OTHER = f"http://localhost:{PORT}"
MODIFIERS = {"Shift": 8, "Control": 2}
CODES = {"ArrowDown": 40, "ArrowUp": 38, "Escape": 27, "Tab": 9, "Enter": 13, "KeyE": 69, "KeyA": 65}
KEYS = {"KeyE": "e", "KeyA": "a"}


class Brave(Chromium):
    def press(self, name, *held):
        modifiers = sum(MODIFIERS[key] for key in held)
        key = KEYS.get(name, name)
        extra = {"text": "\r"} if name == "Enter" else {}
        self.call("Input.dispatchKeyEvent", type="rawKeyDown" if not extra else "keyDown", key=key, code=name, windowsVirtualKeyCode=CODES[name], modifiers=modifiers, **extra)
        self.call("Input.dispatchKeyEvent", type="keyUp", key=key, code=name, windowsVirtualKeyCode=CODES[name], modifiers=modifiers)
        time.sleep(0.6)

    def tap(self, expression):
        found = box(self, expression)
        self.click(found["x"], found["y"])
        time.sleep(0.6)

    def opened(self):
        return self.inline()["menu"] is not None

    def inline(self):
        document = self.call("DOM.getDocument", depth=-1, pierce=True)["root"]
        stack = [document]
        while stack:
            node = stack.pop()
            if node.get("localName") == "tessera-inline":
                found = {"menu": None, "notice": None, "buttons": {}}
                for root in node.get("shadowRoots", []):
                    for child in root.get("children", []):
                        if child.get("localName") == "iframe":
                            found["menu"] = child
                        elif "notice" in " ".join(child.get("attributes", [])):
                            found["notice"] = text_of(child)
                            for button in nodes(child, "button"):
                                quad = self.call("DOM.getBoxModel", nodeId=button["nodeId"])["model"]["border"]
                                found["buttons"][text_of(button)] = ((quad[0] + quad[2]) / 2, (quad[1] + quad[5]) / 2)
                return found
            stack.extend(node.get("children", []))
            stack.extend(node.get("shadowRoots", []))
        return {"menu": None, "notice": None, "buttons": {}}


def nodes(node, name):
    found = [node] if node.get("localName") == name else []
    for child in node.get("children", []):
        found.extend(nodes(child, name))
    return found


def text_of(node):
    if node.get("nodeType") == 3:
        return node.get("nodeValue", "")
    return "".join(text_of(child) for child in node.get("children", []))


def main():
    parser = argparse.ArgumentParser(description="Walk the keyboard, the next step's code and saving in Brave")
    parser.add_argument("--host", required=True)
    parser.add_argument("--extension", required=True)
    parser.add_argument("--socket", required=True)
    parser.add_argument("--password", default="correct horse battery")
    arguments = parser.parse_args()
    messages = json.loads((pathlib.Path(arguments.extension) / "_locales/en/messages.json").read_text())
    english = lambda key: messages[key]["message"]
    desk = Daemon(arguments.socket)
    desk.call({"op": "unlock", "password": arguments.password})
    pages = pathlib.Path(__file__).resolve().parent / "pages"
    servers = [http.server.ThreadingHTTPServer((address, PORT), functools.partial(Quiet, directory=str(pages))) for address in ("127.0.0.1", "127.0.0.3")]
    for server in servers:
        threading.Thread(target=server.serve_forever, daemon=True).start()
    create = lambda fields: desk.call({"op": "create", "kind": "login", "fields": [{"name": name, "value": value} for name, value in fields]})["id"]
    created = [
        create([("title", "Brave main"), ("username", "main@example.com"), ("password", "brave-Main-1"), ("urls", SITE)]),
        create([("title", "Brave codes"), ("username", "codes@example.com"), ("password", "brave-Codes-2"), ("urls", SITE), ("totp", "otpauth://totp/Codes?secret=JBSWY3DPEHPK3PXP")]),
    ]
    entries = lambda origin: [entry for entry in desk.call({"op": "list"}) if any(url.startswith(origin) for url in entry["urls"])]
    password_of = lambda entry: desk.call({"op": "reveal", "id": entry["id"], "field": "password"})["value"]
    checks = []

    def check(name, condition, detail=""):
        checks.append(bool(condition))
        print(("ok    " if condition else "FAIL  ") + name + (f" ({detail})" if detail and not condition else ""), flush=True)

    profile = tempfile.TemporaryDirectory(prefix="tessera-brave-")
    hosts = pathlib.Path.home() / ".config/BraveSoftware/Brave-Browser/NativeMessagingHosts"
    hosts.mkdir(parents=True, exist_ok=True)
    manifest = hosts / "dev.panzer.tessera.json"
    manifest.write_text(json.dumps({"name": "dev.panzer.tessera", "description": "Tessera browser helper", "path": arguments.host, "type": "stdio", "allowed_origins": [f"chrome-extension://{CHROMIUM_ID}/"]}))
    process = subprocess.Popen(
        ["brave-browser", "--remote-debugging-port=9333", "--remote-allow-origins=*", f"--user-data-dir={profile.name}", f"--load-extension={arguments.extension}",
         "--no-first-run", "--no-default-browser-check", "--password-store=basic", "--window-size=1280,860", "about:blank"],
        stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, env={**os.environ, "TESSERA_SOCKET": arguments.socket})
    b = Brave(9333)
    try:
        wait("the DevTools port", devtools_ready, 30)
        popup = json.loads(urllib.request.urlopen(urllib.request.Request(f"http://127.0.0.1:9333/json/new?chrome-extension://{CHROMIUM_ID}/popup.html", method="PUT"), timeout=10).read())
        pending = wait("the pairing request", lambda: desk.call({"op": "browser-pending"}) or None, 20)
        desk.call({"op": "browser-answer", "code": pending[0]["code"], "allow": True})
        time.sleep(2)
        urllib.request.urlopen(f"http://127.0.0.1:9333/json/close/{popup['id']}", timeout=10).read()
        time.sleep(1)
        b.attach()
        value = lambda expression: b.run(f"const node = {expression}; return node ? node.value : null;")

        b.open(SITE + "/login.html")
        b.tap("document.getElementById('username')")
        check("a click opens the menu", wait("the menu", lambda: b.opened() or None, 5))
        b.press("Escape")
        check("Escape closes it", not b.opened())
        b.press("ArrowDown")
        check("Down on the field opens it again", wait("the menu after Down", lambda: b.opened() or None, 5))
        b.press("Escape")
        b.press("Tab")
        check("Tab into the password field opens its menu", wait("the menu after Tab", lambda: b.opened() or None, 5))
        b.press("Escape")
        b.press("Tab", "Shift")
        check("Shift+Tab back opens the menu of the dismissed field", wait("the menu after Shift+Tab", lambda: b.opened() or None, 5))

        b.open(OTHER + "/code.html")
        b.tap("document.getElementById('code')")
        check("a code field with no saved code shows nothing", not b.opened())
        created.append(create([("title", "Fresh codes"), ("username", "fresh@example.com"), ("password", "brave-Fresh-3"), ("urls", OTHER), ("totp", "otpauth://totp/Fresh?secret=JBSWY3DPEHPK3PXP")]))
        b.tap("document.querySelector('h1')")
        b.tap("document.getElementById('code')")
        check("a code added while the page is open reaches the field by itself", wait("the fresh code", lambda: value("document.getElementById('code')") or None, 10))

        b.open(SITE + "/twostep.html?step=code")
        b.tap("document.getElementById('username')")
        b.field = "document.getElementById('username')"
        menu = wait("the login menu", b.menu, 5)
        b.field = None
        time.sleep(1.0)
        b.click(menu["left"] + 60, menu["top"] + 40 + 23)
        wait("the login fill", lambda: value("document.getElementById('password')") or None, 8)
        chosen = value("document.getElementById('username')")
        b.tap("document.getElementById('next')")
        code = wait("the code by itself", lambda: value("document.getElementById('code')") or None, 10) if chosen == "codes@example.com" else None
        check("the next step's code is filled by itself for the login just used", chosen == "codes@example.com" and code and len(code) == 6, (chosen, code))
        check("a calm notice names the login", english("codeFilled").replace("$TITLE$", "Brave codes") in (b.inline()["notice"] or ""))

        b.open(FRESH + "/register.html")
        for field, typed in (("username", "brave.typed@example.com"), ("new", "Brave-Typed-77"), ("confirm", "Brave-Typed-77")):
            b.tap(f"document.getElementById('{field}')")
            b.press("Escape")
            b.type(typed)
        b.tap("document.getElementById('submit')")
        notice = wait("the saved notice", lambda: (lambda found: found if found and english("savedTitle") in found else None)(b.inline()["notice"]), 10)
        typed = next((entry for entry in entries(FRESH) if entry["username"] == "brave.typed@example.com"), None)
        check("a typed sign-up is saved once it is sent", notice and typed and password_of(typed) == "Brave-Typed-77", typed)
        if typed:
            created.append(typed["id"])

        b.open(FRESH + "/register.html")
        b.tap("document.getElementById('username')")
        b.press("Escape")
        b.type("brave.made@example.com")
        b.tap("document.getElementById('new')")
        b.field = "document.getElementById('new')"
        menu = wait("the strong password menu", b.menu, 5)
        b.field = None
        time.sleep(1.0)
        b.click(menu["left"] + 60, menu["top"] + 40 + 23)
        filled = wait("the strong password", lambda: (lambda pair: pair if pair[0] else None)([value("document.getElementById('new')"), value("document.getElementById('confirm')")]), 8)
        made = wait("the generated save", lambda: next((entry for entry in entries(FRESH) if entry["username"] == "brave.made@example.com"), None), 10)
        created.append(made["id"])
        check("a strong password fills both fields and is saved at once", filled[0] == filled[1] and len(filled[0]) >= 16 and password_of(made) == filled[0], filled)

        def sign_in(name, password):
            b.open(FRESH + "/account.html")
            for field, text in (("username", name), ("password", password)):
                b.tap(f"document.getElementById('{field}')")
                b.press("Escape")
                b.type(text)
            b.tap("document.getElementById('submit')")

        def asked(text):
            return wait(f"the question {text}", lambda: (lambda found: found if found["notice"] and text in found["notice"] else None)(b.inline()), 10)

        sign_in("brave.walk@example.com", "Brave-Walk-1")
        found = asked(english("saveAsk"))
        check("a new login on sign-in only asks", not any(entry["username"] == "brave.walk@example.com" for entry in entries(FRESH)))
        b.click(*found["buttons"][english("saveLogin")])
        walk = wait("the saved login", lambda: next((entry for entry in entries(FRESH) if entry["username"] == "brave.walk@example.com"), None), 10)
        created.append(walk["id"])
        check("Save stores it", password_of(walk) == "Brave-Walk-1")
        sign_in("brave.walk@example.com", "Brave-Other-2")
        found = asked(english("updateAsk").replace("$USER$", "brave.walk@example.com").replace("$SITE$", FRESH.split("//")[1]))
        check("a different password never changes the login by itself", password_of(walk) == "Brave-Walk-1")
        b.click(*found["buttons"][english("updatePassword")])
        check("Update replaces it", wait("the update", lambda: password_of(walk) == "Brave-Other-2" or None, 10))

        edited = create([("title", "Brave edit"), ("username", "edit@example.com"), ("password", "brave-Edit-4"), ("urls", SITE)])
        created.append(edited)
        tab = json.loads(urllib.request.urlopen(urllib.request.Request(f"http://127.0.0.1:9333/json/new?chrome-extension://{CHROMIUM_ID}/popup.html", method="PUT"), timeout=10).read())
        popup = Brave(9333)
        popup.socket = WebSocket(tab["webSocketDebuggerUrl"])
        popup.call("Page.enable")
        popup.call("Runtime.enable")
        wait("the popup search", lambda: popup.run("const box = document.getElementById('search-box'); return box && !box.hidden || null;"), 15)
        popup.run("document.getElementById('search').focus(); return true;")
        popup.type("Brave edit")
        wait("the result", lambda: popup.run("return [...document.querySelectorAll('#list .title')].map((node) => node.textContent).join() === 'Brave edit' || null;"), 10)
        popup.press("KeyE", "Control")
        loaded = wait("the editor", lambda: popup.run("const form = document.getElementById('editor'); return form.hidden ? null : document.getElementById('edit-password').value;"), 10)
        check("Ctrl+E opens the editor in Brave with the stored password", loaded == "brave-Edit-4", loaded)
        desk.call({"op": "update", "id": edited, "fields": [{"name": "password", "value": "phone-Edit-5", "protected": True}], "revision": None})
        popup.press("KeyA", "Control")
        popup.type("Brave edited")
        popup.press("Enter")
        toast = wait("the outcome", lambda: popup.run("return document.getElementById('editor').hidden && document.getElementById('toast').textContent || null;"), 10)
        title = next(entry["title"] for entry in desk.call({"op": "list"}) if entry["id"] == edited)
        check("the title is saved in Brave and the password changed meanwhile is kept", title == "Brave edited" and password_of({"id": edited}) == "phone-Edit-5" and english("fieldTitle") in toast, (title, toast))
    finally:
        if devtools_ready():
            WebSocket(json.loads(devtools_ready())["webSocketDebuggerUrl"]).send(json.dumps({"id": 1, "method": "Browser.close"}))
        process.terminate()
        process.wait(timeout=30)
        profile.cleanup()
        manifest.unlink()
        for entry in created:
            desk.call({"op": "trash", "id": entry})
            desk.call({"op": "purge", "id": entry})
        desk.close()
        for server in servers:
            server.shutdown()
    print(f"{sum(checks)} of {len(checks)} checks passed")


if __name__ == "__main__":
    main()
