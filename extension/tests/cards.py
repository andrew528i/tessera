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
import urllib.parse
import urllib.request

from e2e import MENU, Daemon, Marionette, Quiet, add_extension, create, firefox_profile, install_manifests, wait
from real_sites import CHROMIUM_ID, Chromium, Firefox, WebSocket, box, devtools_ready, pair_firefox

PORT = 8776
SITE = f"http://127.0.0.1:{PORT}"
CARD = [("title", "Test Visa"), ("card.holder", "Alex Doe"), ("card.number", "4242 4242 4242 4242"), ("card.expiry", "08/29"), ("card.cvv", "123"), ("card.billing.postal", "10115")]
NUMBER = "4242424242424242"
ROW = (
    "const page = document.querySelector('tessera-inline')?.openOrClosedShadowRoot?.querySelector('iframe')?.contentDocument;"
    "return page ? {frame: page.getElementById('frame').hidden ? '' : page.getElementById('frame').textContent, hint: page.querySelector('#state .hint')?.textContent ?? '',"
    " copies: Object.fromEntries([...page.querySelectorAll('.copy')].map((node) => { const r = node.getBoundingClientRect(); return [node.dataset.field, [r.left + r.width / 2, r.top + r.height / 2]]; }))} : null;"
)


class Run:
    def __init__(self, browser, desk, password, shots, label, messages):
        self.b = browser
        self.desk = desk
        self.password = password
        self.shots = shots
        self.label = label
        self.messages = messages
        self.checks = []

    def check(self, name, condition, detail=""):
        self.checks.append(bool(condition))
        print(("ok    " if condition else "FAIL  ") + f"{self.label}: {name}" + (f" ({detail})" if detail and not condition else ""), flush=True)

    def guarded(self, name, run):
        try:
            run()
        except Exception as error:
            self.check(name, False, repr(error)[:300])
        self.shot(name)

    def shot(self, name):
        if self.shots:
            self.b.shot(self.shots / f"{self.label}-{name.replace(' ', '-')}.png")

    def system(self, script):
        self.b.m.context("content")
        return self.b.m.call("WebDriver:ExecuteScript", script=script, args=[], sandbox="system")["value"]

    def frames(self):
        return self.b.run("return window.cardFrames;") or {}

    def value(self, frame, name):
        return self.frames().get(frame, {}).get(name, {}).get("value")

    def payment(self, frames, inner=""):
        query = {"frames": frames, **({"inner": inner} if inner else {})}
        self.b.open(f"{SITE}/payment.html?{urllib.parse.urlencode(query)}")

    def in_frame(self, frame, act):
        for step in frame.split("/"):
            self.b.m.call("WebDriver:SwitchToFrame", element=self.b.m.find(f"#{step}"))
        try:
            return act()
        finally:
            for _ in frame.split("/"):
                self.b.m.call("WebDriver:SwitchToParentFrame")

    def click_frame(self, frame, name):
        wait("the frames to be painted", lambda: self.b.run("return document.readyState === 'complete';"))
        time.sleep(0.5)
        spot = wait(f"the field {name} in {frame}", lambda: self.frames().get(frame, {}).get(name))
        if self.label == "firefox":
            inner = self.in_frame(frame, lambda: self.b.run(f"const at = document.getElementById('{name}').getBoundingClientRect(); return {{x: at.left + Math.min(20, at.width / 2), y: at.top + at.height / 2}};"))
            self.in_frame(frame, lambda: self.b.click(inner["x"], inner["y"]))
        else:
            self.b.click(spot["x"], spot["y"])

    def key_in(self, frame, name):
        if self.label == "firefox":
            self.in_frame(frame, lambda: self.b.key(name))
        else:
            self.b.key(name)

    def type_in(self, frame, text):
        if self.label == "firefox":
            self.in_frame(frame, lambda: self.b.type(text))
        else:
            self.b.type(text)

    def click(self, name):
        spot = wait(f"the field {name}", lambda: box(self.b, f"document.getElementById('{name}')"))
        self.b.click(spot["x"], spot["y"])

    def menu(self, seconds=6):
        try:
            wait("the menu", self.b.menu, seconds)
        except AssertionError:
            return None
        time.sleep(1.0)
        if self.label == "firefox":
            self.settled(lambda: (self.system(MENU) or {}).get("state", "loading") != "loading")
        return self.b.menu()

    def settled(self, check, seconds=10):
        try:
            return wait("the menu to settle", check, seconds)
        except AssertionError:
            return None

    def pick(self):
        menu = self.menu()
        if not menu:
            raise AssertionError("no menu to pick from")
        self.b.click(menu["left"] + 60, menu["top"] + menu["height"] - 28)
        return menu

    def filled(self, read, wanted, seconds=8):
        try:
            return wait("the card", lambda: read() == wanted, seconds)
        except AssertionError:
            return False

    def values(self):
        return self.b.run("return Object.fromEntries([...document.querySelectorAll('input, select')].map((field) => [field.id, field.value]));")


