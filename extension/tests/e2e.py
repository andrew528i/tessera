#!/usr/bin/env python3
import argparse
import base64
import functools
import http.server
import json
import os
import pathlib
import socket
import subprocess
import tempfile
import threading
import time
import traceback

CTRL = "\ue009"
SHIFT = "\ue008"
ENTER = "\ue007"
ESCAPE = "\ue00c"
TAB = "\ue004"
EXTENSION_ID = "tessera@panzer.dev"
ALT = "\ue00a"
DOWN = "\ue015"
UP = "\ue013"
TITLE = "Tessera test site"
USERNAME = "e2e@example.com"
PASSWORD = "e2e-Secret-Password-1"
SECOND = "Second account"
SECOND_USERNAME = "second@example.com"
SECOND_PASSWORD = "e2e-Second-Password-2"
CARD = "Test Visa"


class Daemon:
    def __init__(self, path):
        self.socket = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
        self.socket.connect(path)
        self.reader = self.socket.makefile("rb")

    def call(self, request):
        self.socket.sendall(json.dumps(request).encode() + b"\n")
        reply = json.loads(self.reader.readline())
        if "error" in reply:
            raise RuntimeError(f"{request['op']}: {reply['error']}")
        return reply["ok"]

    def close(self):
        self.reader.close()
        self.socket.close()


class Marionette:
    def __init__(self, port):
        deadline = time.time() + 60
        while True:
            try:
                self.socket = socket.create_connection(("127.0.0.1", port), timeout=60)
                break
            except OSError:
                if time.time() > deadline:
                    raise
                time.sleep(0.5)
        self.buffer = b""
        self.counter = 0
        self.receive()

    def receive(self):
        while b":" not in self.buffer:
            self.buffer += self.read()
        length, _, rest = self.buffer.partition(b":")
        length = int(length)
        while len(rest) < length:
            rest += self.read()
        self.buffer = rest[length:]
        return json.loads(rest[:length])

    def read(self):
        chunk = self.socket.recv(65536)
        if not chunk:
            raise RuntimeError("Firefox closed the Marionette connection")
        return chunk

    def call(self, name, **parameters):
        self.counter += 1
        body = json.dumps([0, self.counter, name, parameters]).encode()
        self.socket.sendall(str(len(body)).encode() + b":" + body)
        while True:
            _, counter, error, result = self.receive()
            if counter == self.counter:
                break
        if error:
            raise RuntimeError(f"{name}: {error.get('error')}: {error.get('message')}")
        return result

    def context(self, value):
        self.call("Marionette:SetContext", value=value)

    def run(self, script, *args):
        return self.call("WebDriver:ExecuteScript", script=script, args=list(args))["value"]

    def find(self, selector):
        return self.call("WebDriver:FindElement", using="css selector", value=selector)["value"]

    def keys(self, *values):
        down = [{"type": "keyDown", "value": value} for value in values]
        up = [{"type": "keyUp", "value": value} for value in reversed(values)]
        self.call("WebDriver:PerformActions", actions=[{"type": "key", "id": "keyboard", "actions": down + up}])
        self.call("WebDriver:ReleaseActions")


def welcome_tab(m, seconds=6):
    here = m.call("WebDriver:GetWindowHandle")["value"]
    handles = lambda: (lambda found: found if isinstance(found, list) else found["value"])(m.call("WebDriver:GetWindowHandles"))
    try:
        other = wait("the welcome page", lambda: next((handle for handle in handles() if handle != here), None), seconds)
    except AssertionError:
        return None
    return here, other


def add_extension(m, path):
    m.call("Addon:Install", path=path, temporary=True)
    found = welcome_tab(m)
    if found:
        here, other = found
        m.call("WebDriver:SwitchToWindow", handle=other, focus=True)
        m.call("WebDriver:CloseWindow")
        m.call("WebDriver:SwitchToWindow", handle=here, focus=True)


def wait(what, check, seconds=15):
    deadline = time.time() + seconds
    while True:
        value = check()
        if value:
            return value
        if time.time() > deadline:
            raise AssertionError(f"timed out waiting for {what}")
        time.sleep(0.2)


class Quiet(http.server.SimpleHTTPRequestHandler):
    def log_message(self, *args):
        pass


POPUP = "document.querySelector('browser.webextension-popup-browser')"
INLINE = (
    "const host = document.querySelector('tessera-inline');"
    "const root = host && host.openOrClosedShadowRoot;"
    "const box = (node) => { if (!node || !node.isConnected) return null; const r = node.getBoundingClientRect(); return {x: r.left + r.width / 2, y: r.top + r.height / 2, top: r.top, left: r.left, width: r.width, height: r.height}; };"
    "const notice = root && root.querySelector('.notice');"
    "return {menu: box(root && root.querySelector('iframe')), notice: notice ? {text: notice.querySelector('.words').textContent, ask: notice.classList.contains('ask'),"
    " buttons: Object.fromEntries([...notice.querySelectorAll('button')].map((button) => [button.textContent, box(button)]))} : null};"
)

MENU = (
    "const page = document.querySelector('tessera-inline')?.openOrClosedShadowRoot?.querySelector('iframe')?.contentDocument;"
    "if (!page || page.readyState !== 'complete') return null;"
    "const state = page.getElementById('state'); const list = page.getElementById('list');"
    "if (!state || !list) return null;"
    "return {state: state.hidden ? '' : state.dataset.state, unlock: page.getElementById('unlock')?.textContent ?? '',"
    " mark: page.querySelector('.bar svg.mark')?.getAttribute('viewBox') ?? '', brand: page.querySelector('.bar h1')?.textContent ?? '',"
    " rows: list.hidden ? [] : [...list.querySelectorAll('.title')].map((node) => node.textContent),"
    " active: list.hidden ? null : list.querySelector('[aria-selected=true] .title')?.textContent ?? null};"
)


class Browser:
    def __init__(self, marionette, shots):
        self.m = marionette
        self.shots = shots

    def open(self, url):
        self.m.context("content")
        self.m.call("WebDriver:Navigate", url=url)

    def popup(self):
        self.m.context("chrome")
        self.m.keys(CTRL, SHIFT, "L")
        wait("the popup", lambda: self.m.run(
            f"const popup = {POPUP};"
            "return popup && popup.contentDocument?.readyState === 'complete' && popup.contentDocument.getElementById('vault') ? true : null;"))

    def popup_run(self, script):
        self.m.context("chrome")
        return self.m.run(f"const page = {POPUP}?.contentDocument; if (!page) return null; {script}")

    def popup_state(self, ready=lambda state: True):
        def read():
            state = self.popup_run(
                "const state = page.getElementById('state');"
                "const list = page.getElementById('list');"
                "const vault = page.getElementById('vault');"
                "const pill = vault.hidden ? '' : vault.textContent;"
                "if (!state.hidden && state.dataset.state === 'loading') return null;"
                "if (!state.hidden) return {state: state.querySelector('h2')?.textContent ?? '',"
                " body: state.querySelector('p')?.textContent ?? '', code: state.querySelector('.code')?.textContent ?? '', vault: pill,"
                " unlock: state.querySelector('#unlock')?.textContent ?? '', focused: page.activeElement?.id ?? ''};"
                "if (!list.hidden) return {logins: [...list.querySelectorAll('.title')].map((node) => node.textContent),"
                " active: list.querySelector('[aria-selected=true] .title')?.textContent, section: page.getElementById('section').textContent,"
                " searching: page.activeElement === page.getElementById('search'), vault: pill};"
                "return null;")
            return state if state and ready(state) else None
        return wait("the popup to settle", read)

    def press(self, *keys):
        self.m.context("chrome")
        self.m.keys(*keys)

    def type(self, text):
        self.m.context("chrome")
        for character in text:
            self.m.keys(character)

    def shot_popup(self, name):
        if not self.shots:
            return
        self.m.context("chrome")
        time.sleep(0.3)
        try:
            picture = self.m.run(
                f"const popup = {POPUP};"
                "return popup.browsingContext.currentWindowGlobal.drawSnapshot(null, 1, 'white').then((bitmap) => {"
                " const canvas = document.createElementNS('http://www.w3.org/1999/xhtml', 'canvas');"
                " canvas.width = bitmap.width; canvas.height = bitmap.height;"
                " canvas.getContext('2d').drawImage(bitmap, 0, 0);"
                " return canvas.toDataURL('image/png'); });")
        except RuntimeError as error:
            print(f"note  no screenshot {name}: {error}", flush=True)
            return
        (self.shots / f"{name}.png").write_bytes(base64.b64decode(picture.split(",", 1)[1]))

    def shot_page(self, name):
        if not self.shots:
            return
        self.m.context("content")
        picture = self.m.call("WebDriver:TakeScreenshot", full=False)["value"]
        (self.shots / f"{name}.png").write_bytes(base64.b64decode(picture))

    def closed(self, what):
        self.m.context("chrome")
        wait(what, lambda: self.m.run(f"return {POPUP} ? null : true;"))

    def close_popup(self):
        self.press(ESCAPE)
        self.closed("the popup to close")

    def choose(self):
        self.press(ENTER)
        self.closed("the popup to close after filling")

    def values(self, script):
        self.m.context("content")
        return self.m.run(script)

    def fields(self, selector="#username, #password, #trap, #trap-password", root="document"):
        return self.values(
            f"return Object.fromEntries([...{root}.querySelectorAll('{selector}')]"
            ".map((input) => [input.id, {value: input.value, typed: input.dataset.typed || ''}]));")

    def inline(self):
        self.m.context("content")
        return self.m.call("WebDriver:ExecuteScript", script=INLINE, args=[], sandbox="system")["value"]

    def click_at(self, x, y):
        self.m.context("content")
        actions = [{"type": "pointerMove", "x": int(x), "y": int(y), "origin": "viewport"}, {"type": "pointerDown", "button": 0}, {"type": "pointerUp", "button": 0}]
        self.m.call("WebDriver:PerformActions", actions=[{"type": "pointer", "id": "mouse", "parameters": {"pointerType": "mouse"}, "actions": actions}])
        self.m.call("WebDriver:ReleaseActions")

    def click(self, script):
        box = self.values(f"const node = {script}; node.scrollIntoView({{block: 'center'}}); const r = node.getBoundingClientRect();"
                          "const frame = node.ownerDocument.defaultView.frameElement; const o = frame ? frame.getBoundingClientRect() : {left: 0, top: 0};"
                          "return {x: o.left + r.left + Math.min(20, r.width / 2), y: o.top + r.top + r.height / 2};")
        self.click_at(box["x"], box["y"])

    def keys(self, *values):
        self.m.context("content")
        self.m.keys(*values)

    def type_page(self, text):
        self.m.context("content")
        for character in text:
            self.m.keys(character)

    def menu_view(self):
        self.m.context("content")
        return self.m.call("WebDriver:ExecuteScript", script=MENU, args=[], sandbox="system")["value"]

    def no_menu(self):
        time.sleep(1.2)
        return self.inline()["menu"] is None

    def auto_menu(self):
        return wait("the menu under the field", lambda: self.inline()["menu"], 5)

    def open_menu(self):
        try:
            menu = wait("the menu under the field", lambda: self.inline()["menu"], 3)
        except AssertionError:
            self.keys(ALT, DOWN)
            menu = wait("the menu from Alt+Down", lambda: self.inline()["menu"])
        time.sleep(1.0)
        return menu

    def pick(self, row=0):
        menu = self.open_menu()
        self.click_at(menu["left"] + 60, menu["top"] + 40 + 23 + row * 46)


