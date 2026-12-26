#!/usr/bin/env python3
import argparse
import base64
import functools
import http.server
import json
import os
import pathlib
import socket
import struct
import subprocess
import tempfile
import threading
import time
import urllib.request

from e2e import Daemon, Marionette, Quiet, add_extension, firefox_profile, install_manifests, wait

CHROMIUM_ID = "fmjicmdijbdlkanalofapibkigndflbh"
FIRST = "tessera.check@example.com"
SECOND = "second.check@example.com"
KEYS = {
    "ArrowDown": ("\ue015", 40),
    "ArrowUp": ("\ue013", 38),
    "Enter": ("\ue007", 13),
    "Escape": ("\ue00c", 27),
    "Tab": ("\ue004", 9),
}
GUARD = (
    "if (!window.tesseraGuard) { window.tesseraGuard = true; window.tesseraLeaks = 0;"
    " addEventListener('keydown', (event) => { if (event.key === 'Enter' && !event.defaultPrevented) { event.preventDefault(); event.stopImmediatePropagation(); window.tesseraLeaks += 1; } }, true);"
    " addEventListener('submit', (event) => { event.preventDefault(); window.tesseraLeaks += 1; }, true); } return true;"
)
LOCAL = "http://127.0.0.1:8771"
FIXTURES = [
    {"name": "fixture-modal", "url": f"{LOCAL}/modal.html", "login": LOCAL, "opener": "document.getElementById('open')", "field": "document.getElementById('login')"},
    {"name": "fixture-late", "url": f"{LOCAL}/late.html", "login": LOCAL, "field": "document.getElementById('username')", "search": "document.getElementById('search')", "search_url": f"{LOCAL}/plain.html"},
    {"name": "fixture-phone", "url": f"{LOCAL}/phone.html", "login": LOCAL, "field": "document.getElementById('phone')", "accounts": ("+7 900 000-00-01", "+7 900 000-00-02"), "probe": "02"},
]
SITES = [
    {
        "name": "avito.ru",
        "url": "https://www.avito.ru/",
        "login": "https://www.avito.ru",
        "opener": "[...document.querySelectorAll('a, button')].find((node) => /^(Вход и регистрация|Войти)$/.test(node.textContent.trim()))",
        "field": "document.querySelector('input[name=login]')",
        "search": "document.querySelector('input[data-marker=\"search-form/suggest\"], input[type=search]')",
    },
    {
        "name": "accounts.google.com",
        "url": "https://accounts.google.com/signin",
        "login": "https://accounts.google.com",
        "field": "document.getElementById('identifierId')",
    },
    {
        "name": "login.live.com",
        "url": "https://login.live.com/",
        "login": "https://login.live.com",
        "field": "document.querySelector('input[name=loginfmt], input[type=email]')",
    },
    {
        "name": "github.com",
        "url": "https://github.com/login",
        "login": "https://github.com",
        "field": "document.getElementById('login_field')",
    },
    {
        "name": "passport.yandex.ru",
        "url": "https://passport.yandex.ru/auth",
        "login": "https://passport.yandex.ru",
        "field": "document.querySelector('input[name=login], input[type=tel], input[name=phone]')",
        "accounts": ("+7 900 000-00-01", "+7 900 000-00-02"),
        "probe": "02",
    },
    {
        "name": "reddit.com",
        "url": "https://www.reddit.com/login/",
        "login": "https://www.reddit.com",
        "field": "document.querySelector('faceplate-text-input#login-username')?.shadowRoot?.querySelector('input') ?? document.querySelector('input[name=username]')",
    },
    {
        "name": "x.com",
        "url": "https://x.com/i/flow/login",
        "login": "https://x.com",
        "field": "document.querySelector('input[name=text], input[autocomplete~=username]')",
    },
    {"name": "facebook.com", "url": "https://www.facebook.com/login/", "login": "https://www.facebook.com", "field": "document.querySelector('input[name=email]')"},
    {"name": "instagram.com", "url": "https://www.instagram.com/accounts/login/", "login": "https://www.instagram.com", "field": "document.querySelector('input[name=username], input[name=email]')"},
    {"name": "linkedin.com", "url": "https://www.linkedin.com/login", "login": "https://www.linkedin.com", "field": "[...document.querySelectorAll('input[type=email], input[name=session_key]')].find((input) => input.getBoundingClientRect().width > 0)"},
    {"name": "paypal.com", "url": "https://www.paypal.com/signin", "login": "https://www.paypal.com", "field": "document.getElementById('email')"},
    {"name": "dropbox.com", "url": "https://www.dropbox.com/login", "login": "https://www.dropbox.com", "field": "document.querySelector('input[type=email], input[name=susi_email]')"},
    {"name": "wikipedia.org", "url": "https://en.wikipedia.org/wiki/Special:UserLogin", "login": "https://auth.wikimedia.org", "field": "document.getElementById('wpName1')"},
    {"name": "ebay.com", "url": "https://signin.ebay.com/signin/", "login": "https://signin.ebay.com", "field": "document.getElementById('userid')"},
    {
        "name": "vk.com",
        "url": "https://id.vk.com/auth",
        "login": "https://id.vk.com",
        "field": "document.querySelector('input[name=login], input[type=tel]')",
        "accounts": ("+7 900 000-00-01", "+7 900 000-00-02"),
        "probe": "02",
    },
    {"name": "mail.ru", "url": "https://account.mail.ru/login", "login": "https://id.vk.ru", "field": "document.getElementById('email') ?? document.querySelector('input[name=username]')"},
]