def checks(run):
    firefox = run.label == "firefox"
    digits = lambda text: "".join(character for character in text or "" if character.isdigit())
    cards = []

    def add_card():
        cards.append(create(run.desk, "card", CARD))

    def drop_cards():
        for entry in run.desk.call({"op": "list"}):
            if entry["kind"] == "card":
                run.desk.call({"op": "trash", "id": entry["id"]})
                run.desk.call({"op": "purge", "id": entry["id"]})
        cards.clear()

    def explained(state):
        if not firefox:
            return True
        return bool(run.settled(lambda: (run.system(MENU) or {}).get("state") == state))

    def no_card():
        drop_cards()
        run.b.open(f"{SITE}/hosted.html")
        run.click("cardNumber")
        run.check("without a saved card a click on the number says so", run.menu() and explained("no_cards"))
        run.b.key("Escape")
        run.click("cardCvc")
        run.check("and it is said once per page", run.menu(2) is None)
        run.payment("one")
        run.click_frame("frame-0", "number")
        run.check("the same words in a provider's frame", run.menu() and explained("no_cards"))
        add_card()

    def hosted():
        for name in ("cardNumber", "cardExpiry", "cardCvc", "billingName"):
            run.b.open(f"{SITE}/hosted.html")
            run.click(name)
            run.check(f"a plain checkout offers the card on a click into {name}", run.menu())
        run.pick()
        wanted = {"email": "guest@example.com", "cardNumber": NUMBER, "cardExpiry": "08/29", "cardCvc": "123", "billingName": "Alex Doe", "billingCountry": "FI"}
        run.check("and fills it", run.filled(lambda: {name: value for name, value in run.values().items() if name in wanted}, wanted), run.values())

    def next_page():
        run.b.open(f"{SITE}/latecard.html")
        run.click("number")
        run.pick()
        run.filled(lambda: run.values()["number"], NUMBER)
        run.b.open(f"{SITE}/latecard.html?next")
        time.sleep(2)
        run.check("a page opened right after a fill gets nothing without a choice", not any(run.values().values()), run.values())
        run.click("number")
        run.check("and offers the card again", run.menu())

    def locked():
        run.desk.call({"op": "lock"})
        run.b.open(f"{SITE}/hosted.html")
        run.click("cardNumber")
        run.check("a locked vault offers to unlock", run.menu() and explained("locked"))
        run.b.key("Escape")
        run.click("cardCvc")
        run.check("and again on a click into the next card field", run.menu() and explained("locked"))
        run.b.key("Escape")
        run.desk.call({"op": "unlock", "password": run.password})
        time.sleep(4)
        run.click("billingName")
        run.check("after unlocking the same page offers the card without a reload", run.menu() and explained(""))
        run.pick()
        run.check("and fills it", run.filled(lambda: run.values()["cardNumber"], NUMBER), run.values())

    def one_frame():
        run.payment("one")
        run.click_frame("frame-0", "number")
        menu = run.menu()
        run.shot("one-frame-menu")
        run.check("one frame with the whole card offers the card on its number", menu)
        spot = run.frames()["frame-0"]["number"]
        run.check("the menu sits right under the field in the small frame", menu and 0 <= menu["top"] - spot["y"] <= 40 and abs(menu["left"] + 20 - spot["x"]) <= 30, (menu, spot))
        if firefox:
            words = run.messages["cardFrame"]["message"].replace("$SITE$", f"localhost:{PORT}").replace("$PAGE$", f"127.0.0.1:{PORT}")
            run.check("the menu names the frame's site and the page", run.system(ROW)["frame"] == words, run.system(ROW))
        run.pick()
        read = lambda: [digits(run.value("frame-0", name)) for name in ("number", "expiry", "code", "postal")]
        run.check("the number, and the expiry, the code and the postal code that slide in later, are filled", run.filled(read, [NUMBER, "0829", "123", "10115"]), read())

    def narrow():
        run.payment("narrow")
        run.click_frame("frame-0", "number")
        run.pick()
        read = lambda: [digits(run.value("frame-0", name)) for name in ("number", "expiry", "code")]
        run.check("fields one pixel wide until the number is complete are filled once they open", run.filled(read, [NUMBER, "0829", "123"]), read())

    def split():
        run.payment("holder,number,expiry,code")
        run.click_frame("frame-2", "expiry")
        run.check("a frame per field offers the card on any of them", run.menu())
        run.pick()
        read = lambda: [run.value("frame-0", "holder"), digits(run.value("frame-1", "number")), digits(run.value("frame-2", "expiry")), digits(run.value("frame-3", "code"))]
        run.check("one choice fills every frame of the provider", run.filled(read, ["Alex Doe", NUMBER, "0829", "123"]), read())
        decoys = [spot["value"] for frame in run.frames().values() for name, spot in frame.items() if name.startswith("decoy")]
        run.check("the provider's hidden helper fields stay empty", decoys and not any(decoys), decoys)

    def several():
        run.payment("one,narrow,number,expiry,code,number,expiry,code")
        run.click_frame("frame-0", "number")
        run.pick()
        read = lambda: [digits(run.value("frame-0", name)) for name in ("number", "expiry", "code")]
        run.check("of several payment forms the clicked one is filled", run.filled(read, [NUMBER, "0829", "123"]), read())
        time.sleep(4.5)
        others = {frame: spots for frame, spots in run.frames().items() if frame != "frame-0" and any(spot["value"] for spot in spots.values())}
        run.check("and the others stay empty", not others, others)

    def worded():
        run.payment("worded")
        run.click_frame("frame-0", "number")
        run.pick()
        read = lambda: [digits(run.value("frame-0", name)) for name in ("number", "expiry", "code")]
        run.check("fields named only by their words are filled", run.filled(read, [NUMBER, "0829", "123"]), read())
        run.payment("worded-number,worded-expiry,worded-code")
        run.click_frame("frame-2", "code")
        run.check("a security code alone in its frame is known by its neighbours", run.menu())
        run.pick()
        read = lambda: [digits(run.value(f"frame-{index}", name)) for index, name in enumerate(("number", "expiry", "code"))]
        run.check("and all three are filled", run.filled(read, [NUMBER, "0829", "123"]), read())

    def nested():
        run.payment("nest:foreign", "number,expiry,code")
        run.click_frame("frame-0/frame-0", "number")
        menu = run.menu()
        spot = run.frames()["frame-0/frame-0"]["number"]
        run.check("the menu finds a frame inside a frame", menu and 0 <= menu["top"] - spot["y"] <= 40 and abs(menu["left"] + 20 - spot["x"]) <= 30, (menu, spot))
        run.pick()
        read = lambda: [digits(run.value(f"frame-0/frame-{index}", name)) for index, name in enumerate(("number", "expiry", "code"))]
        run.check("nested provider frames are filled", run.filled(read, [NUMBER, "0829", "123"]), read())

    def foreign():
        run.payment("number,expiry,code:foreign,code:provider:unseen,nest:foreign", "code")
        run.click_frame("frame-0", "number")
        run.pick()
        read = lambda: [digits(run.value("frame-0", "number")), digits(run.value("frame-1", "expiry"))]
        run.check("the clicked provider is filled", run.filled(read, [NUMBER, "0829"]), read())
        time.sleep(4.5)
        others = [run.value("frame-2", "code"), run.value("frame-3", "code"), run.value("frame-4/frame-0", "code")]
        run.check("another site's frame, a hidden frame and the provider's frame inside another site's frame stay empty", others == ["", "", ""], others)

    def untouched():
        run.payment("one")
        time.sleep(1.5)
        run.check("nothing opens before a click", run.b.menu() is None)
        run.click_frame("frame-0", "number")
        run.menu()
        run.key_in("frame-0", "Escape")
        time.sleep(0.8)
        run.check("Escape in the frame closes the menu", run.b.menu() is None)
        run.key_in("frame-0", "ArrowDown")
        run.check("an arrow key opens it again", run.menu())
        run.key_in("frame-0", "ArrowDown")
        time.sleep(0.5)
        run.key_in("frame-0", "Enter")
        run.check("and Enter fills the card", run.filled(lambda: digits(run.value("frame-0", "number")), NUMBER), run.frames())

    def typing():
        run.payment("narrow")
        run.click_frame("frame-0", "number")
        run.menu()
        run.type_in("frame-0", "5")
        time.sleep(0.8)
        run.check("typing closes the menu and stays", run.b.menu() is None and digits(run.value("frame-0", "number")) == "5", run.frames())

    def by_hand():
        run.payment("stubborn")
        run.click_frame("frame-0", "number")
        run.pick()
        explained("by_hand")
        time.sleep(2.5)
        run.check("a frame that refuses the number keeps the menu open", run.b.menu())
        if firefox:
            told = explained("by_hand")
            view = run.system(ROW)
            run.check("with a button to copy each value", told and list(view["copies"]) == ["number", "expiry", "code"], view)
            menu = run.b.menu()
            x, y = view["copies"]["number"]
            run.shot("by-hand")
            run.b.click(menu["left"] + x, menu["top"] + y)
            hint = wait("the outcome", lambda: run.system(ROW)["hint"])
            run.check("which says that the number was copied", hint.startswith(run.messages["copiedCardNumber"]["message"]), hint)

    def late_page():
        run.b.open(f"{SITE}/latecard.html")
        run.click("number")
        run.check("a lone card number without autocomplete offers the card", run.menu())
        run.pick()
        wanted = {"number": NUMBER, "expiry": "08/29", "code": "123"}
        run.check("fields the page shows after the number are filled too", run.filled(run.values, wanted), run.values())

    def steal():
        run.b.open(f"{SITE}/steal.html")
        run.click("number")
        run.pick()
        run.check("the visible number is filled", run.filled(lambda: run.values()["number"], NUMBER))
        time.sleep(4.5)
        others = {name: value for name, value in run.values().items() if name != "number" and value}
        run.check("fields the page hides get nothing", not others, others)

    drop_cards()
    try:
        for name, group in [("no card", no_card), ("hosted", hosted), ("next page", next_page), ("locked", locked), ("one frame", one_frame), ("narrow", narrow), ("split", split), ("several forms", several), ("worded", worded), ("nested", nested),
                            ("foreign", foreign), ("keyboard", untouched), ("typing", typing), ("by hand", by_hand), ("late page", late_page), ("steal", steal)]:
            if not run.only or name in run.only:
                if not cards:
                    add_card()
                run.guarded(name, group)
    finally:
        run.desk.call({"op": "unlock", "password": run.password})
        drop_cards()


