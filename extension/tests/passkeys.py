#!/usr/bin/env python3
import argparse
import base64
import functools
import http.server
import json
import os
import pathlib
import secrets
import subprocess
import tempfile
import threading
import time
import urllib.request

from fido2.server import Fido2Server
from fido2.webauthn import AttestedCredentialData, PublicKeyCredentialRpEntity, PublicKeyCredentialUserEntity, ResidentKeyRequirement, UserVerificationRequirement

from e2e import Daemon, Marionette, firefox_profile, install_manifests, wait
from real_sites import CHROMIUM_ID, Chromium, Firefox, WebSocket, devtools_ready, pair_firefox

PORT = 8790
SITE = f"http://localhost:{PORT}"
ALICE = "alice@example.com"
BOB = "bob@example.com"
CAROL = "carol@example.com"
DAVE = "dave@example.com"
OTHER = f"http://127.0.0.1:{PORT}"
SHEET = (
    "const frame = document.querySelector('tessera-passkey')?.openOrClosedShadowRoot?.querySelector('iframe');"
    "if (!frame) return null; const outer = frame.getBoundingClientRect();"
    "const box = (node) => { if (!node || node.hidden || !node.isConnected) return null; const r = node.getBoundingClientRect(); if (!r.width) return null;"
    " return {x: outer.left + r.left + r.width / 2, y: outer.top + r.top + r.height / 2}; };"
    "const page = frame.contentDocument; if (!page || page.readyState !== 'complete' || !page.getElementById('state')) return {loading: true};"
    "const heading = page.getElementById('heading'); const state = page.getElementById('state'); const list = page.getElementById('list');"
    "return {heading: heading.hidden ? '' : heading.textContent, detail: page.getElementById('detail').hidden ? '' : page.getElementById('detail').textContent,"
    " state: state.hidden ? '' : state.dataset.state, text: state.hidden ? '' : state.innerText, site: page.getElementById('site').textContent,"
    " rows: list.hidden ? [] : [...list.querySelectorAll('.row')].map((row) => ({title: row.querySelector('.title').textContent, subtitle: row.querySelector('.subtitle').textContent, at: box(row)})),"
    " save: box(page.getElementById('save')), device: box(page.getElementById('device')), cancel: box(page.getElementById('cancel')), unlock: box(page.getElementById('unlock')),"
    " cancelText: page.getElementById('cancel').textContent, focused: page.activeElement?.id ?? ''};"
)
MENU = (
    "const frame = document.querySelector('tessera-inline')?.openOrClosedShadowRoot?.querySelector('iframe'); if (!frame) return null;"
    "const outer = frame.getBoundingClientRect(); const page = frame.contentDocument; if (!page || page.readyState !== 'complete') return null;"
    "return [...page.querySelectorAll('#list:not([hidden]) .row')].map((row) => { const r = row.getBoundingClientRect();"
    " return {title: row.querySelector('.title').textContent, subtitle: row.querySelector('.subtitle').textContent, x: outer.left + r.left + 60, y: outer.top + r.top + r.height / 2}; });"
)

GAPS = (
    "const page = document.querySelector('tessera-inline').openOrClosedShadowRoot.querySelector('iframe').contentDocument;"
    "const row = [...page.querySelectorAll('#list .row')].at(-1).getBoundingClientRect(); const body = page.body.getBoundingClientRect();"
    "return [row.left - body.left, body.right - row.right, body.bottom - row.bottom].map(Math.round);"
)


def encode(data):
    return base64.urlsafe_b64encode(data).rstrip(b"=").decode()


def decode(text):
    return base64.urlsafe_b64decode(text + "=" * (-len(text) % 4))


class RelyingParty:
    def __init__(self):
        self.server = Fido2Server(PublicKeyCredentialRpEntity(name="Passkey test site", id="localhost"))
        self.users = {}
        self.credentials = []
        self.pending = {}
        self.lock = threading.Lock()

    def answer(self, path, body):
        with self.lock:
            if path == "/register/begin":
                name = body["username"]
                handle = self.users.setdefault(name, secrets.token_bytes(16))
                mine = [credential for owner, credential in self.credentials if owner == name]
                options, state = self.server.register_begin(
                    PublicKeyCredentialUserEntity(name=name, id=handle, display_name=name),
                    [] if body.get("again") else mine,
                    resident_key_requirement=ResidentKeyRequirement.DISCOURAGED if body.get("second_step") else ResidentKeyRequirement.REQUIRED,
                    user_verification=UserVerificationRequirement.PREFERRED,
                )
                self.pending[state["challenge"]] = (state, name)
                return dict(options)
            if path == "/register/complete":
                state, name = self.pending.pop(self.challenge(body))
                data = self.server.register_complete(state, body)
                self.credentials.append((name, data.credential_data))
                return {"ok": True, "user": name}
            if path == "/authenticate/begin":
                named = [credential for owner, credential in self.credentials if owner == body.get("username")]
                options, state = self.server.authenticate_begin(named or None, user_verification=UserVerificationRequirement.PREFERRED)
                self.pending[state["challenge"]] = (state, None)
                return dict(options)
            if path == "/authenticate/complete":
                state, _ = self.pending.pop(self.challenge(body))
                owner = next(name for name, credential in self.credentials if encode(credential.credential_id) == body["rawId"])
                self.server.authenticate_complete(state, [credential for _, credential in self.credentials], body)
                if decode(body["response"]["userHandle"]) != self.users[owner]:
                    return {"ok": False, "error": "the user handle belongs to someone else"}
                client = json.loads(decode(body["response"]["clientDataJSON"]))
                return {"ok": True, "user": owner, "top": client.get("topOrigin") if client.get("crossOrigin") else None}
        raise KeyError(path)

    def challenge(self, body):
        return json.loads(decode(body["response"]["clientDataJSON"]))["challenge"]