class WebSocket:
    def __init__(self, url):
        host, _, path = url.removeprefix("ws://").partition("/")
        name, _, port = host.partition(":")
        self.sock = socket.create_connection((name, int(port)), timeout=60)
        key = base64.b64encode(os.urandom(16)).decode()
        self.sock.sendall(f"GET /{path} HTTP/1.1\r\nHost: {host}\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Key: {key}\r\nSec-WebSocket-Version: 13\r\n\r\n".encode())
        answer = b""
        while b"\r\n\r\n" not in answer:
            answer += self.sock.recv(4096)
        if not answer.startswith(b"HTTP/1.1 101"):
            raise RuntimeError("the browser refused the DevTools connection: " + answer.split(b"\r\n", 1)[0].decode())
        self.buffer = answer.split(b"\r\n\r\n", 1)[1]

    def send(self, text):
        data = text.encode()
        mask = os.urandom(4)
        header = bytes([0x81])
        if len(data) < 126:
            header += bytes([0x80 | len(data)])
        elif len(data) < 65536:
            header += bytes([0x80 | 126]) + struct.pack(">H", len(data))
        else:
            header += bytes([0x80 | 127]) + struct.pack(">Q", len(data))
        self.sock.sendall(header + mask + bytes(byte ^ mask[index % 4] for index, byte in enumerate(data)))

    def take(self, count):
        while len(self.buffer) < count:
            chunk = self.sock.recv(1 << 20)
            if not chunk:
                raise RuntimeError("the browser closed the DevTools connection")
            self.buffer += chunk
        data, self.buffer = self.buffer[:count], self.buffer[count:]
        return data

    def receive(self):
        message = b""
        while True:
            first, second = self.take(2)
            length = second & 0x7F
            if length == 126:
                length = struct.unpack(">H", self.take(2))[0]
            elif length == 127:
                length = struct.unpack(">Q", self.take(8))[0]
            message += self.take(length)
            if first & 0x80:
                return message.decode()


