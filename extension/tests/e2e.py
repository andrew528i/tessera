#!/usr/bin/env python3
"""End-to-end test of the Tessera browser extension in headless Firefox.

Runs as the desktop user on a machine where tesserad already holds a vault
(the test VMs after `tessera demo`). It installs the native host manifest,
starts a local test site, drives Firefox over Marionette and checks what the
pages really hold after a fill. Everything it adds is removed at the end.
"""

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

CTRL = "\ue009"
SHIFT = "\ue008"
ENTER = "\ue007"
ESCAPE = "\ue00c"
EXTENSION_ID = "tessera@panzer.dev"
TITLE = "Tessera test site"
USERNAME = "e2e@example.com"
PASSWORD = "e2e-Secret-Password-1"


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
        popup = wait("the popup", lambda: self.m.run(
            "const browser = document.querySelector('browser.webextension-popup-browser');"
            "return browser && browser.isConnected && browser.currentURI.spec.endsWith('/popup.html') ? true : null;"))
        assert popup
        browser = self.m.find("browser.webextension-popup-browser")
        self.m.call("WebDriver:SwitchToFrame", element=browser)
        self.m.context("content")

    def popup_state(self, ready=lambda state: True):
        return wait("the popup to settle", lambda: (lambda state: state if state and ready(state) else None)(self.m.run(
            "const state = document.getElementById('state');"
            "const logins = document.getElementById('logins');"
            "if (state && !state.hidden) return {state: document.getElementById('state-title').textContent,"
            " body: document.getElementById('state-body').textContent};"
            "if (logins && !logins.hidden) return {logins: [...logins.querySelectorAll('.title')].map((node) => node.textContent),"
            " focused: document.activeElement && document.activeElement.querySelector('.title')?.textContent};"
            "return null;")))

    def press(self, key):
        self.m.context("chrome")
        self.m.keys(key)
        self.m.context("content")

    def shot(self, name):
        if self.shots:
            picture = self.m.call("WebDriver:TakeScreenshot", full=False)["value"]
            (self.shots / f"{name}.png").write_bytes(base64.b64decode(picture))

    def close_popup(self):
        self.m.call("WebDriver:SwitchToParentFrame")
        self.m.context("chrome")
        self.m.keys(ESCAPE)
        wait("the popup to close", lambda: self.m.run(
            "return document.querySelector('browser.webextension-popup-browser') ? null : true;"))

    def choose(self):
        self.m.context("chrome")
        self.m.keys(ENTER)
        wait("the popup to close after filling", lambda: self.m.run(
            "return document.querySelector('browser.webextension-popup-browser') ? null : true;"))
        self.m.call("WebDriver:SwitchToParentFrame")

    def fields(self, selector="#username, #password, #trap, #trap-password"):
        self.m.context("content")
        return self.m.run(
            f"return Object.fromEntries([...document.querySelectorAll('{selector}')]"
            ".map((input) => [input.id, {value: input.value, typed: input.dataset.typed || ''}]));")


