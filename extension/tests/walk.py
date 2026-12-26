import contextlib
import functools
import http.server
import json
import os
import pathlib
import signal
import socket
import subprocess
import sys
import tempfile
import threading
import time
import urllib.request

from e2e import INLINE, MENU, Browser, Daemon, Marionette, Quiet, create, firefox_profile, install_manifests, wait, welcome_tab
from brave_flows import Brave
from real_sites import CHROMIUM_ID, KEYS, Firefox, WebSocket, box, devtools_ready, pair_firefox

PORT = 8780 if "brave" in sys.argv else 8779
SITE = f"http://127.0.0.1:{PORT}"
OTHER = f"http://127.0.0.2:{PORT}"
FRESH = f"http://127.0.0.3:{PORT}"
MENU_FRAME = MENU.replace("document.querySelector('tessera-inline')?.openOrClosedShadowRoot?.querySelector('iframe')?.contentDocument", "document")


class Fox(Firefox):
    label = "firefox"

    def system(self, script):
        self.m.context("content")
        return self.m.call("WebDriver:ExecuteScript", script=script, args=[], sandbox="system")["value"]

    def view(self):
        return self.system(MENU)

    def notice(self):
        return (self.system(INLINE) or {}).get("notice")

    def press_notice(self, label):
        spot = wait(f"the button {label}", lambda: (self.notice() or {}).get("buttons", {}).get(label))
        self.click(spot["x"], spot["y"])

    def elsewhere(self, seconds):
        here = self.m.call("WebDriver:GetWindowHandle")["value"]
        other = self.m.call("WebDriver:NewWindow", type="tab", focus=True)["handle"]
        self.m.call("WebDriver:SwitchToWindow", handle=other, focus=True)
        time.sleep(seconds)
        self.m.call("WebDriver:CloseWindow")
        self.m.call("WebDriver:SwitchToWindow", handle=here, focus=True)

    def background(self, script):
        self.m.context("chrome")
        try:
            return self.m.run(f"const {{ extension }} = WebExtensionPolicy.getByID('tessera@panzer.dev'); const page = [...extension.views].find((view) => view.viewType === 'background').xulBrowser.contentWindow; return Cu.evalInSandbox({json.dumps(script)}, new Cu.Sandbox(page, {{ sandboxPrototype: page, wantXrays: false }}));")
        finally:
            self.m.context("content")

    def reload_extension(self):
        self.m.context("chrome")
        self.m.run("const { AddonManager } = ChromeUtils.importESModule('resource://gre/modules/AddonManager.sys.mjs'); return AddonManager.getAddonByID('tessera@panzer.dev').then((addon) => addon.reload()).then(() => true);")
        self.m.context("content")

    def keep_awake(self):
        self.m.context("chrome")
        self.m.run("Services.prefs.setIntPref('extensions.background.idle.timeout', 3600000); return true;")
        self.m.context("content")

    def sleep_background(self):
        self.m.context("chrome")
        self.m.run("const extension = WebExtensionPolicy.getByID('tessera@panzer.dev').extension; return extension.terminateBackground({disableResetIdleForTest: true}).then(() => true);")
        self.m.context("content")


class Brv(Brave):
    label = "brave"

    def open(self, url):
        self.run("window.tesseraLeft = true;")
        self.call("Page.navigate", url=url)
        wait(f"{url} to load", lambda: self.run("return !window.tesseraLeft && document.readyState === 'complete';"), 60)
        time.sleep(2)

    def view(self):
        targets = json.loads(urllib.request.urlopen(f"http://127.0.0.1:{self.port}/json").read())
        frame = next((target for target in targets if target["type"] == "iframe" and "/menu.html" in target["url"]), None)
        if frame is None or self.menu() is None:
            return None
        inside = Brave(self.port)
        inside.socket = WebSocket(frame["webSocketDebuggerUrl"])
        try:
            return inside.run(MENU_FRAME)
        finally:
            inside.socket.sock.close()

    def notice(self):
        found = self.inline()
        return {"text": found["notice"], "buttons": found["buttons"]} if found["notice"] else None

    def press_notice(self, label):
        self.click(*self.inline()["buttons"][label])

    def elsewhere(self, seconds):
        tab = json.loads(urllib.request.urlopen(urllib.request.Request(f"http://127.0.0.1:{self.port}/json/new?about:blank", method="PUT"), timeout=10).read())
        time.sleep(seconds)
        urllib.request.urlopen(f"http://127.0.0.1:{self.port}/json/close/{tab['id']}", timeout=10).read()
        self.call("Page.bringToFront")

    def background(self, script):
        targets = json.loads(urllib.request.urlopen(f"http://127.0.0.1:{self.port}/json").read())
        worker = next(target for target in targets if target["type"] == "service_worker" and CHROMIUM_ID in target["url"])
        inside = Brave(self.port)
        inside.socket = WebSocket(worker["webSocketDebuggerUrl"])
        try:
            return inside.call("Runtime.evaluate", expression=script, awaitPromise=True, returnByValue=True).get("result", {}).get("value")
        finally:
            inside.socket.sock.close()

    def keep_awake(self):
        targets = json.loads(urllib.request.urlopen(f"http://127.0.0.1:{self.port}/json").read())
        self.awake = WebSocket(next(target for target in targets if target["type"] == "service_worker" and CHROMIUM_ID in target["url"])["webSocketDebuggerUrl"])

    def reload_extension(self):
        self.background("setTimeout(() => chrome.runtime.reload(), 100), true")

    def sleep_background(self):
        targets = json.loads(urllib.request.urlopen(f"http://127.0.0.1:{self.port}/json").read())
        for target in targets:
            if target["type"] == "service_worker" and CHROMIUM_ID in target["url"]:
                urllib.request.urlopen(f"http://127.0.0.1:{self.port}/json/close/{target['id']}", timeout=10).read()