class Chromium:
    def __init__(self, port):
        self.port = port
        self.counter = 0
        self.socket = None
        self.field = None
        self.events = []

    def attach(self):
        targets = json.loads(urllib.request.urlopen(f"http://127.0.0.1:{self.port}/json").read())
        page = next(target for target in targets if target["type"] == "page" and not target["url"].startswith("chrome-extension://"))
        self.socket = WebSocket(page["webSocketDebuggerUrl"])
        self.call("Page.enable")
        self.call("Page.bringToFront")
        self.call("Runtime.enable")
        self.call("Log.enable")
        self.call("DOM.enable")

    def call(self, method, **params):
        self.counter += 1
        self.socket.send(json.dumps({"id": self.counter, "method": method, "params": params}))
        while True:
            try:
                reply = json.loads(self.socket.receive())
            except TimeoutError:
                raise RuntimeError(f"{method} got no answer") from None
            if reply.get("method") == "Page.javascriptDialogOpening":
                self.socket.send(json.dumps({"id": 0, "method": "Page.handleJavaScriptDialog", "params": {"accept": True}}))
            if reply.get("method") in ("Runtime.exceptionThrown", "Log.entryAdded"):
                self.events.append(json.dumps(reply.get("params"))[:300])
            if reply.get("id") == self.counter:
                if "error" in reply:
                    raise RuntimeError(f"{method}: {reply['error']}")
                return reply.get("result", {})

    def open(self, url):
        self.call("Page.navigate", url=url)
        time.sleep(4)

    def run(self, script):
        result = self.call("Runtime.evaluate", expression=f"(() => {{ {script} }})()", returnByValue=True, awaitPromise=True)
        return result.get("result", {}).get("value")

    def menu(self):
        if self.field:
            shown = self.run(
                f"const f = {self.field}; if (!f) return false; const r = f.getBoundingClientRect();"
                "const below = document.elementFromPoint(r.left + 30, r.bottom + 30); const above = document.elementFromPoint(r.left + 30, r.top - 30);"
                "return [below, above].some((hit) => hit && hit.localName === 'tessera-inline');"
            )
            if not shown:
                return None
        document = self.call("DOM.getDocument", depth=-1, pierce=True)["root"]
        stack = [document]
        while stack:
            node = stack.pop()
            if node.get("localName") == "tessera-inline":
                for root in node.get("shadowRoots", []):
                    for child in root.get("children", []):
                        if child.get("localName") == "iframe":
                            try:
                                quad = self.call("DOM.getBoxModel", nodeId=child["nodeId"])["model"]["border"]
                            except RuntimeError:
                                return None
                            return {"left": quad[0], "top": quad[1], "width": quad[2] - quad[0], "height": quad[5] - quad[1]}
                return None
            stack.extend(node.get("children", []))
            stack.extend(node.get("shadowRoots", []))
        return None

    def click(self, x, y):
        for kind in ("mouseMoved", "mousePressed", "mouseReleased"):
            self.call("Input.dispatchMouseEvent", type=kind, x=x, y=y, button="left", clickCount=1)

    def hover(self, x, y):
        self.call("Input.dispatchMouseEvent", type="mouseMoved", x=x, y=y)

    def key(self, name):
        code = KEYS[name][1]
        extra = {"text": "\r"} if name == "Enter" else {}
        self.call("Input.dispatchKeyEvent", type="keyDown", key=name, code=name, windowsVirtualKeyCode=code, **extra)
        self.call("Input.dispatchKeyEvent", type="keyUp", key=name, code=name, windowsVirtualKeyCode=code)

    def type(self, text):
        for character in text:
            self.call("Input.dispatchKeyEvent", type="char", text=character)

    def clear(self):
        self.call("Input.dispatchKeyEvent", type="rawKeyDown", key="a", code="KeyA", windowsVirtualKeyCode=65, modifiers=2, commands=["selectAll"])
        self.call("Input.dispatchKeyEvent", type="keyUp", key="a", code="KeyA", windowsVirtualKeyCode=65, modifiers=2)
        self.call("Input.dispatchKeyEvent", type="rawKeyDown", key="Backspace", code="Backspace", windowsVirtualKeyCode=8)
        self.call("Input.dispatchKeyEvent", type="keyUp", key="Backspace", code="Backspace", windowsVirtualKeyCode=8)
        time.sleep(0.4)

    def shot(self, path):
        path.write_bytes(base64.b64decode(self.call("Page.captureScreenshot", format="png")["data"]))