def firefox_profile(directory, marionette_port, dark, language, scale):
    prefs = {
        "marionette.port": marionette_port,
        "browser.shell.checkDefaultBrowser": False,
        "browser.startup.homepage_override.mstone": "ignore",
        "browser.aboutwelcome.enabled": False,
        "datareporting.policy.dataSubmissionEnabled": False,
        "toolkit.telemetry.reportingpolicy.firstRun": False,
        "app.update.disabledForTesting": True,
        "extensions.autoDisableScopes": 0,
        "intl.locale.requested": language,
        "ui.systemUsesDarkTheme": 1 if dark else 0,
        "extensions.webextensions.remote": False,
        "layout.css.devPixelsPerPx": str(scale),
    }
    lines = [f"user_pref({json.dumps(name)}, {json.dumps(value)});" for name, value in prefs.items()]
    (directory / "user.js").write_text("\n".join(lines) + "\n")


def install_manifests(host):
    manifest = {
        "name": "dev.panzer.tessera",
        "description": "Tessera browser helper",
        "path": host,
        "type": "stdio",
        "allowed_extensions": [EXTENSION_ID],
    }
    written = []
    for folder in (pathlib.Path.home() / ".mozilla/native-messaging-hosts", pathlib.Path.home() / ".config/mozilla/native-messaging-hosts"):
        path = folder / "dev.panzer.tessera.json"
        if path.exists():
            continue
        folder.mkdir(parents=True, exist_ok=True)
        path.write_text(json.dumps(manifest, indent=2) + "\n")
        written.append(path)
    return written


def create(desk, kind, fields):
    return desk.call({"op": "create", "kind": kind, "fields": [{"name": name, "value": value} for name, value in fields]})["id"]