class Walk:
    def __init__(self, arguments):
        self.arguments = arguments
        self.password = "correct horse battery"
        self.home = tempfile.TemporaryDirectory(prefix="tessera-walk-")
        self.state = pathlib.Path(self.home.name)
        self.socket = str(self.state / "t.sock")
        self.daemon = None
        self.desk = None
        self.checks = []
        self.only = arguments.only or []
        messages = json.loads((pathlib.Path(arguments.extension) / "_locales/en/messages.json").read_text())
        self.english = lambda key, **names: functools.reduce(lambda text, pair: text.replace(f"${pair[0].upper()}$", pair[1]), names.items(), messages[key]["message"])

    def start_daemon(self):
        self.daemon = subprocess.Popen([self.arguments.daemon, "--state", str(self.state / "state"), "--socket", self.socket, "--owner", os.environ.get("USER", "tester")], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)

        def reachable():
            try:
                return Daemon(self.socket)
            except OSError:
                return None
        self.desk = wait("the daemon", reachable)
        if not self.desk.call({"op": "status"})["vault"]:
            self.desk.call({"op": "init", "password": self.password})

    def stop_daemon(self):
        self.desk.close()
        self.daemon.terminate()
        self.daemon.wait(timeout=20)

    def pause_daemon(self, seconds):
        self.daemon.send_signal(signal.SIGSTOP)
        threading.Timer(seconds, lambda: self.daemon.send_signal(signal.SIGCONT)).start()

    @contextlib.contextmanager
    def between(self, meddle):
        aside = self.socket + ".aside"
        os.rename(self.socket, aside)
        listener = socket.socket(socket.AF_UNIX)
        listener.bind(self.socket)
        listener.listen(16)

        def serve(browser):
            daemon = socket.socket(socket.AF_UNIX)
            daemon.connect(aside)
            with browser, daemon, browser.makefile("rb") as asked, daemon.makefile("rb") as answers:
                for line in asked:
                    op = json.loads(line)["op"]
                    own = meddle(op, "asked")
                    if own:
                        browser.sendall(json.dumps(own).encode() + b"\n")
                        continue
                    daemon.sendall(line)
                    answer = answers.readline()
                    if meddle(op, "answered") == "die":
                        return
                    browser.sendall(answer)

        def accept():
            while True:
                try:
                    browser, _ = listener.accept()
                except OSError:
                    return
                threading.Thread(target=serve, args=(browser,), daemon=True).start()
        threading.Thread(target=accept, daemon=True).start()
        try:
            yield
        finally:
            listener.shutdown(socket.SHUT_RDWR)
            listener.close()
            os.unlink(self.socket)
            os.rename(aside, self.socket)

    def lock(self):
        self.desk.call({"op": "lock"})

    def unlock(self):
        self.desk.call({"op": "unlock", "password": self.password})

    def login(self, title, username, password, url, **more):
        fields = [("title", title), ("password", password), ("urls", url), *more.items()]
        if username:
            fields.append(("username", username))
        return create(self.desk, "login", fields)

    def entries(self, origin):
        return [entry for entry in self.desk.call({"op": "list"}) if any(url.startswith(origin) for url in entry["urls"])]

    def stored(self, entry):
        return self.desk.call({"op": "reveal", "id": entry, "field": "password"})["value"]

    def clear(self, *origins):
        for origin in origins:
            for entry in self.entries(origin):
                self.desk.call({"op": "trash", "id": entry["id"]})
                self.desk.call({"op": "purge", "id": entry["id"]})

    def start_browser(self):
        self.profile = tempfile.TemporaryDirectory(prefix="tessera-walk-profile-")
        environment = {**os.environ, "TESSERA_SOCKET": self.socket, "DBUS_SESSION_BUS_ADDRESS": "unix:path=/nonexistent"}
        if self.arguments.browser == "firefox":
            self.written = install_manifests(self.arguments.host)
            firefox_profile(pathlib.Path(self.profile.name), 2835, self.arguments.dark, "en-US", 1.0)
            shape = [] if self.arguments.visible else ["--headless"]
            if self.arguments.visible:
                with (pathlib.Path(self.profile.name) / "user.js").open("a") as settings:
                    settings.write('\nuser_pref("remote.prefs.recommended", false);\n')
            if not self.arguments.visible:
                environment = {**environment, "MOZ_HEADLESS": "1", "MOZ_HEADLESS_WIDTH": "1280", "MOZ_HEADLESS_HEIGHT": "860"}
            self.process = subprocess.Popen(
                ["firefox", *shape, "--marionette", "--remote-allow-system-access", "--no-remote", "--profile", self.profile.name, "about:blank"],
                stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, env={**environment, "MOZ_REMOTE_ALLOW_SYSTEM_ACCESS": "1"})
            m = Marionette(2835)
            m.socket.settimeout(240)
            m.call("WebDriver:NewSession", capabilities={"pageLoadStrategy": "eager", "timeouts": {"pageLoad": 25000, "script": 60000}})
            m.call("Addon:Install", path=self.arguments.extension, temporary=True)
            found = welcome_tab(m)
            self.b = Fox(m)
            if not found:
                pair_firefox(m, self.desk)
                return
            here, other = found
            m.call("WebDriver:SwitchToWindow", handle=other, focus=True)
            self.welcome(lambda: m.run("return document.body.innerText;"))
            m.call("WebDriver:CloseWindow")
            m.call("WebDriver:SwitchToWindow", handle=here, focus=True)
            return
        hosts = pathlib.Path.home() / ".config/BraveSoftware/Brave-Browser/NativeMessagingHosts"
        hosts.mkdir(parents=True, exist_ok=True)
        self.written = [hosts / "dev.panzer.tessera.json"]
        self.written[0].write_text(json.dumps({"name": "dev.panzer.tessera", "description": "Tessera browser helper", "path": self.arguments.host, "type": "stdio", "allowed_origins": [f"chrome-extension://{CHROMIUM_ID}/"]}))
        preferences = pathlib.Path(self.profile.name) / "Default/Preferences"
        preferences.parent.mkdir(parents=True)
        preferences.write_text(json.dumps({"extensions": {"ui": {"developer_mode": True}}}))
        self.process = subprocess.Popen(
            ["brave-browser", "--remote-debugging-port=9333", "--remote-allow-origins=*", f"--user-data-dir={self.profile.name}", f"--load-extension={self.arguments.extension}",
             "--no-first-run", "--no-default-browser-check", "--password-store=basic", "--window-size=1280,860", *(["--force-dark-mode"] if self.arguments.dark else []), "about:blank"],
            stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, env=environment)
        wait("the DevTools port", devtools_ready, 30)
        self.b = Brv(9333)
        listed = lambda: json.loads(urllib.request.urlopen("http://127.0.0.1:9333/json", timeout=10).read())
        try:
            page = wait("the welcome page", lambda: next((target for target in listed() if target["url"].endswith("/welcome.html")), None), 10)
        except AssertionError:
            page = json.loads(urllib.request.urlopen(urllib.request.Request(f"http://127.0.0.1:9333/json/new?chrome-extension://{CHROMIUM_ID}/popup.html", method="PUT"), timeout=10).read())
            pending = wait("the pairing request", lambda: self.desk.call({"op": "browser-pending"}) or None, 20)
            self.desk.call({"op": "browser-answer", "code": pending[0]["code"], "allow": True})
            time.sleep(2)
        else:
            inside = Brave(9333)
            inside.socket = WebSocket(page["webSocketDebuggerUrl"])
            self.welcome(lambda: inside.run("return document.body.innerText;"))
            inside.socket.sock.close()
        urllib.request.urlopen(f"http://127.0.0.1:9333/json/close/{page['id']}", timeout=10).read()
        time.sleep(1)
        self.b.attach()

    def welcome(self, read):
        pending = wait("the pairing request", lambda: self.desk.call({"op": "browser-pending"}) or None, 20)
        code = pending[0]["code"]
        shown = wait("the code on the welcome page", lambda: (lambda words: words if words and f"{code[:3]} {code[3:]}" in words else None)(read()))
        self.desk.call({"op": "browser-answer", "code": code, "allow": True})
        try:
            wait("the connected page", lambda: any(self.english(title) in (read() or "") for title in ("connectedTitle", "aloneTitle")), 10)
        except AssertionError:
            self.check("the welcome page turns to connected by itself", False, shown)

    def stop_browser(self):
        if self.process is None:
            return
        if self.arguments.browser == "firefox":
            try:
                self.b.m.call("Marionette:Quit", flags=["eForceQuit"])
            except Exception:
                self.process.terminate()
        else:
            if devtools_ready():
                WebSocket(json.loads(devtools_ready())["webSocketDebuggerUrl"]).send(json.dumps({"id": 1, "method": "Browser.close"}))
            self.process.terminate()
        self.process.wait(timeout=30)
        for path in self.written:
            path.unlink()

    def check(self, name, condition, detail=""):
        self.checks.append((name, bool(condition)))
        print(("ok    " if condition else "FAIL  ") + f"{self.b.label}: {name}" + (f" ({detail})" if detail and not condition else ""), flush=True)

    def shot(self, name):
        if self.arguments.shots:
            folder = pathlib.Path(self.arguments.shots)
            folder.mkdir(parents=True, exist_ok=True)
            self.b.shot(folder / f"{self.b.label}-{name.replace(' ', '-')}.png")

    def click(self, field):
        expression = field if "document" in field else f"document.getElementById('{field}')"
        spot = wait(f"the field {field}", lambda: box(self.b, expression))
        self.b.click(spot["x"], spot["y"])

    def value(self, field):
        expression = field if "document" in field else f"document.getElementById('{field}')"
        return self.b.run(f"const node = {expression}; return node ? node.value : null;")

    def type_into(self, field, text):
        self.click(field)
        time.sleep(0.8)
        self.b.key("Escape")
        before = self.value(field)
        self.b.type(text)
        try:
            wait(f"the text typed into {field}", lambda: self.value(field) == before + text, 30)
        except AssertionError as error:
            state = self.b.run("const inputs = Object.fromEntries([...document.querySelectorAll('input')].map((input) => [input.id, input.value])); return JSON.stringify([inputs, document.activeElement.localName + document.activeElement.id, document.hasFocus()]);")
            raise AssertionError(f"{error}: {state}, menu {self.b.menu()}, notice {self.b.notice()}") from None

    def seen(self, ready=lambda view: True, seconds=5):
        def read():
            view = self.b.view() if self.b.menu() else None
            return view if view and view["state"] != "loading" and ready(view) else None
        try:
            return wait("the menu", read, seconds)
        except AssertionError:
            return None

    def silent(self, seconds=2):
        return self.seen(seconds=seconds) is None

    def pick(self, row=0):
        menu = wait("the menu", self.b.menu)
        time.sleep(1.0)
        menu = self.b.menu() or menu
        self.b.click(menu["left"] + 60, menu["top"] + 40 + 23 + row * 46)

    def asked(self, text, seconds=8):
        def read():
            notice = self.b.notice()
            return notice if notice and text in notice["text"] else None
        try:
            return wait(f"the notice {text}", read, seconds)
        except AssertionError:
            return None

    def run(self, groups):
        pages = pathlib.Path(__file__).resolve().parent / "pages"
        servers = [http.server.ThreadingHTTPServer((address, PORT), functools.partial(Quiet, directory=str(pages))) for address in ("127.0.0.1", "127.0.0.2", "127.0.0.3")]
        servers.append(http.server.ThreadingHTTPServer(("127.0.0.1", PORT + 20), functools.partial(Quiet, directory=str(pages))))
        for server in servers:
            threading.Thread(target=server.serve_forever, daemon=True).start()
        self.process = None
        self.start_daemon()
        try:
            self.start_browser()
            for name, group in groups:
                if self.only and name not in self.only:
                    continue
                try:
                    group()
                except Exception as error:
                    self.check(name, False, repr(error)[:400])
                    self.shot(f"error {name}")
        finally:
            self.stop_browser()
            self.stop_daemon()
            for server in servers:
                server.shutdown()
        passed = sum(found for _, found in self.checks)
        print(f"{passed} of {len(self.checks)} checks passed")
        raise SystemExit(0 if passed == len(self.checks) else 1)


def options(parser):
    parser.add_argument("--browser", choices=["firefox", "brave"], required=True)
    parser.add_argument("--host", required=True, help="full path of tessera-browser-host")
    parser.add_argument("--daemon", required=True, help="full path of tesserad")
    parser.add_argument("--extension", required=True, help="the build of the extension for this browser")
    parser.add_argument("--only", action="append", help="run only this group (repeatable)")
    parser.add_argument("--shots", help="save screenshots into this folder")
    parser.add_argument("--visible", action="store_true", help="run in a window with the browser's own password suggestions, as a person sees it")
    parser.add_argument("--dark", action="store_true")
    return parser.parse_args()