class Firefox:
    def __init__(self, marionette):
        self.m = marionette
        self.field = None

    def open(self, url):
        self.m.context("content")
        try:
            self.m.call("WebDriver:Navigate", url=url)
        except RuntimeError as error:
            print(f"note  {url} still loading: {error}", flush=True)
        time.sleep(3)

    def run(self, script):
        self.m.context("content")
        return self.m.run(script)

    def menu(self):
        self.m.context("content")
        script = (
            "const root = document.querySelector('tessera-inline')?.openOrClosedShadowRoot; const frame = root?.querySelector('iframe');"
            "if (!frame) return null; const box = frame.getBoundingClientRect(); return {left: box.left, top: box.top, width: box.width, height: box.height};"
        )
        return self.m.call("WebDriver:ExecuteScript", script=script, args=[], sandbox="system")["value"]

    def pointer(self, x, y, press):
        actions = [{"type": "pointerMove", "x": int(x), "y": int(y), "origin": "viewport"}]
        if press:
            actions += [{"type": "pointerDown", "button": 0}, {"type": "pointerUp", "button": 0}]
        self.m.context("content")
        self.m.call("WebDriver:PerformActions", actions=[{"type": "pointer", "id": "mouse", "parameters": {"pointerType": "mouse"}, "actions": actions}])
        self.m.call("WebDriver:ReleaseActions")

    def click(self, x, y):
        self.pointer(x, y, True)

    def hover(self, x, y):
        self.pointer(x, y, False)

    def key(self, name):
        self.m.context("content")
        self.m.keys(KEYS[name][0])

    def type(self, text):
        self.m.context("content")
        for character in text:
            self.m.keys(character)

    def clear(self):
        self.m.context("content")
        self.m.keys("\ue009", "a")
        self.m.keys("\ue003")
        time.sleep(0.4)

    def shot(self, path):
        self.m.context("content")
        path.write_bytes(base64.b64decode(self.m.call("WebDriver:TakeScreenshot", full=False)["value"]))


def box(browser, expression):
    return browser.run(
        f"const node = {expression}; if (!node) return null; node.scrollIntoView({{block: 'center'}});"
        "const r = node.getBoundingClientRect(); if (r.width < 2) return null; return {x: r.left + Math.min(40, r.width / 2), y: r.top + r.height / 2, left: r.left, bottom: r.bottom, top: r.top};"
    )


def field_state(browser, expression):
    return browser.run(f"const node = {expression}; return node ? {{value: node.value, focused: document.activeElement === node || node.getRootNode().activeElement === node}} : null;")


def check_site(browser, site, out, label):
    results = {}
    frames = []
    browser.field = site["field"]

    def shot(name):
        path = out / f"{label}-{site['name']}-{len(frames) + 1:02d}-{name}.png"
        try:
            browser.shot(path)
            frames.append(path.name)
        except Exception as error:
            print(f"note  no screenshot {path.name}: {error}", flush=True)

    def menu_open(seconds=5):
        try:
            return wait("the menu", browser.menu, seconds)
        except AssertionError:
            return None

    def gone(seconds=3):
        deadline = time.time() + seconds
        while time.time() < deadline:
            if browser.menu() is None:
                return True
            time.sleep(0.2)
        return False

    def reach():
        browser.open(site["url"])
        browser.run(GUARD)
        if site.get("opener"):
            for _ in range(3):
                opener = wait("the sign-in button", lambda: box(browser, site["opener"]), 15)
                browser.click(opener["x"], opener["y"])
                try:
                    spot = wait("the field in the dialog", lambda: box(browser, site["field"]), 8)
                    break
                except AssertionError:
                    continue
            else:
                raise AssertionError("the sign-in dialog never opened")
            browser.run(GUARD)
            return spot, True
        spot = wait("the field", lambda: box(browser, site["field"]), 20)
        return spot, False

    started = time.time()
    try:
        spot, _ = reach()
    except AssertionError:
        shot("unreachable")
        raise
    print(f"note  {site['name']} reached its field in {time.time() - started:.0f} s", flush=True)
    shot("before")
    state = field_state(browser, site["field"])
    if state and state["focused"]:
        results["without a click"] = menu_open(4) is not None
    if not results.get("without a click"):
        browser.click(spot["x"], spot["y"])
    menu = menu_open()
    time.sleep(1.0)
    opened_focus = browser.run("const a = document.activeElement; return a.localName + '#' + a.id;")
    shot("menu")
    results["one click"] = menu is not None
    spot = box(browser, site["field"])
    results["aligned"] = bool(menu and spot and 0 <= menu["top"] - spot["bottom"] <= 14 and abs(menu["left"] - spot["left"]) <= 3)
    browser.key("ArrowDown")
    time.sleep(0.4)
    shot("down")
    browser.key("ArrowDown")
    time.sleep(0.3)
    browser.key("ArrowUp")
    time.sleep(0.3)
    shot("down-up")
    kept = field_state(browser, site["field"])
    results["arrows"] = bool(menu and browser.menu() and kept and kept["focused"])
    if not results["arrows"]:
        results["arrows detail"] = {"menu": bool(menu), "still": bool(browser.menu()), "field": kept, "active": browser.run("const a = document.activeElement; return a.localName + '#' + a.id;"), "after opening": opened_focus}
    browser.key("Enter")
    time.sleep(1.5)
    filled = field_state(browser, site["field"])
    leaks = browser.run("return window.tesseraLeaks || 0;")
    shot("enter")
    accounts = site.get("accounts", (FIRST, SECOND))
    digits = lambda text: "".join(character for character in text if character.isdigit())
    results["enter"] = bool(filled and (filled["value"] in accounts or digits(filled["value"]) in map(digits, accounts)) and leaks == 0)
    results["no reopen"] = gone(2) and browser.menu() is None
    spot = box(browser, site["field"])
    browser.click(spot["x"], spot["y"])
    browser.clear()
    reopened = menu_open()
    probe = site.get("probe", "sec")
    browser.type(probe)
    time.sleep(0.6)
    narrowed = browser.menu()
    shot("typed")
    browser.type("zz")
    closed = gone()
    typed = field_state(browser, site["field"])
    kept_keys = bool(typed) and (digits(typed["value"]).endswith(probe) if probe.isdigit() else typed["value"].endswith(probe + "zz"))
    results["typing"] = bool(reopened and narrowed and closed and kept_keys)
    if not results["typing"]:
        results["typing detail"] = {"reopened": bool(reopened), "narrowed": bool(narrowed), "closed": closed, "value": typed and typed["value"]}
    spot = box(browser, site["field"])
    browser.click(spot["x"], spot["y"])
    browser.clear()
    browser.click(spot["x"], spot["y"])
    menu = menu_open()
    if menu:
        browser.hover(menu["left"] + 80, menu["top"] + 40 + 23 + 46)
        time.sleep(0.4)
        shot("hover")
        browser.key("Escape")
        escaped = gone()
        after = field_state(browser, site["field"])
        shot("escape")
        results["escape"] = bool(escaped and after and after["focused"])
        results["mouse and keys"] = True
    else:
        results["escape"] = False
        results["mouse and keys"] = False
    if site.get("search"):
        browser.open(site.get("search_url", site["url"]))
        search = box(browser, site["search"])
        if search:
            browser.click(search["x"], search["y"])
            results["no menu on search"] = menu_open(2) is None
            shot("search")
    return results, frames