def firefox_profile(directory, marionette_port, dark):
    prefs = {
        "marionette.port": marionette_port,
        "browser.shell.checkDefaultBrowser": False,
        "browser.startup.homepage_override.mstone": "ignore",
        "browser.aboutwelcome.enabled": False,
        "datareporting.policy.dataSubmissionEnabled": False,
        "toolkit.telemetry.reportingpolicy.firstRun": False,
        "app.update.disabledForTesting": True,
        "extensions.autoDisableScopes": 0,
        "intl.locale.requested": "en-US",
        "ui.systemUsesDarkTheme": 1 if dark else 0,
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


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--host", required=True, help="full path of tessera-browser-host")
    parser.add_argument("--extension", required=True, help="the Firefox build of the extension")
    parser.add_argument("--password", default="correct horse battery")
    parser.add_argument("--socket", default=os.environ.get("TESSERA_SOCKET", "/run/tessera/tessera.sock"))
    parser.add_argument("--port", type=int, default=8765)
    parser.add_argument("--marionette", type=int, default=2829)
    parser.add_argument("--shots", help="save screenshots of the popup states into this folder")
    parser.add_argument("--dark", action="store_true", help="run with the dark theme")
    arguments = parser.parse_args()

    pages = pathlib.Path(__file__).resolve().parent / "pages"
    server = http.server.ThreadingHTTPServer(("", arguments.port), functools.partial(Quiet, directory=str(pages)))
    threading.Thread(target=server.serve_forever, daemon=True).start()
    site = f"http://127.0.0.1:{arguments.port}"

    desk = Daemon(arguments.socket)
    desk.call({"op": "unlock", "password": arguments.password})
    fields = [
        {"name": "title", "value": TITLE},
        {"name": "username", "value": USERNAME},
        {"name": "password", "value": PASSWORD},
        {"name": "urls", "value": site + "/login"},
    ]
    entry = desk.call({"op": "create", "kind": "login", "fields": fields})["id"]
    desk.call({"op": "lock"})

    written = install_manifests(arguments.host)
    profile = tempfile.TemporaryDirectory(prefix="tessera-e2e-")
    firefox_profile(pathlib.Path(profile.name), arguments.marionette, arguments.dark)
    firefox = subprocess.Popen(
        ["firefox", "--headless", "--marionette", "--no-remote", "--profile", profile.name, "about:blank"],
        stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, env={**os.environ, "MOZ_HEADLESS": "1"})
    checks = []

    def check(name, condition, detail=""):
        checks.append((name, bool(condition)))
        print(("ok    " if condition else "FAIL  ") + name + (f" ({detail})" if detail and not condition else ""), flush=True)

    try:
        m = Marionette(arguments.marionette)
        m.call("WebDriver:NewSession", capabilities={})
        m.call("Addon:Install", path=arguments.extension, temporary=True)
        browser = Browser(m, pathlib.Path(arguments.shots) if arguments.shots else None)

        browser.open(site + "/login.html")
        browser.popup()
        state = browser.popup_state()
        browser.shot("locked")
        check("a locked vault shows the locked popup", state.get("state") == "Tessera is locked", state)
        check("the locked popup says how to unlock", "Unlock it in the Tessera app" in state.get("body", ""), state)
        browser.close_popup()
        check("nothing is filled while locked", all(not field["value"] for field in browser.fields().values()))

        desk.call({"op": "unlock", "password": arguments.password})
        browser.open(site + "/login.html")
        browser.popup()
        state = browser.popup_state()
        browser.shot("logins")
        check("the popup lists the login of this site", state.get("logins") == [TITLE], state)
        check("the first login has the keyboard focus", state.get("focused") == TITLE, state)
        browser.choose()
        values = browser.fields()
        check("the username is filled", values["username"]["value"] == USERNAME, values)
        check("the password is filled", values["password"]["value"] == PASSWORD, values)
        check("the page saw typing events", values["username"]["typed"] == "yes" and values["password"]["typed"] == "yes", values)
        check("a hidden field stays empty", values["trap"]["value"] == "", values)
        check("a field moved off screen stays empty", values["trap-password"]["value"] == "", values)
        frame = m.find("#frame")
        m.call("WebDriver:SwitchToFrame", element=frame)
        framed = browser.fields("#username, #password")
        m.call("WebDriver:SwitchToParentFrame")
        check("a cross-origin frame stays empty", all(not field["value"] for field in framed.values()), framed)

        browser.open(f"http://localhost:{arguments.port}/login.html")
        browser.popup()
        state = browser.popup_state()
        browser.shot("empty")
        check("another origin gets no logins", state.get("state") == f"No logins for localhost:{arguments.port}", state)
        browser.close_popup()
        check("another origin stays empty", all(not field["value"] for field in browser.fields().values()))

        browser.open(site + "/signup.html")
        browser.popup()
        browser.press(ENTER)
        state = browser.popup_state(lambda state: "state" in state)
        browser.shot("signup")
        check("a sign-up form is not filled with the saved password", state.get("state") == "This is a sign-up form", state)
        browser.close_popup()
        signup = browser.fields("#new, #confirm")
        check("the sign-up fields stay empty", all(not field["value"] for field in signup.values()), signup)

        browser.open("about:blank")
        browser.popup()
        state = browser.popup_state()
        browser.shot("unsupported")
        check("a browser page is not a website", state.get("state") == "Nothing to fill here", state)
        browser.close_popup()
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
        desk.call({"op": "trash", "id": entry})
        desk.call({"op": "purge", "id": entry})
        desk.close()
        server.shutdown()

    failed = [name for name, passed in checks if not passed]
    print(f"{len(checks) - len(failed)} of {len(checks)} checks passed")
    raise SystemExit(1 if failed else 0)


if __name__ == "__main__":
    main()