def handler(party, pages):
    class Handler(http.server.SimpleHTTPRequestHandler):
        def __init__(self, *args, **kwargs):
            super().__init__(*args, directory=str(pages), **kwargs)

        def log_message(self, *args):
            pass

        def do_POST(self):
            body = json.loads(self.rfile.read(int(self.headers["Content-Length"])) or b"{}")
            try:
                reply = party.answer(self.path, body)
            except Exception as error:
                reply = {"ok": False, "error": f"{type(error).__name__}: {error}"}
            data = json.dumps(reply).encode()
            self.send_response(200)
            self.send_header("Content-Type", "application/json")
            self.send_header("Content-Length", str(len(data)))
            self.end_headers()
            self.wfile.write(data)

    return Handler


class Run:
    def __init__(self, browser, desk, password, shots, label, messages=None):
        self.messages = messages or {}
        self.browser = browser
        self.desk = desk
        self.password = password
        self.shots = shots
        self.label = label
        self.checks = []

    def check(self, name, condition, detail=""):
        self.checks.append((name, bool(condition)))
        print(("ok    " if condition else "FAIL  ") + f"{self.label}: {name}" + (f" ({detail})" if detail and not condition else ""), flush=True)

    def guarded(self, name, run):
        try:
            run()
        except Exception as error:
            self.check(name, False, repr(error)[:300])
            self.shot(f"failed-{name.replace(' ', '-')}")

    def text(self, key, value=""):
        return self.messages[key]["message"].replace("$VALUE$", value)

    def shot(self, name):
        if self.shots:
            time.sleep(0.4)
            self.browser.shot(self.shots / f"{self.label}-{name}.png")

    def status(self, wanted=None, seconds=15):
        def read():
            state = self.browser.run("const node = document.getElementById('status'); return node ? {state: node.dataset.state, text: node.textContent} : null;")
            return state if state and (wanted is None or state["state"] in wanted) else None
        return wait(f"the page status {wanted}", read, seconds)

    def frame_press(self, element):
        spot = wait("the frame to load", lambda: self.browser.run(
            "const frame = document.getElementById('frame'); const spots = window.frameSpots; if (!spots) return null; const r = frame.getBoundingClientRect();"
            f"return {{x: r.left + frame.clientLeft + spots['{element}'].x, y: r.top + frame.clientTop + spots['{element}'].y}};"))
        self.browser.click(spot["x"], spot["y"])

    def sheet_shown(self):
        return bool(self.browser.run("return Boolean(document.querySelector('tessera-passkey'));"))

    def press(self, element):
        spot = self.browser.run(f"const node = document.getElementById('{element}'); const r = node.getBoundingClientRect(); return {{x: r.left + r.width / 2, y: r.top + r.height / 2}};")
        self.browser.click(spot["x"], spot["y"])

    def passkeys(self):
        found = []
        for entry in self.desk.call({"op": "list"}):
            item = self.desk.call({"op": "item", "id": entry["id"]})
            values = {field["name"]: field["value"] for field in item["fields"]}
            if values.get("passkey.rp"):
                found.append((entry["title"], values.get("username"), values["passkey.rp"], values.get("passkey.name")))
        return sorted(found)


class FirefoxRun(Run):
    def frame_press(self, element):
        m = self.browser.m
        m.context("content")
        wait("the frame to load", lambda: self.browser.run("return Boolean(window.frameSpots);"))
        m.call("WebDriver:SwitchToFrame", element=m.find("#frame"))
        try:
            found = m.find(f"#{element}")
            m.call("WebDriver:ElementClick", id=found.get("element-6066-11e4-a52e-4f735466cecf") if isinstance(found, dict) else found)
        finally:
            m.call("WebDriver:SwitchToParentFrame")

    def sheet(self, ready=lambda view: True, seconds=15):
        def read():
            self.browser.m.context("content")
            view = self.browser.m.call("WebDriver:ExecuteScript", script=SHEET, args=[], sandbox="system")["value"]
            return view if view and not view.get("loading") and ready(view) else None
        return wait("the passkey sheet", read, seconds)

    def no_sheet(self):
        time.sleep(1.0)
        self.browser.m.context("content")
        return self.browser.m.call("WebDriver:ExecuteScript", script=SHEET, args=[], sandbox="system")["value"] is None

    def menu(self):
        def read():
            self.browser.m.context("content")
            return self.browser.m.call("WebDriver:ExecuteScript", script=MENU, args=[], sandbox="system")["value"] or None
        return wait("the inline menu rows", read)

    def tap(self, spot):
        time.sleep(0.6)
        self.browser.click(spot["x"], spot["y"])