def main():
    parser = argparse.ArgumentParser(description="Fill saved cards in the payment forms and frames that providers use")
    parser.add_argument("--browser", choices=["firefox", "brave"], required=True)
    parser.add_argument("--host", required=True)
    parser.add_argument("--extension", required=True)
    parser.add_argument("--socket", default=os.environ.get("TESSERA_SOCKET", "/run/tessera/tessera.sock"))
    parser.add_argument("--password", default="correct horse battery")
    parser.add_argument("--shots")
    parser.add_argument("--only", action="append")
    arguments = parser.parse_args()
    shots = pathlib.Path(arguments.shots) if arguments.shots else None
    if shots:
        shots.mkdir(parents=True, exist_ok=True)
    messages = json.loads((pathlib.Path(arguments.extension) / "_locales/en/messages.json").read_text())
    desk = Daemon(arguments.socket)
    desk.call({"op": "unlock", "password": arguments.password})
    pages = pathlib.Path(__file__).resolve().parent / "pages"
    servers = [http.server.ThreadingHTTPServer((address, PORT), functools.partial(Quiet, directory=str(pages))) for address in ("127.0.0.1", "127.0.0.3")]
    for server in servers:
        threading.Thread(target=server.serve_forever, daemon=True).start()
    profile = tempfile.TemporaryDirectory(prefix="tessera-cards-")
    written = []
    process = None
    try:
        if arguments.browser == "firefox":
            written = install_manifests(arguments.host)
            firefox_profile(pathlib.Path(profile.name), 2832, False, "en-US", 1.0)
            process = subprocess.Popen(
                ["firefox", "--headless", "--marionette", "--remote-allow-system-access", "--no-remote", "--profile", profile.name, "about:blank"],
                stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, env={**os.environ, "TESSERA_SOCKET": arguments.socket, "MOZ_HEADLESS": "1", "MOZ_HEADLESS_WIDTH": "1280", "MOZ_HEADLESS_HEIGHT": "860"})
            m = Marionette(2832)
            m.call("WebDriver:NewSession", capabilities={})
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
            process = subprocess.Popen(
                ["brave-browser", "--remote-debugging-port=9333", "--remote-allow-origins=*", f"--user-data-dir={profile.name}", f"--load-extension={arguments.extension}",
                 "--no-first-run", "--no-default-browser-check", "--password-store=basic", "--window-size=1280,860", "about:blank"],
                stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, env={**os.environ, "TESSERA_SOCKET": arguments.socket})
            browser = Chromium(9333)
            wait("the DevTools port", devtools_ready, 30)
            popup = json.loads(urllib.request.urlopen(urllib.request.Request(f"http://127.0.0.1:9333/json/new?chrome-extension://{CHROMIUM_ID}/popup.html", method="PUT"), timeout=10).read())
            pending = wait("the pairing request", lambda: desk.call({"op": "browser-pending"}) or None, 20)
            desk.call({"op": "browser-answer", "code": pending[0]["code"], "allow": True})
            time.sleep(2)
            urllib.request.urlopen(f"http://127.0.0.1:9333/json/close/{popup['id']}", timeout=10).read()
            time.sleep(1)
            browser.attach()
        run = Run(browser, desk, arguments.password, shots, arguments.browser, messages)
        run.only = arguments.only
        checks(run)
    finally:
        if arguments.browser == "brave" and devtools_ready():
            WebSocket(json.loads(devtools_ready())["webSocketDebuggerUrl"]).send(json.dumps({"id": 1, "method": "Browser.close"}))
        if process:
            process.terminate()
            process.wait(timeout=30)
        profile.cleanup()
        for path in written:
            path.unlink()
        desk.close()
        for server in servers:
            server.shutdown()
    print(f"{sum(run.checks)} of {len(run.checks)} checks passed")
    raise SystemExit(0 if all(run.checks) else 1)


if __name__ == "__main__":
    main()