def main():
    parser = argparse.ArgumentParser(description="Fill logins and cards end to end with the Tessera extension in headless Firefox")
    parser.add_argument("--host", required=True, help="full path of tessera-browser-host")
    parser.add_argument("--extension", required=True, help="the Firefox build of the extension")
    parser.add_argument("--password", default="correct horse battery")
    parser.add_argument("--socket", default=os.environ.get("TESSERA_SOCKET", "/run/tessera/tessera.sock"))
    parser.add_argument("--port", type=int, default=8765)
    parser.add_argument("--marionette", type=int, default=2829)
    parser.add_argument("--shots", help="save screenshots of the popup and the inline menu into this folder")
    parser.add_argument("--dark", action="store_true", help="run with the dark theme")
    parser.add_argument("--language", default="en-US", help="the browser language, for example ru")
    parser.add_argument("--only-shots", action="store_true", help="only take the screenshots, skip the slow checks")
    parser.add_argument("--only", action="append", help="run only this check group after pairing, for example 'fast and double' (repeatable)")
    parser.add_argument("--scale", type=float, default=1.0, help="device pixels per CSS pixel, 2 for a HiDPI screen")
    arguments = parser.parse_args()

    pages = pathlib.Path(__file__).resolve().parent / "pages"
    servers = [http.server.ThreadingHTTPServer((address, arguments.port), functools.partial(Quiet, directory=str(pages))) for address in ("127.0.0.1", "127.0.0.2", "127.0.0.3")]
    for server in servers:
        threading.Thread(target=server.serve_forever, daemon=True).start()
    site = f"http://127.0.0.1:{arguments.port}"
    other = f"http://localhost:{arguments.port}"
    plain = f"http://127.0.0.2:{arguments.port}"
    folder = {"en-US": "en", "pt-BR": "pt_BR"}.get(arguments.language, arguments.language)
    messages = json.loads((pathlib.Path(arguments.extension) / f"_locales/{folder}/messages.json").read_text())
    english = lambda key: messages[key]["message"]
    shots = pathlib.Path(arguments.shots) if arguments.shots else None
    if shots:
        shots.mkdir(parents=True, exist_ok=True)

    desk = Daemon(arguments.socket)
    desk.call({"op": "unlock", "password": arguments.password})
    created = [
        create(desk, "login", [("title", TITLE), ("username", USERNAME), ("password", PASSWORD), ("urls", site + "/login")]),
        create(desk, "login", [("title", SECOND), ("username", SECOND_USERNAME), ("password", SECOND_PASSWORD), ("urls", site),
                               ("totp", "otpauth://totp/Second?secret=JBSWY3DPEHPK3PXP")]),
        create(desk, "card", [("title", CARD), ("card.holder", "Alex Doe"), ("card.number", "4111 1111 1111 1111"), ("card.expiry", "08/29"), ("card.cvv", "123")]),
    ]

    written = install_manifests(arguments.host)
    profile = tempfile.TemporaryDirectory(prefix="tessera-e2e-")
    firefox_profile(pathlib.Path(profile.name), arguments.marionette, arguments.dark, arguments.language, arguments.scale)
    firefox = subprocess.Popen(
        ["firefox", "--headless", "--marionette", "--remote-allow-system-access", "--no-remote", "--profile", profile.name, "about:blank"],
        stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, env={**os.environ, "MOZ_HEADLESS": "1", "MOZ_HEADLESS_WIDTH": str(round(1280 * arguments.scale)), "MOZ_HEADLESS_HEIGHT": str(round(800 * arguments.scale))})
    checks = []

    def check(name, condition, detail=""):
        checks.append((name, bool(condition)))
        print(("ok    " if condition else "FAIL  ") + name + (f" ({detail})" if detail and not condition else ""), flush=True)

    def guarded(name, run):
        try:
            run()
        except Exception as error:
            line = traceback.extract_tb(error.__traceback__)[-1].lineno
            check(name, False, f"{error!r} at line {line}")

    m = None
    try:
        m = Marionette(arguments.marionette)
        m.call("WebDriver:NewSession", capabilities={})
        langpack = pathlib.Path(f"/usr/lib64/firefox/langpacks/langpack-{arguments.language}@firefox.mozilla.org.xpi")
        if langpack.exists():
            m.call("Addon:Install", path=str(langpack), temporary=True)
            time.sleep(3)
        add_extension(m, arguments.extension)
        b = Browser(m, shots)
        empty = lambda found: all(not field["value"] for field in found.values())

        def pairing():
            b.open(site + "/login.html")
            b.popup()
            state = b.popup_state(lambda state: state.get("code"))
            b.shot_popup("popup-pair")
            code = state["code"].replace(" ", "")
            pending = desk.call({"op": "browser-pending"})
            check("the popup shows the code Tessera Desktop shows", [entry["code"] for entry in pending] == [code], (state, pending))
            check("the request names the browser", pending and pending[0]["name"] == "Firefox", pending)
            desk.call({"op": "browser-answer", "code": code, "allow": True})
            state = b.popup_state(lambda state: "logins" in state)
            check("after Allow the popup goes on to the logins", state.get("vault") == english("stateUnlocked"), state)
            b.close_popup()

        def locked():
            desk.call({"op": "lock"})
            b.open(site + "/login.html")
            b.popup()
            state = b.popup_state(lambda state: "state" in state and state["state"] != english("loadingTitle"))
            b.shot_popup("popup-locked")
            check("a locked vault shows the locked popup", state.get("state") == english("lockedTitle") and state.get("vault") == english("stateLocked"), state)
            check("the locked popup says how to unlock", state.get("body") == english("lockedBody"), state)
            check("the locked popup offers Unlock Tessera with the focus on it", state.get("unlock") == english("unlock") and state.get("focused") == "unlock", state)
            desk.call({"op": "unlock", "password": arguments.password})
            state = b.popup_state(lambda state: "logins" in state)
            check("the popup lists the logins by itself after unlocking", sorted(state.get("logins", [])) == sorted([TITLE, SECOND]), state)
            b.close_popup()
            desk.call({"op": "lock"})
            b.open(site + "/login.html")
            b.click("document.getElementById('username')")
            b.auto_menu()
            view = wait("the locked menu", lambda: (lambda view: view if view and view["state"] == "locked" else None)(b.menu_view()))
            b.shot_page("inline-locked-menu")
            check("the locked menu offers Unlock Tessera", view["unlock"] == english("unlock"), view)
            check("nothing is filled while locked", empty(b.fields()))
            desk.call({"op": "unlock", "password": arguments.password})
            view = wait("the menu after unlocking", lambda: (lambda view: view if view and view["rows"] else None)(b.menu_view()))
            check("the menu lists the logins by itself after unlocking", sorted(view["rows"]) == sorted([TITLE, SECOND]), view)

        def lock_while_open():
            b.open(site + "/login.html")
            b.popup()
            b.popup_state(lambda state: "logins" in state)
            desk.call({"op": "lock"})
            state = b.popup_state(lambda state: state.get("state") == english("lockedTitle"))
            check("the popup notices when Tessera locks while it is open", state.get("vault") == english("stateLocked"), state)
            b.close_popup()
            desk.call({"op": "unlock", "password": arguments.password})

        def popup_fill():
            b.open(site + "/login.html")
            b.popup()
            state = b.popup_state()
            b.shot_popup("popup-logins")
            check("the popup suggests both logins of this site", sorted(state.get("logins", [])) == sorted([TITLE, SECOND]), state)
            check("the search field has the focus and the first login is selected", state.get("searching") and state.get("active") in (TITLE, SECOND), state)
            first = state.get("active")
            b.choose()
            values = b.fields()
            wanted = (USERNAME, PASSWORD) if first == TITLE else (SECOND_USERNAME, SECOND_PASSWORD)
            check("Enter fills the selected login", (values["username"]["value"], values["password"]["value"]) == wanted, values)
            check("the page saw typing events", values["username"]["typed"] == "yes" and values["password"]["typed"] == "yes", values)
            check("hidden and off-screen fields stay empty", values["trap"]["value"] == "" and values["trap-password"]["value"] == "", values)
            m.context("content")
            m.call("WebDriver:SwitchToFrame", element=m.find("#frame"))
            framed = b.fields("#username, #password")
            m.call("WebDriver:SwitchToParentFrame")
            check("a cross-origin frame stays empty", empty(framed), framed)

        def popup_search_and_copy():
            b.open(other + "/login.html")
            b.popup()
            state = b.popup_state()
            b.shot_popup("popup-empty")
            check("another origin gets no suggestions", state.get("state") and "localhost" in state["state"], state)
            b.type("second")
            state = b.popup_state(lambda state: "logins" in state)
            b.shot_popup("popup-search")
            check("search finds a login of another site", state.get("logins") == [SECOND], state)
            b.popup_run("page.querySelector('[aria-selected=true] .ghost:nth-of-type(2)').click(); return true;")
            toast = wait("the copy toast", lambda: b.popup_run("return page.getElementById('toast').textContent || null;"))
            check("copying says when the clipboard clears", "15" in toast, toast)
            m.context("chrome")
            copied = m.run("return navigator.clipboard.readText();")
            check("the password is on the clipboard", copied == SECOND_PASSWORD, copied)
            def clipboard(expected):
                try:
                    return wait("the clipboard", lambda: (lambda value: value if value == expected else None)((m.context("chrome"), m.run("return navigator.clipboard.readText();"))[1]), 6)
                except AssertionError:
                    m.context("chrome")
                    return m.run("return navigator.clipboard.readText();")
            b.press(CTRL, ALT, "u")
            username = clipboard(SECOND_USERNAME)
            check("Ctrl+Alt+U in the popup copies the username of the selected login", username == SECOND_USERNAME, username)
            b.press(CTRL, "c")
            copied = clipboard(SECOND_PASSWORD)
            check("Ctrl+C in the popup copies its password", copied == SECOND_PASSWORD, copied)
            b.close_popup()
            time.sleep(16)
            m.context("chrome")
            cleared = m.run("return navigator.clipboard.readText();")
            check("the clipboard is cleared after 15 seconds", cleared == "", cleared)
            check("a login of another site is never filled", empty(b.fields()))

        def popup_states():
            b.open(site + "/signup.html")
            b.popup()
            b.popup_state(lambda state: "logins" in state)
            b.press(ENTER)
            state = b.popup_state(lambda state: "state" in state)
            check("a sign-up form is not filled with a saved password", state.get("state"), state)
            b.close_popup()
            check("the sign-up fields stay empty", empty(b.fields("#new, #confirm")))
            b.open("about:blank")
            b.popup()
            state = b.popup_state()
            b.shot_popup("popup-unsupported")
            check("a browser page offers search but no fill", state.get("state"), state)
            b.close_popup()

        def inline_login():
            b.open(site + "/login.html")
            b.click("document.getElementById('username')")
            menu = b.auto_menu()
            time.sleep(1.0)
            b.shot_page("inline-login")
            field = b.values("const r = document.getElementById('username').getBoundingClientRect(); return {left: r.left, bottom: r.bottom};")
            check("clicking into a login field opens the menu right under it", menu["width"] >= 300 and 0 <= menu["top"] - field["bottom"] <= 12 and abs(menu["left"] - field["left"]) <= 2, (menu, field))
            view = b.menu_view()
            check("the menu header shows the Tessera logo and name", view and view["mark"] == "0 0 16 16" and view["brand"] == "Tessera", view)
            b.keys(ESCAPE)
            b.open(site + "/eye.html")
            b.click("document.getElementById('password')")
            b.auto_menu()
            time.sleep(1.0)
            b.shot_page("inline-eye")
            check("a password field with a show-password toggle keeps the toggle free and gets the menu", b.values("return document.querySelector('.eye').getBoundingClientRect().width > 0;"))
            b.open(site + "/login.html")
            b.click("document.getElementById('username')")
            menu = b.auto_menu()
            time.sleep(1.0)
            b.click_at(menu["left"] + 60, menu["top"] + 40 + 23)
            values = wait("the inline fill", lambda: (lambda found: found if found["password"]["value"] else None)(b.fields()))
            check("the inline menu fills the login", values["username"]["value"] in (USERNAME, SECOND_USERNAME) and values["password"]["value"], values)
            check("the menu closes after filling", wait("the menu to close", lambda: b.inline()["menu"] is None))

        def inline_dialog():
            b.open(site + "/nativedialog.html")
            b.click("document.getElementById('open')")
            menu = b.auto_menu()
            check("a sign-in dialog of the page opens the menu on the field it focuses", b.values("return document.activeElement.id;") == "username")
            time.sleep(1.0)
            b.click_at(menu["left"] + 60, menu["top"] + 40 + 23)
            filled = wait("the fill inside the dialog", lambda: (lambda fields: fields if fields["password"]["value"] else None)(b.fields()), 8)
            check("the menu can be clicked over an open dialog", filled["password"]["value"] in (PASSWORD, SECOND_PASSWORD), filled)

        def inline_focus():
            b.open(site + "/login.html")
            b.click("document.getElementById('username')")
            b.auto_menu()
            b.keys(ESCAPE)
            check("Escape closes the menu", wait("the menu to close", lambda: b.inline()["menu"] is None))
            check("a dismissed menu does not come back by itself", b.no_menu())
            b.click("document.getElementById('username')")
            b.auto_menu()
            check("clicking the field again brings the menu back", True)
            b.keys(TAB)
            menu = b.auto_menu()
            field = b.values("const r = document.getElementById('password').getBoundingClientRect(); return {bottom: r.bottom, focused: document.activeElement.id};")
            check("tabbing into the password field opens its menu under it", field["focused"] == "password" and 0 <= menu["top"] - field["bottom"] <= 12, (menu, field))
            b.click("document.querySelector('h1')")
            check("clicking elsewhere closes the menu", wait("the menu to close", lambda: b.inline()["menu"] is None))
            b.open(other + "/login.html")
            b.click("document.getElementById('username')")
            view = wait("the reason", lambda: (lambda view: view if view and view["state"] == "menu_empty" else None)(b.menu_view()), 8)
            check("a site without saved logins says so on a click", view["rows"] == [], view)

        def inline_negative():
            b.open(site + "/plain.html")
            for field in ("search", "newsletter", "author", "chat"):
                b.click(f"document.getElementById('{field}')")
                check(f"no menu in the {field} field", b.no_menu())

        def inline_clickjacking():
            b.open(site + "/login.html")
            b.click("document.getElementById('password')")
            menu = b.open_menu()
            m.context("content")
            kept = m.call("WebDriver:ExecuteScript", script="const host = document.querySelector('tessera-inline'); host.style.setProperty('opacity', '0.01', 'important'); host.style.setProperty('visibility', 'hidden', 'important'); return getComputedStyle(host).opacity === '1' && getComputedStyle(host).visibility === 'visible';", args=[], sandbox="system")["value"]
            check("the page cannot make the menu itself transparent or hidden", kept)
            m.call("WebDriver:ExecuteScript", script="document.documentElement.style.opacity = '0.01'; return true;", args=[], sandbox="system")
            time.sleep(0.5)
            b.click_at(menu["left"] + 60, menu["top"] + 40 + 23)
            time.sleep(1.5)
            check("a menu made transparent through the page fills nothing", empty(b.fields()))
            b.open(site + "/login.html")
            time.sleep(1.0)
            b.values("const field = document.getElementById('username'); field.focus();"
                     "for (const kind of ['pointerdown', 'mousedown', 'click']) field.dispatchEvent(new MouseEvent(kind, {bubbles: true, composed: true})); return true;")
            time.sleep(1.5)
            check("focus and clicks made up by the page fill nothing", empty(b.fields()))

        def multi_step_reload():
            b.open(site + "/identifier.html")
            b.click("document.getElementById('identifierId')")
            b.keys(ALT, DOWN)
            menu = wait("the menu from the keyboard", lambda: b.inline()["menu"])
            time.sleep(1.0)
            b.shot_page("inline-username-step")
            b.click_at(menu["left"] + 60, menu["top"] + 40 + 23 + 46)
            filled = wait("the username step", lambda: b.values("return document.getElementById('identifierId').value || null;"))
            check("a username-only first step is filled", filled in (USERNAME, SECOND_USERNAME), filled)
            chosen = SECOND_PASSWORD if filled == SECOND_USERNAME else PASSWORD
            b.values("document.querySelector('form').submit(); return true;")
            wait("the password step", lambda: b.values("return document.getElementById('password') ? true : null;"))
            b.click("document.getElementById('password')")
            menu = b.open_menu()
            b.shot_page("inline-password-step")
            b.click_at(menu["left"] + 60, menu["top"] + 40 + 23)
            password = wait("the password step fill", lambda: b.values("return document.getElementById('password').value || null;"))
            check("the next page offers the login chosen on the first step first", password == chosen, password)
            b.click("document.getElementById('show')")
            b.values("document.getElementById('password').value = ''; return true;")
            b.click("document.getElementById('password')")
            b.pick()
            shown = wait("the shown password fill", lambda: b.values("return document.getElementById('password').value || null;"))
            check("a password shown as text is still filled", shown == chosen, shown)

        def multi_step_spa():
            b.open(site + "/steps.html")
            wait("the late form", lambda: b.values("return document.getElementById('username') ? true : null;"))
            b.click("document.getElementById('username')")
            b.pick()
            filled = wait("the SPA username", lambda: b.values("return document.getElementById('username').value || null;"))
            check("a form rendered late by script is filled", filled in (USERNAME, SECOND_USERNAME), filled)
            b.click("document.getElementById('next')")
            wait("the SPA password step", lambda: b.values("return document.getElementById('password') ? true : null;"))
            b.click("document.getElementById('password')")
            b.pick()
            password = wait("the SPA password", lambda: b.values("return document.getElementById('password').value || null;"))
            check("the password step after a route change is filled", password in (PASSWORD, SECOND_PASSWORD), password)

        def shadow_and_frames():
            b.open(site + "/shadow.html")
            b.click("document.querySelector('login-box').shadowRoot.getElementById('username')")
            b.pick()
            found = wait("the shadow fill", lambda: b.values("const root = document.querySelector('login-box').shadowRoot; return root.getElementById('password').value ? [root.getElementById('username').value, root.getElementById('password').value] : null;"))
            check("fields inside an open shadow root are filled", found[1] in (PASSWORD, SECOND_PASSWORD), found)
            b.open(site + "/framed.html")
            wait("the frame", lambda: b.values("const d = document.getElementById('inner').contentDocument; return d && d.getElementById('username') ? true : null;"))
            b.click("document.getElementById('inner').contentDocument.getElementById('username')")
            b.pick()
            found = wait("the framed fill", lambda: b.values("const d = document.getElementById('inner').contentDocument; return d.getElementById('password').value ? [d.getElementById('username').value, d.getElementById('password').value] : null;"))
            check("fields in a same-origin frame with autocomplete off are filled", found[1] in (PASSWORD, SECOND_PASSWORD), found)

        def one_time_code():
            b.open(site + "/code.html")
            b.click("document.getElementById('code')")
            b.pick()
            code = wait("the code fill", lambda: b.values("return document.getElementById('code').value || null;"))
            check("a two-factor field gets the one-time code", len(code) == 6 and code.isdigit(), code)

        def search_enter_race():
            b.open(site + "/login.html")
            b.popup()
            b.popup_state(lambda state: "logins" in state)
            b.type("second")
            b.press(ENTER)
            b.closed("the popup to close after a fast Enter")
            values = b.fields()
            check("Enter right after typing fills the login that was typed", values["username"]["value"] == SECOND_USERNAME, values)

        def code_less_login():
            b.open(site + "/combined.html")
            b.click("document.getElementById('password')")
            menu = b.open_menu()
            b.click_at(menu["left"] + 60, menu["top"] + 40 + 23)
            found = wait("the combined fill", lambda: (lambda found: found if found["password"]["value"] else None)(b.fields("#username, #password, #code")))
            first_has_code = found["username"]["value"] == SECOND_USERNAME
            check("a login fills its username and password on a form with a code field", found["password"]["value"] in (PASSWORD, SECOND_PASSWORD), found)
            check("the code field gets a code only from a login that has one", bool(found["code"]["value"]) == first_has_code, found)
            b.open(site + "/combined.html")
            b.click("document.getElementById('username')")
            menu = b.open_menu()
            b.click_at(menu["left"] + 60, menu["top"] + 40 + 23 + 46)
            found = wait("the second combined fill", lambda: (lambda found: found if found["password"]["value"] else None)(b.fields("#username, #password, #code")))
            check("the other login fills too, with or without a code", found["password"]["value"] in (PASSWORD, SECOND_PASSWORD) and bool(found["code"]["value"]) == (found["username"]["value"] == SECOND_USERNAME), found)

        def fast_and_double():
            b.open(site + "/login.html")
            b.click("document.getElementById('username')")
            b.keys(ALT, DOWN)
            b.keys(ALT, DOWN)
            wait("the menu from the keyboard", lambda: b.inline()["menu"])
            time.sleep(0.15)
            b.keys(ENTER)
            values = wait("the fast fill", lambda: (lambda found: found if found["password"]["value"] else None)(b.fields()))
            check("Alt+Down and Enter right away fills instead of blaming the page", values["password"]["value"] in (PASSWORD, SECOND_PASSWORD), values)
            m.context("content")
            frames = m.call("WebDriver:ExecuteScript", script="return document.querySelector('tessera-inline').openOrClosedShadowRoot.querySelectorAll('iframe').length;", args=[], sandbox="system")["value"]
            check("a double Alt+Down leaves no second menu behind", frames == 0, frames)

        def menu_error_state():
            b.open(site + "/login.html")
            b.click("document.getElementById('password')")
            menu = b.open_menu()
            desk.call({"op": "lock"})
            b.click_at(menu["left"] + 60, menu["top"] + 40 + 23)
            time.sleep(1.5)
            box = b.inline()["menu"]
            b.shot_page("inline-locked")
            check("a fill that fails shows its reason in a menu tall enough for it", box and box["height"] >= 130, box)
            view = b.menu_view()
            check("a fill refused because Tessera locked offers Unlock Tessera", view and view["state"] == "locked" and view["unlock"] == english("unlock"), view)
            desk.call({"op": "unlock", "password": arguments.password})
            view = wait("the menu after unlocking", lambda: (lambda view: view if view and view["rows"] else None)(b.menu_view()))
            check("the menu comes back with the logins after unlocking", len(view["rows"]) == 2, view)

        def formless():
            b.open(site + "/formless.html")
            wait("the late form", lambda: b.values("return document.getElementById('password') ? true : null;"))
            b.click("document.getElementById('search')")
            check("no menu in a header search box next to a form-less login", b.no_menu())
            b.click("document.getElementById('newsletter')")
            check("no menu in a footer newsletter box next to a form-less login", b.no_menu())
            b.click("document.getElementById('username')")
            b.pick()
            values = wait("the form-less fill", lambda: (lambda found: found if found["password"]["value"] else None)(b.fields("#username, #password, #search, #newsletter")))
            check("a login without a form element is filled", values["password"]["value"] in (PASSWORD, SECOND_PASSWORD), values)
            check("the search and newsletter boxes stay empty", not values["search"]["value"] and not values["newsletter"]["value"], values)

        def insecure_card():
            b.open(plain + "/checkout.html")
            b.click("document.getElementById('number')")
            check("no card menu on a card form without TLS", b.no_menu())

        def cards():
            b.open(site + "/checkout.html")
            b.click("document.getElementById('number')")
            menu = b.open_menu()
            b.shot_page("inline-card")
            b.click_at(menu["left"] + 60, menu["top"] + 40 + 23)
            found = wait("the card fill", lambda: (lambda found: found if found["number"]["value"] else None)(b.fields("#number, #expiry, #cvc, #holder, #email, #postal")))
            check("the card number, expiry, code and holder are filled", [found[name]["value"] for name in ("number", "expiry", "cvc", "holder")] == ["4111111111111111", "08/29", "123", "Alex Doe"], found)
            check("billing fields without saved values stay empty", found["email"]["value"] == "" and found["postal"]["value"] == "", found)
            m.context("content")
            m.call("WebDriver:SwitchToFrame", element=m.find("#processor"))
            processor = b.fields("#number")
            m.call("WebDriver:SwitchToParentFrame")
            check("a payment processor frame of another origin stays empty", empty(processor), processor)
            b.open(site + "/split.html")
            b.click("document.getElementById('number')")
            b.pick()
            split = wait("the split card fill", lambda: b.values("return document.getElementById('number').value ? ['number', 'month', 'year', 'cvc'].map((id) => document.getElementById(id).value) : null;"))
            check("split month and year selects are chosen", split == ["4111111111111111", "8", "29", "123"], split)

        def popup_cards():
            b.open(site + "/payment.html?frames=one:provider:sandboxed")
            time.sleep(1)
            b.popup()
            state = b.popup_state(lambda state: CARD in state.get("logins", []))
            b.shot_popup("popup-cards")
            check("the popup lists the cards when a frame Tessera cannot fill asks for one", state["logins"][0] == CARD and state["section"].startswith(english("yourCards")), state)
            b.press(CTRL, "c")
            toast = wait("the copy", lambda: b.popup_run("return page.getElementById('toast').textContent || null;"))
            check("and copies the card number", toast.startswith(english("copiedCardNumber")), toast)
            b.close_popup()
            b.open(site + "/login.html")
            b.popup()
            state = b.popup_state(lambda state: "logins" in state)
            check("a page without a payment form lists no cards", CARD not in state["logins"], state)
            b.type("visa")
            state = b.popup_state(lambda state: CARD in state.get("logins", []))
            check("a search finds the card on any page", CARD in state["logins"], state)
            b.close_popup()

        def billing():
            created.append(create(desk, "card", [("title", "Billing Visa"), ("card.holder", "Alex Doe"), ("card.number", "5555 5555 5555 4444"), ("card.expiry", "09/30"),
                                                 ("card.cvv", "321"), ("card.billing.name", "Alex Billing"), ("card.billing.email", "alex@example.com"),
                                                 ("card.billing.line1", "Unter den Linden 1"), ("card.billing.city", "Berlin"), ("card.billing.postal", "10117"),
                                                 ("card.billing.country", "Germany")]))
            b.open(site + "/billing.html")
            b.click("document.getElementById('number')")
            menu = b.open_menu()
            view = wait("the card list", lambda: (lambda view: view if view and view["rows"] else None)(b.menu_view()))
            b.click_at(menu["left"] + 60, menu["top"] + 40 + 23 + view["rows"].index("Billing Visa") * 46)
            ids = ["number", "expiry", "cvc", "bill-name", "bill-email", "bill-street", "bill-city", "bill-zip", "bill-country", "ship-name", "ship-street", "ship-city", "ship-zip"]
            found = wait("the billing fill", lambda: (lambda found: found if found["number"] else None)(
                b.values(f"return Object.fromEntries({json.dumps(ids)}.map((id) => [id, document.getElementById(id).value]));")))
            check("the card fills its number, expiry and code next to a billing address", [found[name] for name in ("number", "expiry", "cvc")] == ["5555555555554444", "09/30", "321"], found)
            check("the billing address comes from the card's saved address",
                  [found[name] for name in ("bill-name", "bill-email", "bill-street", "bill-city", "bill-zip", "bill-country")]
                  == ["Alex Billing", "alex@example.com", "Unter den Linden 1", "Berlin", "10117", "DE"], found)
            check("the delivery address under its own heading stays empty", not any(found[name] for name in ("ship-name", "ship-street", "ship-city", "ship-zip")), found)

        def rebuilt_checkout():
            created.append(create(desk, "card", [("title", "Yerevan Visa"), ("card.holder", "A PETROSYAN"), ("card.number", "4000 0566 5566 5556"), ("card.expiry", "11/30"),
                                                 ("card.cvv", "456"), ("card.billing.name", "Anna Petrosyan"), ("card.billing.phone", "+374 91 482 827"),
                                                 ("card.billing.city", "Yerevan"), ("card.billing.country", "Armenia")]))
            ids = ["number", "expiry", "cvc", "country", "first", "last", "phone", "city"]
            read = f"return Object.assign(Object.fromEntries({json.dumps(ids)}.map((id) => [id, document.getElementById(id).value])), {{rebuilt: document.body.dataset.rebuilt}});"
            for delay, what in ((0, "right away"), (800, "a moment later")):
                b.open(site + f"/rerender.html?delay={delay}")
                b.click("document.getElementById('number')")
                menu = b.open_menu()
                view = wait("the card list", lambda: (lambda view: view if view and view["rows"] else None)(b.menu_view()))
                b.click_at(menu["left"] + 60, menu["top"] + 40 + 23 + view["rows"].index("Yerevan Visa") * 46)
                found = wait("the whole form after the rebuild", lambda: (lambda found: found if found["rebuilt"] == "1" and found["number"] and found["city"] else None)(b.values(read)), 10)
                check(f"a form rebuilt {what} by the country change ends up fully filled",
                      [found[name] for name in ("number", "expiry", "cvc", "country", "city")] == ["4000056655665556", "11/30", "456", "AM", "Yerevan"], found)
                check(f"first and last name are filled from the saved name ({what})", (found["first"], found["last"]) == ("Anna", "Petrosyan"), found)
                check(f"the phone keeps one dialling code ({what})", found["phone"].replace(" ", "") == "+37491482827", found)

        def masked_checkout():
            created.append(create(desk, "card", [("title", "Masked Visa"), ("card.holder", "A PETROSYAN"), ("card.number", "4000 0566 5566 5556"), ("card.expiry", "11/30"),
                                                 ("card.cvv", "456"), ("card.billing.phone", "+374 91 482 827"), ("card.billing.country", "Armenia")]))
            for query, what in (("", "an intl-tel-input style mask"), ("?bare=1", "a mask without any marker")):
                b.open(site + f"/masked.html{query}")
                b.click("document.getElementById('number')")
                menu = b.open_menu()
                view = wait("the card list", lambda: (lambda view: view if view and view["rows"] else None)(b.menu_view()))
                b.click_at(menu["left"] + 60, menu["top"] + 40 + 23 + view["rows"].index("Masked Visa") * 46)
                found = wait("the masked fill", lambda: (lambda found: found if found[0] else None)(b.values("return ['number', 'phone'].map((id) => document.getElementById(id).value);")))
                check(f"{what}: the page's own +374 stays once", found[1] == "+374 91482827", found)

        def keyboard():
            accounts = {TITLE: USERNAME, SECOND: SECOND_USERNAME}
            b.open(site + "/login.html")
            b.click("document.getElementById('username')")
            b.auto_menu()
            time.sleep(1.0)
            view = b.menu_view()
            check("nothing is highlighted before the first arrow", view and view["active"] is None, view)
            b.keys(DOWN)
            first = wait("the first highlight", lambda: (lambda view: view if view and view["active"] else None)(b.menu_view()))
            check("Down in the field highlights the first item", first["active"] == first["rows"][0], first)
            b.keys(DOWN)
            second = wait("the second highlight", lambda: (lambda view: view if view and view["active"] == view["rows"][1] else None)(b.menu_view()))
            b.keys(UP)
            back = wait("the highlight back up", lambda: (lambda view: view if view and view["active"] == view["rows"][0] else None)(b.menu_view()))
            check("Down and Up move the highlight", second["active"] == second["rows"][1] and back["active"] == back["rows"][0], (second, back))
            check("the caret stays in the page field", b.values("return document.activeElement.id;") == "username")
            b.keys(ENTER)
            filled = wait("the keyboard fill", lambda: b.values("return document.getElementById('username').value || null;"))
            check("Enter fills the highlighted login", filled == accounts[back["rows"][0]], (filled, back))
            rest = b.values("const field = document.activeElement; return {id: field.id, caret: field.selectionStart, length: field.value.length};")
            check("after the fill the caret waits at the end of the password", rest["id"] == "password" and rest["caret"] == rest["length"] > 0, rest)
            check("the menu does not come back after the fill", b.no_menu())
            b.open(site + "/login.html")
            b.click("document.getElementById('username')")
            b.auto_menu()
            time.sleep(1.0)
            b.type_page("sec")
            narrowed = wait("the filtered list", lambda: (lambda view: view if view and view["rows"] == [SECOND] else None)(b.menu_view()))
            check("typing in the field filters the menu", narrowed["rows"] == [SECOND], narrowed)
            b.type_page("zz")
            check("a filter with no match closes the menu", wait("the menu to close", lambda: b.inline()["menu"] is None))
            check("typing never loses a key", b.values("return document.getElementById('username').value;") == "seczz")
            b.open(site + "/login.html")
            b.click("document.getElementById('username')")
            b.auto_menu()
            time.sleep(1.0)
            b.keys(ESCAPE)
            wait("the menu to close", lambda: b.inline()["menu"] is None)
            check("Escape keeps the caret in the field", b.values("return document.activeElement.id;") == "username")
            b.keys("a")
            check("typing after Escape goes into the field and opens nothing", b.values("return document.getElementById('username').value;") == "a" and b.no_menu())

        def modal_and_late():
            b.open(site + "/modal.html")
            b.click("document.getElementById('open')")
            menu = b.auto_menu()
            time.sleep(1.0)
            menu = b.inline()["menu"]
            field = b.values("const r = document.getElementById('login').getBoundingClientRect(); return {left: r.left, bottom: r.bottom, focused: document.activeElement.id};")
            check("a modal that focuses its field after the click opens the menu once", field["focused"] == "login", field)
            check("the menu follows the field while the modal slides in", menu and 0 <= menu["top"] - field["bottom"] <= 12 and abs(menu["left"] - field["left"]) <= 2, (menu, field))
            b.keys(DOWN)
            wait("the first highlight", lambda: (lambda view: view if view and view["active"] else None)(b.menu_view()))
            b.keys(ENTER)
            filled = wait("the modal fill", lambda: b.values("return document.getElementById('login').value || null;"))
            state = b.values("return {arrows: document.body.dataset.siteArrows || '0', submitted: document.body.dataset.submitted || ''};")
            check("arrows and Enter go to the menu, not to the site's own key handler", filled in (USERNAME, SECOND_USERNAME) and state == {"arrows": "0", "submitted": ""}, (filled, state))
            b.open(site + "/late.html")
            wait("the late field", lambda: b.values("return document.getElementById('username') ? true : null;"))
            b.click("document.getElementById('username')")
            b.auto_menu()
            check("a field rendered late opens the menu on the first click", True)

        def dial_beside():
            b.open(site + "/dialbeside.html")
            b.click("document.getElementById('number')")
            menu = b.open_menu()
            view = wait("the card list", lambda: (lambda view: view if view and view["rows"] else None)(b.menu_view()))
            b.click_at(menu["left"] + 60, menu["top"] + 40 + 23 + view["rows"].index("Yerevan Visa") * 46)
            found = wait("the phone fill", lambda: (lambda found: found if found["phone"] else None)(b.values("return {phone: document.getElementById('phone').value, masked: document.getElementById('masked').value};")))
            check("a dialling code shown in a picker beside the field is left out of the number", found["phone"] == "91 482 827", found)
            check("a phone field whose mask starts with another country's code gets the whole number", found["masked"] == "+374 91 482 827", found)

        def phone_sign_in():
            created.append(create(desk, "login", [("title", "Phone account"), ("username", "+7 900 000-00-01"), ("password", "e2e-Phone-3"), ("urls", site + "/phone.html")]))
            b.open(site + "/phone.html")
            b.click("document.getElementById('phone')")
            b.auto_menu()
            check("a lone phone field on a sign-in page offers the saved phone login", True)
            time.sleep(1.0)
            rows = wait("the rows", lambda: (lambda view: view if view and view["rows"] else None)(b.menu_view()))["rows"]
            for _ in range(rows.index("Phone account") + 1):
                b.keys(DOWN)
            wait("the phone login highlighted", lambda: (lambda view: view if view and view["active"] == "Phone account" else None)(b.menu_view()))
            b.keys(ENTER)
            filled = wait("the phone fill", lambda: (lambda value: value if len(value) > 3 else None)(b.values("return document.getElementById('phone').value;")))
            check("the phone field keeps one +7", filled.replace(" ", "").replace("-", "") == "+79000000001", filled)
            b.open(site + "/phone.html")
            b.click("document.getElementById('phone')")
            menu = b.open_menu()
            rows = wait("the rows", lambda: (lambda view: view if view and view["rows"] else None)(b.menu_view()))["rows"]
            check("logins with a phone number come first in a phone field", rows[0] == "Phone account", rows)
            b.click_at(menu["left"] + 60, menu["top"] + 40 + 23 + rows.index(TITLE) * 46)
            view = wait("the reason", lambda: (lambda view: view if view and view["state"] == "needs_phone" else None)(b.menu_view()))
            b.shot_page("inline-needs-phone")
            check("an e-mail login picked for a phone field says it has no phone number", view["state"] == "needs_phone", view)

        def keyboard_open():
            b.open(site + "/login.html")
            b.click("document.getElementById('username')")
            b.auto_menu()
            b.keys(ESCAPE)
            wait("the menu to close", lambda: b.inline()["menu"] is None)
            b.keys(DOWN)
            view = wait("the first highlight", lambda: (lambda view: view if view and view["active"] else None)(b.menu_view()))
            check("Down on a field whose menu was closed opens it with the first login highlighted", view["active"] == view["rows"][0], view)
            b.keys(ESCAPE)
            wait("the menu to close", lambda: b.inline()["menu"] is None)
            b.keys(UP)
            view = wait("the last highlight", lambda: (lambda view: view if view and view["active"] else None)(b.menu_view()))
            check("Up opens it with the last login highlighted", view["active"] == view["rows"][-1], view)
            b.keys(ESCAPE)
            wait("the menu to close", lambda: b.inline()["menu"] is None)
            b.keys(TAB)
            b.auto_menu()
            check("Tab into the next field opens its menu", b.values("return document.activeElement.id;") == "password")
            b.keys(SHIFT, TAB)
            b.auto_menu()
            check("Shift+Tab back into a field whose menu was dismissed opens it again", b.values("return document.activeElement.id;") == "username")
            b.open(site + "/autofocus.html")
            b.auto_menu()
            check("a field the page focuses on load opens its menu without a click", b.values("return document.activeElement.id;") == "username")
            b.open(site + "/late.html?focus")
            b.auto_menu()
            check("a form that appears later and focuses its own field opens the menu without a click", b.values("return document.activeElement.id;") == "username")
            b.keys(ESCAPE)
            wait("the menu to close", lambda: b.inline()["menu"] is None)
            b.values("document.getElementById('password').focus(); return true;")
            b.auto_menu()
            b.keys(ESCAPE)
            wait("the menu to close", lambda: b.inline()["menu"] is None)
            b.values("document.getElementById('username').focus(); return true;")
            check("a menu the user closed stays closed when the page moves the focus back", b.no_menu())

        def fresh_data():
            b.open(other + "/code.html")
            b.click("document.getElementById('code')")
            check("a code field with no saved code shows no menu", b.no_menu())
            fresh = create(desk, "login", [("title", "Fresh codes"), ("username", "fresh@example.com"), ("password", "e2e-Fresh-4"), ("urls", other),
                                           ("totp", "otpauth://totp/Fresh?secret=JBSWY3DPEHPK3PXP")])
            created.append(fresh)
            b.click("document.querySelector('h1')")
            b.click("document.getElementById('code')")
            code = wait("the fresh code", lambda: b.values("return document.getElementById('code').value || null;"), 10)
            check("a code added in the app while the page is open reaches the field, the site's only one is filled by itself", len(code) == 6 and code.isdigit(), code)

        def code_after_login():
            def sign_in(step, title):
                b.open(site + f"/twostep.html?step={step}")
                b.click("document.getElementById('username')")
                menu = b.open_menu()
                rows = wait("the login rows", lambda: (lambda view: view if view and view["rows"] else None)(b.menu_view()))["rows"]
                b.click_at(menu["left"] + 60, menu["top"] + 40 + 23 + rows.index(title) * 46)
                wait("the login fill", lambda: b.values("return document.getElementById('password').value || null;"))

            code_of = lambda: b.values("const field = document.getElementById('code'); return field ? field.value : null;")
            sign_in("code", SECOND)
            b.click("document.getElementById('next')")
            code = wait("the code by itself", lambda: code_of() or None, 10)
            check("the code of the login just used is filled by itself on the next step", len(code) == 6 and code.isdigit(), code)
            notice = wait("the notice", lambda: b.inline()["notice"])
            b.shot_page("inline-code-filled")
            m.context("content")
            colours = m.call("WebDriver:ExecuteScript", script="const notice = document.querySelector('tessera-inline').openOrClosedShadowRoot.querySelector('.notice');"
                             "return [getComputedStyle(notice).color, getComputedStyle(notice.querySelector('strong')).color];", args=[], sandbox="system")["value"]
            check("the notice's title has the notice's own text colour", colours[0] == colours[1], colours)
            check("a calm notice names the login whose code was filled", english("codeFilled").replace("$TITLE$", SECOND) in notice["text"] and SECOND_USERNAME in notice["text"], notice)
            check("no menu covers the filled code", b.inline()["menu"] is None)
            undo = notice["buttons"][english("undoFill")]
            b.click_at(undo["x"], undo["y"])
            check("Undo takes the code back out", wait("the code to go", lambda: code_of() == "" or None) and b.inline()["notice"] is None)
            sign_in("boxes", SECOND)
            b.click("document.getElementById('next')")
            digits = wait("the digit boxes", lambda: (lambda found: found if all(found) else None)(b.values("return [0, 1, 2, 3, 4, 5].map((index) => document.getElementById('d' + index).value);")), 10)
            check("split digit boxes get one digit each", all(len(digit) == 1 and digit.isdigit() for digit in digits), digits)
            sign_in("code", TITLE)
            b.click("document.getElementById('next')")
            time.sleep(3)
            check("a login without a code fills nothing by itself", code_of() == "")
            alpha = create(desk, "login", [("title", "Alpha codes"), ("username", "alpha@example.com"), ("password", "e2e-Alpha-5"), ("urls", site),
                                           ("totp", "otpauth://totp/Alpha?secret=JBSWY3DPEHPK3PXP")])
            created.append(alpha)
            sign_in("code", SECOND)
            b.click("document.getElementById('next')")
            b.type_page("4")
            time.sleep(3)
            check("a code field the user started typing in is left alone", code_of() == "4", code_of())
            b.values("document.getElementById('code').value = ''; return true;")
            b.click("document.querySelector('h1')")
            b.click("document.getElementById('code')")
            rows = wait("the code rows", lambda: (lambda view: view if view and len(view["rows"]) == 2 else None)(b.menu_view()))["rows"]
            check("the menu puts the code of the login just used first", rows[0] == SECOND, rows)
            sign_in("code", SECOND)
            b.open(plain + "/code.html")
            time.sleep(3)
            check("no code is filled by itself on another site", code_of() == "")
            single = create(desk, "login", [("title", "Single codes"), ("username", "single@example.com"), ("password", "e2e-Single-6"), ("urls", plain),
                                            ("totp", "otpauth://totp/Single?secret=JBSWY3DPEHPK3PXP")])
            created.append(single)
            b.open(plain + "/code.html")
            code = wait("the only code of the site", lambda: code_of() or None, 10)
            check("the code of a site's only login with one is filled by itself", len(code) == 6 and code.isdigit(), code)
            check("the notice stands alone, without a menu over the filled code", b.no_menu())
            check("its notice names that login", english("codeFilled").replace("$TITLE$", "Single codes") in wait("the notice", lambda: b.inline()["notice"])["text"])
            created.append(create(desk, "login", [("title", "Second codes"), ("username", "two@example.com"), ("password", "e2e-Two-7"), ("urls", plain),
                                                  ("totp", "otpauth://totp/Two?secret=JBSWY3DPEHPK3PXP")]))
            b.open(plain + "/code.html")
            time.sleep(3)
            check("two logins with a code and none chosen fill nothing by themselves", code_of() == "")
            b.click("document.getElementById('code')")
            rows = wait("both codes", lambda: (lambda view: view if view and len(view["rows"]) == 2 else None)(b.menu_view()))["rows"]
            check("the menu lists both instead", sorted(rows) == ["Second codes", "Single codes"], rows)

        def saving():
            fresh = f"http://127.0.0.3:{arguments.port}"
            entries = lambda: [entry for entry in desk.call({"op": "list"}) if any(url.startswith(fresh) for url in entry["urls"])]
            entry_of = lambda name: next((entry for entry in entries() if entry["username"] == name), None)
            password_of = lambda entry: desk.call({"op": "reveal", "id": entry["id"], "field": "password"})["value"]
            for stale in entries():
                desk.call({"op": "trash", "id": stale["id"]})
                desk.call({"op": "purge", "id": stale["id"]})
            notice_of = lambda title: wait(f"the notice {title}", lambda: (lambda notice: notice if notice and title in notice["text"] else None)((b.inline() or {}).get("notice")), 10)

            def press(notice, label):
                button = notice["buttons"][label]
                b.click_at(button["x"], button["y"])

            def type_into(field, text):
                b.click(f"document.getElementById('{field}')")
                b.keys(ESCAPE)
                b.type_page(text)

            def sign_in(name, password):
                b.open(fresh + "/account.html")
                type_into("username", name)
                type_into("password", password)
                b.click("document.getElementById('submit')")
                wait("the next page", lambda: b.values("return document.title === 'Welcome' || null;"))

            b.open(fresh + "/register.html")
            type_into("username", "typed@example.com")
            type_into("new", "Typed-Secret-77")
            type_into("confirm", "Typed-Secret-77")
            check("nothing is saved before the sign-up is sent", entry_of("typed@example.com") is None)
            b.click("document.getElementById('submit')")
            notice = notice_of(english("savedTitle"))
            b.shot_page("save-signed-up")
            typed = entry_of("typed@example.com")
            check("a sign-up the user typed is saved once it is sent", typed and password_of(typed) == "Typed-Secret-77", typed)
            press(notice, english("undoFill"))
            wait("the save to be taken back", lambda: entry_of("typed@example.com") is None or None)
            check("Undo takes the new login back out", entry_of("typed@example.com") is None)
            desk.call({"op": "purge", "id": typed["id"]})

            b.open(fresh + "/register.html")
            type_into("username", "made@example.com")
            b.click("document.getElementById('new')")
            menu = b.auto_menu()
            view = wait("the strong password row", lambda: (lambda view: view if view and view["rows"] else None)(b.menu_view()))
            b.shot_page("save-strong-password")
            check("a new-password field offers a strong password", view["rows"] == [english("strongPassword")], view)
            time.sleep(1.0)
            b.click_at(menu["left"] + 60, menu["top"] + 40 + 23)
            filled = wait("the strong password", lambda: (lambda found: found if found[0] else None)(b.values("return [document.getElementById('new').value, document.getElementById('confirm').value];")))
            check("both new-password fields get the same strong password", filled[0] == filled[1] and len(filled[0]) >= 16, filled)
            notice_of(english("savedTitle"))
            made = entry_of("made@example.com")
            check("a generated password is saved at once, before the form is sent", made and password_of(made) == filled[0], made)
            created.append(made["id"])
            b.click("document.getElementById('submit')")
            wait("the next page", lambda: b.values("return document.title === 'Welcome' || null;"))
            time.sleep(2)
            check("sending the sign-up afterwards keeps one login", [entry["username"] for entry in entries()].count("made@example.com") == 1)

            sign_in("walk@example.com", "Walk-Secret-1")
            notice = notice_of(english("saveAsk"))
            b.shot_page("save-ask")
            check("a sign-in with a login Tessera does not know only asks", entry_of("walk@example.com") is None and "walk@example.com" in notice["text"], notice)
            press(notice, english("saveLogin"))
            notice_of(english("savedTitle"))
            walk = entry_of("walk@example.com")
            check("Save stores the login", walk and password_of(walk) == "Walk-Secret-1", walk)
            created.append(walk["id"])

            sign_in("walk@example.com", "Other-Secret-2")
            asked = english("updateAsk").replace("$USER$", "walk@example.com").replace("$SITE$", fresh.split("//")[1])
            notice = notice_of(asked)
            b.shot_page("save-update-ask")
            check("a different password on sign-in never changes the login by itself", password_of(walk) == "Walk-Secret-1")
            press(notice, english("notNow"))
            time.sleep(1)
            check("Not now keeps the stored password", password_of(walk) == "Walk-Secret-1")
            sign_in("walk@example.com", "Other-Secret-2")
            press(notice_of(asked), english("updatePassword"))
            notice_of(english("updatedTitle"))
            check("Update replaces the password and keeps the old one in History", password_of(walk) == "Other-Secret-2" and desk.call({"op": "item", "id": walk["id"]})["history"] > 0)
            sign_in("walk@example.com", "Other-Secret-2")
            time.sleep(2.5)
            check("the same login and password ask nothing", not (b.inline()["notice"] or {}).get("ask"))

            b.open(fresh + "/change.html")
            type_into("current", "Other-Secret-2")
            type_into("new", "Changed-Secret-3")
            type_into("confirm", "Changed-Secret-3")
            b.click("document.getElementById('submit')")
            notice = notice_of(english("updateAsk").replace("$USER$", "walk@example.com").replace("$SITE$", fresh.split("//")[1]))
            check("a password change form asks before it updates", password_of(walk) == "Other-Secret-2")
            press(notice, english("updatePassword"))
            notice_of(english("updatedTitle"))
            check("the changed password is stored after Update", password_of(walk) == "Changed-Secret-3")
            b.open(fresh + "/change.html")
            type_into("current", "Changed-Secret-3")
            b.click("document.getElementById('new')")
            menu = b.auto_menu()
            wait("the strong password row", lambda: (lambda view: view if view and view["rows"] else None)(b.menu_view()))
            time.sleep(1.0)
            b.click_at(menu["left"] + 60, menu["top"] + 40 + 23)
            notice = notice_of(english("updateAsk").replace("$USER$", "walk@example.com").replace("$SITE$", fresh.split("//")[1]))
            made = b.values("return document.getElementById('new').value;")
            check("a strong password made in a change form asks to update the login at once", password_of(walk) == "Changed-Secret-3" and len(made) >= 16, made)
            press(notice, english("updatePassword"))
            notice_of(english("updatedTitle"))
            check("Update stores the strong password", password_of(walk) == made)

            desk.call({"op": "lock"})
            sign_in("later@example.com", "Later-Secret-6")
            notice_of(english("lockedSaveTitle"))
            b.shot_page("save-locked")
            desk.call({"op": "unlock", "password": arguments.password})
            check("a form sent while Tessera is locked saves nothing by itself", entry_of("later@example.com") is None)
            press(notice_of(english("saveAsk")), english("saveLogin"))
            notice_of(english("savedTitle"))
            later = entry_of("later@example.com")
            check("after unlocking it offers to save the login that was sent", later and password_of(later) == "Later-Secret-6", later)
            if later:
                created.append(later["id"])
            sign_in("never@example.com", "Never-Secret-4")
            press(notice_of(english("saveAsk")), english("neverSite"))
            sign_in("someone@example.com", "Never-Secret-5")
            time.sleep(2.5)
            check("Never for this site stops asking there", not (b.inline()["notice"] or {}).get("ask") and entry_of("someone@example.com") is None)
            b.open(fresh + "/account.html")
            b.popup()
            shown = wait("the never row", lambda: b.popup_run("const row = page.getElementById('never'); return row && !row.hidden ? row.textContent : null;"))
            b.shot_popup("popup-never")
            check("the popup says Tessera does not offer to save on this site", english("neverHere") in shown, shown)
            b.popup_run("page.getElementById('offer').focus(); return true;")
            b.press(ENTER)
            check("Offer again takes the site back", wait("the row to go", lambda: b.popup_run("return page.getElementById('never').hidden || null;")))
            b.close_popup()
            sign_in("someone@example.com", "Never-Secret-5")
            check("after Offer again a new login is asked about again", notice_of(english("saveAsk")) is not None)

        def popup_editing():
            target = create(desk, "login", [("title", "Edit me"), ("username", "edit@example.com"), ("password", "e2e-Edit-1"), ("urls", site + "/login")])
            created.append(target)
            b.open(site + "/login.html")
            b.popup()
            b.popup_state(lambda state: "logins" in state)
            b.type("Edit me")
            b.popup_state(lambda state: state.get("logins") == ["Edit me"])
            b.press(CTRL, "e")
            shown = wait("the editor", lambda: b.popup_run("const form = page.getElementById('editor'); return form.hidden ? null : ['edit-title', 'edit-username', 'edit-password', 'edit-website'].map((id) => page.getElementById(id).value);"))
            b.shot_popup("popup-edit")
            check("Ctrl+E opens the login with its current values", shown == ["Edit me", "edit@example.com", "e2e-Edit-1", site + "/login"], shown)
            b.press(CTRL, "a")
            b.type("Edited title")
            b.popup_run("page.getElementById('edit-generate').focus(); return true;")
            b.press(ENTER)
            made = wait("the strong password", lambda: (lambda value: value if value != "e2e-Edit-1" else None)(b.popup_run("return page.getElementById('edit-password').value;")))
            b.popup_run("page.getElementById('edit-title').focus(); return true;")
            b.press(ENTER)
            toast = wait("the outcome", lambda: b.popup_run("return page.getElementById('editor').hidden && page.getElementById('toast').textContent || null;"))
            b.shot_popup("popup-edited")
            item = desk.call({"op": "item", "id": target})
            title = next(entry["title"] for entry in desk.call({"op": "list"}) if entry["id"] == target)
            stored = desk.call({"op": "reveal", "id": target, "field": "password"})["value"]
            check("Save stores the new title and the strong password", title == "Edited title" and stored == made and len(made) >= 16, (title, stored))
            check("the old values stay in History", item["history"] > 0, item["history"])
            names = ", ".join(english(name) for name in ("fieldTitle", "fieldPassword"))
            check("the outcome says exactly what changed", toast == english("editSaved").replace("$TITLE$", "Edited title").replace("$FIELDS$", names), toast)
            b.popup_state(lambda state: "logins" in state)
            b.type("Edited title")
            b.popup_state(lambda state: state.get("logins") == ["Edited title"])
            b.press(CTRL, "e")
            wait("the editor again", lambda: b.popup_run("return page.getElementById('editor').hidden ? null : true;"))
            b.press(ENTER)
            toast = wait("the outcome", lambda: b.popup_run("return page.getElementById('editor').hidden && page.getElementById('toast').textContent || null;"))
            check("saving without changes says nothing was saved", toast == english("editNothing"), toast)
            b.popup_state(lambda state: "logins" in state)
            b.type("Edited title")
            b.popup_state(lambda state: state.get("logins") == ["Edited title"])
            b.press(CTRL, "e")
            wait("the editor", lambda: b.popup_run("return page.getElementById('editor').hidden ? null : true;"))
            desk.call({"op": "update", "id": target, "fields": [{"name": "password", "value": "phone-Secret-9", "protected": True}], "revision": None})
            b.press(CTRL, "a")
            b.type("Title only")
            b.press(ENTER)
            wait("the outcome", lambda: b.popup_run("return page.getElementById('editor').hidden && page.getElementById('toast').textContent || null;"))
            stored = desk.call({"op": "reveal", "id": target, "field": "password"})["value"]
            check("a title edit keeps a password changed on another device meanwhile", stored == "phone-Secret-9", stored)
            b.popup_state(lambda state: "logins" in state)
            b.type("Title only")
            b.popup_state(lambda state: state.get("logins") == ["Title only"])
            b.press(CTRL, "e")
            wait("the editor", lambda: b.popup_run("return page.getElementById('editor').hidden ? null : true;"))
            desk.call({"op": "update", "id": target, "fields": [{"name": "password", "value": "phone-Secret-10", "protected": True}], "revision": None})
            b.popup_run("const field = page.getElementById('edit-password'); field.focus(); field.select(); return true;")
            b.type("typed-Secret-11")
            b.press(ENTER)
            shown = wait("the conflict", lambda: b.popup_run("const area = page.getElementById('edit-problem'); return area.hidden ? null : area.textContent;"))
            b.shot_popup("popup-edit-conflict")
            check("a password changed on both sides is not overwritten and says so", english("editChangedMeanwhile") in shown and desk.call({"op": "reveal", "id": target, "field": "password"})["value"] == "phone-Secret-10", shown)
            b.popup_run("page.getElementById('edit-reload').focus(); return true;")
            b.press(ENTER)
            kept = wait("the reload", lambda: b.popup_run("return page.getElementById('edit-problem').hidden ? page.getElementById('edit-password').value : null;"))
            check("loading the new values keeps what the user typed", kept == "typed-Secret-11", kept)
            desk.call({"op": "lock"})
            b.popup_run("page.getElementById('edit-title').focus(); return true;")
            b.press(ENTER)
            shown = wait("the locked line", lambda: b.popup_run("const area = page.getElementById('edit-problem'); return area.hidden ? null : area.textContent;"))
            kept = b.popup_run("return page.getElementById('edit-password').value;")
            check("an edit saved while locked says so and keeps what was typed", english("lockedTitle") in shown and kept == "typed-Secret-11", (shown, kept))
            desk.call({"op": "unlock", "password": arguments.password})
            wait("the line to go", lambda: b.popup_run("return page.getElementById('edit-problem').hidden || null;"))
            b.press(ENTER)
            wait("the outcome", lambda: b.popup_run("return page.getElementById('editor').hidden && page.getElementById('toast').textContent || null;"))
            check("after loading the new values the edit is saved", desk.call({"op": "reveal", "id": target, "field": "password"})["value"] == "typed-Secret-11")
            b.close_popup()

        guarded("pairing", pairing)
        guarded("locked", locked)
        if arguments.only_shots:
            guarded("popup", popup_fill)
            guarded("popup search", popup_search_and_copy)
            guarded("inline login", inline_login)
            guarded("multi-step", multi_step_reload)
            guarded("cards", cards)
            guarded("billing address", billing)
            guarded("menu error state", menu_error_state)
        else:
            for name, run in [("popup", popup_fill), ("popup search", popup_search_and_copy), ("popup states", popup_states),
                              ("inline login", inline_login), ("menu on focus", inline_focus), ("page dialog", inline_dialog), ("inline negative", inline_negative), ("clickjacking", inline_clickjacking),
                              ("multi-step", multi_step_reload), ("single page", multi_step_spa), ("shadow and frames", shadow_and_frames),
                              ("one-time code", one_time_code), ("cards", cards), ("popup cards", popup_cards), ("lock while open", lock_while_open),
                              ("fast Enter in search", search_enter_race), ("code-less login", code_less_login), ("fast and double", fast_and_double),
                              ("menu error state", menu_error_state), ("form-less page", formless), ("insecure card", insecure_card), ("billing address", billing), ("rebuilt checkout", rebuilt_checkout), ("keyboard", keyboard), ("modal and late field", modal_and_late), ("dialling code beside", dial_beside), ("phone sign-in", phone_sign_in), ("masked phone", masked_checkout),
                              ("keyboard opening", keyboard_open), ("fresh data", fresh_data), ("code after login", code_after_login), ("saving", saving), ("popup editing", popup_editing)]:
                if not arguments.only or name in arguments.only:
                    guarded(name, run)
    finally:
        try:
            m.call("Marionette:Quit", flags=["eForceQuit"])
        except Exception:
            firefox.terminate()
        firefox.wait(timeout=30)
        profile.cleanup()
        for path in written:
            path.unlink()
        desk.call({"op": "unlock", "password": arguments.password})
        for entry in created:
            desk.call({"op": "trash", "id": entry})
            desk.call({"op": "purge", "id": entry})
        desk.close()
        for server in servers:
            server.shutdown()

    failed = [name for name, passed in checks if not passed]
    print(f"{len(checks) - len(failed)} of {len(checks)} checks passed")
    raise SystemExit(1 if failed else 0)


if __name__ == "__main__":
    main()