def firefox_checks(run):
    b = run.browser

    def foreign():
        b.open(SITE + "/passkeys.html")
        run.press("foreign")
        state = run.status({"error", "signed-in"})
        run.check("a page cannot ask for another site's passkeys", state["text"].startswith("SecurityError"), state)
        run.check("and no sheet opens for it", run.no_sheet())

    def create():
        b.open(SITE + "/passkeys.html")
        run.press("username")
        b.type(ALICE)
        b.key("Escape")
        run.press("create")
        view = run.sheet(lambda view: view["heading"])
        run.shot("create-sheet")
        run.check("Create a passkey opens Tessera's sheet", view["heading"] == run.text("passkeySaveTitle") and ALICE in view["detail"] and view["site"] == "localhost", view)
        run.check("the sheet offers the security key and focuses Save", view["device"] and view["cancel"] and view["focused"] == "save", view)
        run.tap(view["save"])
        state = run.status({"registered", "rejected", "error"})
        run.check("the relying party verifies the new passkey", state == {"state": "registered", "text": f"registered {ALICE}"}, state)
        view = run.sheet(lambda view: view["state"] == "passkey_saved")
        run.shot("create-saved")
        run.check("the sheet says where the passkey went", run.text("passkeyCreated", "Localhost") in view["text"], view)
        run.check("the vault holds the passkey in a new login", run.passkeys() == [("Localhost", ALICE, "localhost", ALICE)], run.passkeys())
        run.check("the sheet closes by itself", wait("the sheet to close", lambda: run.no_sheet(), 8))

    def sign_in():
        b.open(SITE + "/passkeys.html")
        run.press("signin")
        view = run.sheet(lambda view: view["rows"])
        run.shot("signin-sheet")
        run.check("a sign-in row names the entry first and the account under it", [(row["title"], row["subtitle"]) for row in view["rows"]] == [("Localhost", ALICE)], view)
        run.tap(view["rows"][0]["at"])
        state = run.status({"signed-in", "rejected", "error"})
        run.check("the relying party verifies the signature", state["text"] == f"signed in as {ALICE}", state)
        run.check("the sheet closes after signing in", run.no_sheet())

    def keyboard():
        b.open(SITE + "/passkeys.html")
        run.press("signin")
        run.sheet(lambda view: view["rows"] and view["focused"] == "list")
        time.sleep(0.6)
        b.key("Enter")
        state = run.status({"signed-in", "rejected", "error"})
        run.check("Enter on the focused list signs in", state["text"] == f"signed in as {ALICE}", state)
        run.press("signin")
        run.sheet(lambda view: view["rows"])
        b.key("Escape")
        state = run.status({"signed-in", "error"})
        run.check("Escape cancels with NotAllowedError", state["text"].startswith("NotAllowedError"), state)

    def cancel():
        b.open(SITE + "/passkeys.html")
        run.press("signin")
        view = run.sheet(lambda view: view["rows"])
        run.tap(view["cancel"])
        state = run.status({"signed-in", "error"})
        run.check("Cancel gives the page NotAllowedError", state["text"].startswith("NotAllowedError"), state)

    def security_key():
        b.open(SITE + "/passkeys.html?timeout=2000")
        run.press("signin")
        view = run.sheet(lambda view: view["rows"])
        run.tap(view["device"])
        state = run.status({"signed-in", "error"}, 30)
        native = state["text"].startswith("NotAllowedError") and not state["text"].endswith("The operation either timed out or was not allowed.")
        run.check("Use a security key hands the request to Firefox itself", run.no_sheet() and native, state)

    def exists():
        b.open(SITE + "/passkeys.html")
        run.press("username")
        b.type(ALICE)
        b.key("Escape")
        run.press("create")
        view = run.sheet(lambda view: view["save"])
        run.tap(view["save"])
        view = run.sheet(lambda view: view["state"] == "invalid_state")
        run.shot("create-exists")
        state = run.status({"registered", "error", "rejected"})
        run.check("a second passkey for an excluded account is refused", state["text"].startswith("InvalidStateError"), state)
        run.check("the refusal is explained and closes", run.text("passkeyExistsTitle") in view["text"] and view["cancelText"] == run.text("passkeyClose"), view)
        run.check("nothing new was saved", len(run.passkeys()) == 1, run.passkeys())
        run.tap(view["cancel"])

    def second_account():
        b.open(SITE + "/passkeys.html")
        run.press("username")
        b.type(BOB)
        b.key("Escape")
        run.press("create")
        view = run.sheet(lambda view: view["save"])
        run.tap(view["save"])
        state = run.status({"registered", "error", "rejected"})
        run.check("another account gets its own passkey", state["text"] == f"registered {BOB}", state)
        run.check("in its own login", [row[1] for row in run.passkeys()] == [ALICE, BOB], run.passkeys())
        b.open(SITE + "/passkeys.html")
        run.press("signin")
        view = run.sheet(lambda view: len(view["rows"]) == 2)
        run.shot("signin-two")
        run.check("two accounts of one site differ by their account line", sorted(row["subtitle"] for row in view["rows"]) == [ALICE, BOB], view)
        bob = next(row for row in view["rows"] if row["subtitle"] == BOB)
        run.tap(bob["at"])
        state = run.status({"signed-in", "error", "rejected"})
        run.check("the chosen account signs in", state["text"] == f"signed in as {BOB}", state)

    def locked():
        run.desk.call({"op": "lock"})
        b.open(SITE + "/passkeys.html")
        run.press("signin")
        view = run.sheet(lambda view: view["state"] == "passkey_locked")
        run.shot("signin-locked")
        run.check("a locked Tessera offers Unlock in the sheet", view["unlock"] and run.text("unlock") in view["text"], view)
        run.desk.call({"op": "unlock", "password": run.password})
        view = run.sheet(lambda view: view["rows"], 20)
        run.check("the passkeys appear by themselves after unlocking", len(view["rows"]) == 2, view)
        run.tap(view["rows"][0]["at"])
        state = run.status({"signed-in", "error", "rejected"})
        run.check("and sign in", state["state"] == "signed-in", state)

    def covered():
        b.open(SITE + "/passkeys.html")
        run.press("signin")
        view = run.sheet(lambda view: view["rows"])
        b.run("document.querySelector('tessera-passkey').style.opacity = '0.4'; return true;")
        opacity = b.run("return getComputedStyle(document.querySelector('tessera-passkey')).opacity;")
        run.check("a page cannot make the sheet see-through", opacity == "1", opacity)
        b.run("const cover = document.createElement('div'); cover.id = 'cover'; cover.popover = 'manual';"
              "cover.style.cssText = 'position: fixed; inset: 0; margin: 0; width: 100vw; height: 100vh; border: 0; padding: 0; background: transparent;';"
              "document.body.append(cover); cover.showPopover(); return true;")
        run.tap(view["rows"][0]["at"])
        time.sleep(1.5)
        run.shot("signin-covered")
        run.check("a sheet the page laid something over signs nothing", run.status()["state"] == "busy", run.status())
        b.run("document.getElementById('cover').remove(); return true;")
        view = run.sheet(lambda view: view["rows"], 10)
        run.tap(view["rows"][0]["at"])
        state = run.status({"signed-in", "error", "rejected"})
        run.check("once nothing covers it it signs in", state["state"] == "signed-in", state)

    def conditional():
        b.open(SITE + "/passkeys.html?conditional")
        run.status({"waiting"})
        run.press("username")
        rows = run.menu()
        run.shot("conditional-menu")
        marked = {run.text("passkeyRow", ALICE), run.text("passkeyRow", BOB)}
        passkey_rows = [row for row in rows if row["subtitle"] in marked]
        run.check("passkey autofill lists the passkeys in Tessera's menu", len(passkey_rows) == 2, rows)
        alice = next(row for row in passkey_rows if row["subtitle"] == run.text("passkeyRow", ALICE))
        run.tap(alice)
        state = run.status({"signed-in", "error", "rejected"})
        run.check("choosing one signs in without another dialog", state["text"] == f"signed in as {ALICE}", state)
        run.check("and fills nothing into the field", b.run("return document.getElementById('username').value;") == "", "")

    def late_conditional():
        plain = "plain@example.com"
        run.desk.call({"op": "create", "kind": "login", "fields": [{"name": "title", "value": "Plain login"}, {"name": "username", "value": plain}, {"name": "password", "value": "not-a-real-password-1"}, {"name": "urls", "value": SITE}]})
        b.open(SITE + "/passkeys.html?conditional=6000")
        run.press("username")
        before = run.menu()
        marked = {run.text("passkeyRow", ALICE), run.text("passkeyRow", BOB)}
        run.check("a menu opened before the page asks lists plain logins", [row["subtitle"] for row in before] == [plain], before)
        run.browser.m.context("content")
        gaps = run.browser.m.call("WebDriver:ExecuteScript", script=GAPS, args=[], sandbox="system")["value"]
        run.shot("one-login-menu")
        run.check("a menu with one login has the same margin on its sides and below", gaps and max(gaps) - min(gaps) <= 1, gaps)
        run.status({"waiting"})
        after = wait("the passkeys in the open menu", lambda: marked <= {row["subtitle"] for row in run.menu()} and run.menu(), 6)
        run.shot("late-conditional-menu")
        run.tap(next(row for row in after if row["subtitle"] == run.text("passkeyRow", ALICE)))
        state = run.status({"signed-in", "error", "rejected"})
        run.check("the open menu picks up the passkeys and signs in", state["text"] == f"signed in as {ALICE}", state)

    def second_step():
        b.open(SITE + "/passkeys.html?second")
        run.press("username")
        b.type(CAROL)
        b.key("Escape")
        run.press("create")
        view = run.sheet(lambda view: view["save"])
        run.shot("create-second-step")
        run.check("the save sheet says a second-step key is only for the second step", view["detail"].startswith(run.text("passkeySaveSecondStepBody", CAROL)), view)
        run.tap(view["save"])
        state = run.status({"registered", "rejected", "error"})
        run.check("the relying party accepts the second-step key", state["text"] == f"registered {CAROL}", state)
        b.open(SITE + "/passkeys.html")
        run.press("signin")
        view = run.sheet(lambda view: view["rows"])
        run.check("a sign-in without a list never offers a second-step key", CAROL not in " ".join(row["subtitle"] for row in view["rows"]), view)
        run.tap(view["cancel"])
        b.open(SITE + f"/passkeys.html?user={CAROL}")
        run.press("signin")
        view = run.sheet(lambda view: view["rows"])
        run.shot("signin-second-step")
        run.check("the second step offers it by name, marked plainly", [row["subtitle"] for row in view["rows"]] == [f"{CAROL} · {run.text('passkeySecondStep')}"], view)
        run.tap(view["rows"][0]["at"])
        state = run.status({"signed-in", "rejected", "error"})
        run.check("and the relying party accepts it", state["text"] == f"signed in as {CAROL}", state)

    def two_keys():
        b.open(SITE + "/passkeys.html?again")
        run.press("username")
        b.type(CAROL)
        b.key("Escape")
        run.press("create")
        view = run.sheet(lambda view: view["save"])
        run.tap(view["save"])
        state = run.status({"registered", "rejected", "error"})
        run.check("a sign-in key for the account of a second-step key is accepted", state["text"] == f"registered {CAROL}", state)
        view = run.sheet(lambda view: view["state"] == "passkey_saved")
        run.check("it joins the entry of the second-step key instead of a new one", run.text("passkeyAdded", "Localhost") in view["text"], view)
        entry = next(found for found in run.desk.call({"op": "list"}) if found.get("username") == CAROL)
        keys = run.desk.call({"op": "item", "id": entry["id"]})["passkeys"]
        run.check("the entry holds both keys", [key["discoverable"] for key in keys] == [False, True], keys)
        b.open(SITE + f"/passkeys.html?user={CAROL}")
        run.press("signin")
        view = run.sheet(lambda view: len(view["rows"]) == 2)
        run.shot("signin-two-keys")
        subtitles = [row["subtitle"] for row in view["rows"]]
        run.check("both keys of the entry are offered, the one used last first", subtitles == [f"{CAROL} · {run.text('passkeySecondStep')}", CAROL], view)
        run.tap(view["rows"][1]["at"])
        state = run.status({"signed-in", "rejected", "error"})
        run.check("the chosen key signs and the site accepts it", state["text"] == f"signed in as {CAROL}", state)
        run.desk.call({"op": "name-passkey", "id": entry["id"], "credential": keys[1]["credential"], "label": "Laptop"})
        run.press("signin")
        view = run.sheet(lambda view: len(view["rows"]) == 2)
        run.shot("signin-two-keys-named")
        subtitles = [row["subtitle"] for row in view["rows"]]
        run.check("the key used last comes first and shows its name", subtitles == [f"{CAROL} · Laptop", f"{CAROL} · {run.text('passkeySecondStep')}"], view)
        time.sleep(0.6)
        b.key("Enter")
        state = run.status({"signed-in", "rejected", "error"})
        run.check("Enter signs in with the preselected key", state["text"] == f"signed in as {CAROL}", state)

    def same_origin_frame():
        b.open(SITE + "/framing.html?src=" + SITE + "/passkeys.html")
        run.frame_press("signin")
        view = run.sheet(lambda view: view["rows"])
        run.shot("frame-same-origin")
        run.check("a frame of the same site opens the sheet of the page, without a frame notice", not view["detail"], view)
        run.tap(view["rows"][0]["at"])
        state = run.status({"signed-in", "rejected", "error"})
        run.check("its sign-in is accepted and is not marked cross-origin", state["state"] == "signed-in" and "frame of" not in state["text"], state)

    def cross_origin_frame():
        b.open(OTHER + "/framing.html?allow=publickey-credentials-get%20*&src=" + SITE + "/passkeys.html%3Ftimeout%3D2000")
        run.frame_press("signin")
        state = run.status({"signed-in", "rejected", "error"}, 30)
        native = state["text"].startswith("NotAllowedError") and not state["text"].endswith("The operation either timed out or was not allowed.")
        run.check("Firefox cannot tell Tessera a frame's permissions, so a frame of another site gets Firefox's own prompt", native and not run.sheet_shown(), state)

    def page_styles():
        for query, what in [("hide-undefined", "a page that hides unknown elements"), ("modal", "a page with an open modal dialog")]:
            b.open(SITE + f"/passkeys.html?{query}")
            run.press("signin")
            view = run.sheet(lambda view: view["rows"])
            run.shot(f"sheet-{query}")
            run.tap(view["rows"][0]["at"])
            state = run.status({"signed-in", "rejected", "error"})
            run.check(f"the sheet stays visible and usable on {what}", state["state"] == "signed-in", state)

    for name, step in [("foreign", foreign), ("create", create), ("sign in", sign_in), ("keyboard", keyboard), ("cancel", cancel), ("security key", security_key),
                       ("exists", exists), ("second account", second_account), ("locked", locked), ("covered", covered), ("conditional", conditional), ("late conditional", late_conditional),
                       ("second step", second_step), ("two keys", two_keys), ("same-origin frame", same_origin_frame), ("cross-origin frame", cross_origin_frame),
                       ("page styles", page_styles)]:
        run.guarded(name, step)