def devtools_ready():
    try:
        return urllib.request.urlopen("http://127.0.0.1:9333/json/version", timeout=2).read()
    except OSError:
        return None


def pair_firefox(m, desk):
    m.context("chrome")
    uuids = json.loads(m.run("return Services.prefs.getStringPref('extensions.webextensions.uuids');"))
    m.context("content")
    m.call("WebDriver:Navigate", url=f"moz-extension://{uuids['tessera@panzer.dev']}/popup.html")
    try:
        pending = wait("the pairing request", lambda: desk.call({"op": "browser-pending"}) or None, 20)
    except AssertionError:
        raise AssertionError("no pairing request, the popup shows: " + str(m.run("return document.body.innerText;")))
    desk.call({"op": "browser-answer", "code": pending[0]["code"], "allow": True})
    time.sleep(2)


def main():
    parser = argparse.ArgumentParser(description="Walk the inline menu on real sign-in pages without signing in")
    parser.add_argument("--browser", choices=["firefox", "brave"], required=True)
    parser.add_argument("--host", required=True)
    parser.add_argument("--extension", required=True)
    parser.add_argument("--socket", required=True)
    parser.add_argument("--out", required=True)
    parser.add_argument("--password", default="correct horse battery")
    parser.add_argument("--site", action="append")
    arguments = parser.parse_args()
    out = pathlib.Path(arguments.out)
    out.mkdir(parents=True, exist_ok=True)
    desk = Daemon(arguments.socket)
    desk.call({"op": "unlock", "password": arguments.password})
    pages = pathlib.Path(__file__).resolve().parent / "pages"
    server = http.server.ThreadingHTTPServer(("127.0.0.1", 8771), functools.partial(Quiet, directory=str(pages)))
    threading.Thread(target=server.serve_forever, daemon=True).start()
    sites = [site for site in FIXTURES + SITES if not arguments.site or site["name"] in arguments.site]
    created = []
    for site in sites:
        for title, user in zip((f"{site['name']} main", f"{site['name']} second"), site.get("accounts", (FIRST, SECOND))):
            created.append(desk.call({"op": "create", "kind": "login", "fields": [{"name": "title", "value": title}, {"name": "username", "value": user}, {"name": "password", "value": "not-a-real-password-1"}, {"name": "urls", "value": site["login"]}]})["id"])
    profile = tempfile.TemporaryDirectory(prefix="tessera-real-")
    rows = []
    process = None
    written = []
    try:
        if arguments.browser == "firefox":
            written = install_manifests(arguments.host)
            firefox_profile(pathlib.Path(profile.name), 2830, False, "en-US", 1.0)
            process = subprocess.Popen(
                ["firefox", "--headless", "--marionette", "--remote-allow-system-access", "--no-remote", "--profile", profile.name, "about:blank"],
                stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, env={**os.environ, "TESSERA_SOCKET": arguments.socket, "MOZ_HEADLESS": "1", "MOZ_HEADLESS_WIDTH": "1280", "MOZ_HEADLESS_HEIGHT": "860"})
            m = Marionette(2830)
            m.socket.settimeout(240)
            m.call("WebDriver:NewSession", capabilities={"pageLoadStrategy": "eager", "timeouts": {"pageLoad": 25000, "script": 20000}})
            add_extension(m, arguments.extension)
            time.sleep(2)
            pair_firefox(m, desk)
            browser = Firefox(m)
        else:
            hosts = pathlib.Path.home() / ".config/BraveSoftware/Brave-Browser/NativeMessagingHosts"
            hosts.mkdir(parents=True, exist_ok=True)
            manifest = hosts / "dev.panzer.tessera.json"
            manifest.write_text(json.dumps({"name": "dev.panzer.tessera", "description": "Tessera browser helper", "path": arguments.host, "type": "stdio", "allowed_origins": [f"chrome-extension://{CHROMIUM_ID}/"]}))
            written = [manifest]
            process = subprocess.Popen(["brave-browser", "--remote-debugging-port=9333", "--remote-allow-origins=*", f"--user-data-dir={profile.name}", f"--load-extension={arguments.extension}", "--no-first-run", "--no-default-browser-check", "--password-store=basic", "--window-size=1280,860", "about:blank"], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, env={**os.environ, "TESSERA_SOCKET": arguments.socket})
            browser = Chromium(9333)
            wait("the DevTools port", devtools_ready, 30)
            popup = json.loads(urllib.request.urlopen(urllib.request.Request(f"http://127.0.0.1:9333/json/new?chrome-extension://{CHROMIUM_ID}/popup.html", method="PUT"), timeout=10).read())
            pending = wait("the pairing request", lambda: desk.call({"op": "browser-pending"}) or None, 20)
            desk.call({"op": "browser-answer", "code": pending[0]["code"], "allow": True})
            time.sleep(2)
            urllib.request.urlopen(f"http://127.0.0.1:9333/json/close/{popup['id']}", timeout=10).read()
            time.sleep(1)
            browser.attach()
        for site in sites:
            try:
                results, frames = check_site(browser, site, out, arguments.browser)
            except Exception as error:
                results, frames = {"error": repr(error)[:160]}, []
            rows.append({"site": site["name"], "browser": arguments.browser, "results": results, "frames": frames})
            if getattr(browser, "events", None):
                print("events", browser.events[-8:], flush=True)
            print(json.dumps(rows[-1]), flush=True)
    finally:
        if arguments.browser == "brave" and devtools_ready():
            closer = WebSocket(json.loads(devtools_ready())["webSocketDebuggerUrl"])
            closer.send(json.dumps({"id": 1, "method": "Browser.close"}))
        if process:
            process.terminate()
            process.wait(timeout=30)
        profile.cleanup()
        for path in written:
            path.unlink()
        for entry in created:
            desk.call({"op": "trash", "id": entry})
            desk.call({"op": "purge", "id": entry})
        desk.close()
    (out / f"results-{arguments.browser}.json").write_text(json.dumps(rows, indent=2) + "\n")


if __name__ == "__main__":
    main()