def brave_checks(run):
    b = run.browser

    def flow():
        b.open(SITE + "/passkeys.html")
        run.press("foreign")
        state = run.status({"error", "signed-in"})
        run.check("a page cannot ask for another site's passkeys", state["text"].startswith("SecurityError"), state)
        run.press("username")
        b.type(ALICE)
        b.key("Escape")
        run.press("create")
        time.sleep(2.5)
        run.shot("create-sheet")
        b.key("Enter")
        state = run.status({"registered", "rejected", "error"})
        run.check("Enter on Save creates a passkey the relying party verifies", state["text"] == f"registered {ALICE}", state)
        run.shot("create-saved")
        run.check("the vault holds it", [row[1] for row in run.passkeys()] == [ALICE], run.passkeys())
        b.open(SITE + "/passkeys.html")
        run.press("signin")
        time.sleep(2.5)
        run.shot("signin-sheet")
        b.key("Enter")
        state = run.status({"signed-in", "rejected", "error"})
        run.check("Enter signs in with it", state["text"] == f"signed in as {ALICE}", state)
        run.press("signin")
        time.sleep(2.5)
        b.key("Escape")
        state = run.status({"signed-in", "error"})
        run.check("Escape cancels with NotAllowedError", state["text"].startswith("NotAllowedError"), state)
        b.open(SITE + "/passkeys.html?conditional")
        run.status({"waiting"})
        b.field = "document.getElementById('username')"
        run.press("username")
        menu = wait("the inline menu", b.menu)
        time.sleep(1.2)
        run.shot("conditional-menu")
        b.click(menu["left"] + 60, menu["top"] + 40 + 23)
        state = run.status({"signed-in", "error", "rejected"})
        run.check("passkey autofill from Tessera's menu signs in", state["text"] == f"signed in as {ALICE}", state)

    def frames():
        b.open(SITE + "/framing.html?src=" + SITE + "/passkeys.html")
        run.frame_press("signin")
        wait("the sheet in the page", run.sheet_shown)
        time.sleep(2.5)
        run.shot("frame-same-origin")
        b.key("Enter")
        state = run.status({"signed-in", "rejected", "error"})
        run.check("a frame of the same site signs in through the page's sheet", state["text"] == f"signed in as {ALICE}", state)
        b.open(OTHER + "/framing.html?allow=publickey-credentials-get%20*&src=" + SITE + "/passkeys.html")
        run.frame_press("signin")
        wait("the sheet in the page", run.sheet_shown)
        time.sleep(2.5)
        run.shot("frame-cross-origin")
        b.key("Enter")
        state = run.status({"signed-in", "rejected", "error"})
        run.check("a frame of another site allowed by the page signs in, marked cross-origin with the page as top origin", state["text"] == f"signed in as {ALICE} from a frame of {OTHER}", state)
        b.open(OTHER + "/framing.html?src=" + SITE + "/passkeys.html%3Ftimeout%3D2000")
        run.frame_press("signin")
        state = run.status({"signed-in", "rejected", "error"}, 30)
        run.check("a frame of another site the page did not allow gets no Tessera sheet", state["state"] == "error" and not run.sheet_shown(), state)

    def native_shape():
        b.call("WebAuthn.enable")
        b.call("WebAuthn.addVirtualAuthenticator", options={"protocol": "ctap2", "transport": "internal", "hasResidentKey": True, "hasUserVerification": True, "isUserVerified": True, "automaticPresenceSimulation": True})
        shapes = lambda: b.run("return window.shapes;")

        def answered(native, wanted, ready):
            wait("the sheet in the page", run.sheet_shown)
            time.sleep(2.5)
            if native:
                b.key("Tab")
            b.key("Enter")
            state = run.status(ready, 30)
            run.check(f"{'the browser' if native else 'Tessera'}: {wanted}", state["text"] == wanted, state)
            return shapes()[-1]

        def made(native):
            b.open(SITE + "/passkeys.html")
            run.press("username")
            b.type(DAVE)
            b.key("Escape")
            run.press("create")
            return answered(native, f"registered {DAVE}", {"registered", "rejected", "error"})

        def signed(native):
            b.open(SITE + f"/passkeys.html?user={DAVE}")
            run.press("signin")
            return answered(native, f"signed in as {DAVE}", {"signed-in", "rejected", "error"})

        for what, ours, theirs in [("registration", made(False), made(True)), ("sign-in", signed(False), signed(True))]:
            differs = {key: (ours[key], theirs[key]) for key in theirs if ours.get(key) != theirs[key]}
            print(f"note  {what} differs from a native credential in: {differs}", flush=True)
            run.check(f"a {what} credential reads like the browser's own", not differs, differs)

    def page_styles():
        for query, what in [("hide-undefined", "a page that hides unknown elements"), ("modal", "a page with an open modal dialog")]:
            b.open(SITE + f"/passkeys.html?{query}")
            run.press("signin")
            wait("the sheet in the page", run.sheet_shown)
            time.sleep(2.5)
            run.shot(f"sheet-{query}")
            b.key("Enter")
            state = run.status({"signed-in", "rejected", "error"})
            run.check(f"the sheet stays visible and usable on {what}", state["state"] == "signed-in", state)

    def related_origins():
        targets = json.loads(urllib.request.urlopen("http://127.0.0.1:9333/json", timeout=10).read())
        worker = next(target for target in targets if target["type"] == "service_worker" and target["url"].startswith(f"chrome-extension://{CHROMIUM_ID}/"))
        socket = WebSocket(worker["webSocketDebuggerUrl"])
        counter = [0]

        def evaluate(script):
            counter[0] += 1
            socket.send(json.dumps({"id": counter[0], "method": "Runtime.evaluate", "params": {"expression": script, "awaitPromise": True, "returnByValue": True}}))
            while True:
                reply = json.loads(socket.receive())
                if reply.get("id") == counter[0]:
                    return reply["result"]["result"].get("value")

        run.check("Chromium reads related origins as it does itself", evaluate("PASSKEY_RELATED_ORIGINS") is True)
        refused = ["192.168.1.1", "10.0.0.1", "localhost", "router", "printer.local", "nas.lan", "box.home.arpa", "intranet.internal", "a..b", "example.com:8443", "EXAMPLE.com"]
        allowed = ["login.microsoft.com", "example.co.uk"]
        verdicts = evaluate(f"JSON.stringify({json.dumps(refused + allowed)}.map((host) => passkeyRelatedHost(host)))")
        run.check("the extension fetches related origins only from real public names, never an address, localhost or a local name",
                  json.loads(verdicts) == [False] * len(refused) + [True] * len(allowed), verdicts)
        script = """(async () => {
          const seen = [];
          const real = globalThis.fetch;
          const answer = (body, type, extra = {}) => new Response(body, { status: 200, headers: { "content-type": type, ...extra } });
          let reply = () => answer('{"origins":["https://login.live.com"]}', "application/json");
          globalThis.fetch = (url, options) => { seen.push({ url, credentials: options.credentials, redirect: options.redirect, referrer: options.referrerPolicy, signal: Boolean(options.signal) }); return Promise.resolve(reply()); };
          const ask = (rpId, origin = "https://login.live.com") => passkeyRelated({ kind: "get", origin, request: JSON.stringify({ rpId, challenge: "c2lnbg" }) });
          const results = {};
          results.listed = await ask("login.microsoft.com");
          results.local = await ask("printer.local");
          results.plain = await ask("login.microsoft.com", "http://login.live.com");
          reply = () => answer("<html></html>", "text/html");
          results.html = await ask("login.microsoft.com");
          reply = () => answer("x".repeat(70000), "application/json");
          results.huge = await ask("login.microsoft.com");
          globalThis.fetch = (url, options) => new Promise((_, fail) => options.signal.addEventListener("abort", () => fail(new DOMException("aborted", "AbortError"))));
          const started = Date.now();
          results.slow = await ask("login.microsoft.com");
          results.waited = Date.now() - started;
          globalThis.fetch = real;
          return JSON.stringify({ seen, results });
        })()"""
        found = json.loads(evaluate(script))
        results, seen = found["results"], found["seen"]
        run.check("a listed site's file is read without cookies, redirects or a referrer", results["listed"] == '{"origins":["https://login.live.com"]}'
                  and seen[0] == {"url": "https://login.microsoft.com/.well-known/webauthn", "credentials": "omit", "redirect": "error", "referrer": "no-referrer", "signal": True}, found)
        run.check("a local name or a page without https never makes a request", len(seen) == 3 and results["local"] is None and results["plain"] is None, found)
        run.check("anything but a small JSON file is ignored", results["html"] is None and results["huge"] is None, found)
        run.check("a silent server is given up after a few seconds", results["slow"] is None and 2500 <= results["waited"] <= 5000, found)

    run.guarded("brave", flow)
    run.guarded("related origins", related_origins)
    run.guarded("brave frames", frames)
    run.guarded("brave page styles", page_styles)
    run.guarded("native shape", native_shape)


def main():
    parser = argparse.ArgumentParser(description="Create and use passkeys through the Tessera extension against a verifying relying party")
    parser.add_argument("--browser", choices=["firefox", "brave"], required=True)
    parser.add_argument("--host", required=True, help="full path of tessera-browser-host")
    parser.add_argument("--extension", required=True, help="the Firefox or Chromium build of the extension")
    parser.add_argument("--socket", required=True)
    parser.add_argument("--password", default="correct horse battery")
    parser.add_argument("--shots", help="save screenshots into this folder")
    parser.add_argument("--dark", action="store_true", help="run with the dark theme")
    parser.add_argument("--language", default="en-US", help="the browser language, for example ru")
    arguments = parser.parse_args()
    folder = {"en-US": "en", "pt-BR": "pt_BR"}.get(arguments.language, arguments.language)
    messages = json.loads((pathlib.Path(arguments.extension) / f"_locales/{folder}/messages.json").read_text())
    shots = pathlib.Path(arguments.shots) if arguments.shots else None
    if shots:
        shots.mkdir(parents=True, exist_ok=True)
    party = RelyingParty()
    server = http.server.ThreadingHTTPServer(("127.0.0.1", PORT), handler(party, pathlib.Path(__file__).resolve().parent / "pages"))
    threading.Thread(target=server.serve_forever, daemon=True).start()
    desk = Daemon(arguments.socket)
    desk.call({"op": "unlock", "password": arguments.password})
    for entry in desk.call({"op": "list"}):
        desk.call({"op": "trash", "id": entry["id"]})
        desk.call({"op": "purge", "id": entry["id"]})
    profile = tempfile.TemporaryDirectory(prefix="tessera-passkeys-")
    written = []
    process = None
    run = None
    try:
        environment = {**os.environ, "TESSERA_SOCKET": arguments.socket}
        if arguments.browser == "firefox":
            written = install_manifests(arguments.host)
            firefox_profile(pathlib.Path(profile.name), 2831, arguments.dark, arguments.language, 1.0)
            process = subprocess.Popen(
                ["firefox", "--headless", "--marionette", "--remote-allow-system-access", "--no-remote", "--profile", profile.name, "about:blank"],
                stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, env={**environment, "MOZ_HEADLESS": "1", "MOZ_HEADLESS_WIDTH": "1280", "MOZ_HEADLESS_HEIGHT": "860"})
            m = Marionette(2831)
            m.call("WebDriver:NewSession", capabilities={})
            langpack = pathlib.Path(f"/usr/lib64/firefox/langpacks/langpack-{arguments.language}@firefox.mozilla.org.xpi")
            if langpack.exists():
                m.call("Addon:Install", path=str(langpack), temporary=True)
                time.sleep(3)
            m.call("Addon:Install", path=arguments.extension, temporary=True)
            time.sleep(2)
            pair_firefox(m, desk)
            run = FirefoxRun(Firefox(m), desk, arguments.password, shots, f"firefox-{arguments.language}{'-dark' if arguments.dark else ''}", messages)
            firefox_checks(run)
        else:
            hosts = pathlib.Path.home() / ".config/BraveSoftware/Brave-Browser/NativeMessagingHosts"
            hosts.mkdir(parents=True, exist_ok=True)
            manifest = hosts / "dev.panzer.tessera.json"
            manifest.write_text(json.dumps({"name": "dev.panzer.tessera", "description": "Tessera browser helper", "path": arguments.host, "type": "stdio", "allowed_origins": [f"chrome-extension://{CHROMIUM_ID}/"]}))
            written = [manifest]
            process = subprocess.Popen(
                ["brave-browser", "--remote-debugging-port=9333", "--remote-allow-origins=*", f"--user-data-dir={profile.name}", f"--load-extension={arguments.extension}",
                 "--no-first-run", "--no-default-browser-check", "--password-store=basic", "--window-size=1280,860", "about:blank"],
                stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, env=environment)
            wait("the DevTools port", devtools_ready, 30)
            popup = json.loads(urllib.request.urlopen(urllib.request.Request(f"http://127.0.0.1:9333/json/new?chrome-extension://{CHROMIUM_ID}/popup.html", method="PUT"), timeout=10).read())
            pending = wait("the pairing request", lambda: desk.call({"op": "browser-pending"}) or None, 20)
            desk.call({"op": "browser-answer", "code": pending[0]["code"], "allow": True})
            time.sleep(2)
            urllib.request.urlopen(f"http://127.0.0.1:9333/json/close/{popup['id']}", timeout=10).read()
            time.sleep(1)
            browser = Chromium(9333)
            browser.attach()
            run = Run(browser, desk, arguments.password, shots, "brave", messages)
            brave_checks(run)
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
        server.shutdown()
    passed = sum(1 for _, ok in run.checks if ok) if run else 0
    total = len(run.checks) if run else 1
    print(f"{passed} of {total} checks passed", flush=True)
    raise SystemExit(0 if run and passed == total else 1)


if __name__ == "__main__":
    main()
