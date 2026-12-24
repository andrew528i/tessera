#!/usr/bin/env python3
import argparse
import os
import pathlib
import secrets
import subprocess
import tempfile
import time

from e2e import Daemon, Marionette, firefox_profile, install_manifests, wait
from passkeys import FirefoxRun
from real_sites import Firefox, pair_firefox


def webauthn_io(run):
    b = run.browser
    user = f"tessera-{secrets.token_hex(4)}"
    text = lambda: b.run("return document.body.innerText;")

    def register():
        b.open("https://webauthn.io/")
        run.press("input-email")
        b.clear()
        b.type(user)
        run.press("register-button")
        view = run.sheet(lambda view: view["save"])
        run.shot("webauthn-io-create")
        run.check("webauthn.io: Register opens Tessera's sheet for the account", user in view["detail"] and view["site"] == "webauthn.io", view)
        run.tap(view["save"])
        wait("webauthn.io to accept the passkey", lambda: "Success" in text(), 20)
        run.shot("webauthn-io-registered")
        run.check("webauthn.io: the site accepts the new passkey", True)
        run.check("webauthn.io: it is saved in a new login", any(row[1] == user and row[2] == "webauthn.io" for row in run.passkeys()), run.passkeys())

    def authenticate():
        b.open("https://webauthn.io/")
        run.press("input-email")
        b.clear()
        b.type(user)
        run.press("login-button")
        view = run.sheet(lambda view: view["rows"])
        run.shot("webauthn-io-signin")
        run.check("webauthn.io: Authenticate lists the passkey", [row["title"] for row in view["rows"]] == [user], view)
        run.tap(view["rows"][0]["at"])
        wait("webauthn.io to sign in", lambda: "logged in" in text().lower(), 20)
        run.shot("webauthn-io-signed-in")
        run.check("webauthn.io: the site signs the user in", True)

    def autofill():
        b.open("https://webauthn.io/")
        run.press("input-email")
        passkey = wait("the passkey in Tessera's menu", lambda: next((row for row in run.menu() if row["subtitle"] == f"Passkey · {user}"), None), 15)
        run.shot("webauthn-io-autofill")
        run.check("webauthn.io: the username field offers the passkey in Tessera's menu", passkey)
        run.tap(passkey)
        wait("webauthn.io to sign in from the menu", lambda: "logged in" in text().lower(), 20)
        run.shot("webauthn-io-autofill-signed-in")
        run.check("webauthn.io: choosing it signs in", True)

    for name, step in [("register", register), ("authenticate", authenticate), ("autofill", autofill)]:
        run.guarded(f"webauthn.io {name}", step)


def button(browser, label):
    return browser.run(
        f"const node = [...document.querySelectorAll('button, a')].find((item) => item.textContent.trim() === {label!r} && item.getBoundingClientRect().width > 0);"
        "if (!node) return null; node.scrollIntoView({block: 'center'}); const r = node.getBoundingClientRect(); return {x: r.left + r.width / 2, y: r.top + r.height / 2};"
    )


def passkeys_io(run):
    b = run.browser
    email = f"tessera-{secrets.token_hex(4)}@example.com"
    text = lambda: b.run("return document.body.innerText;")
    press = lambda label: b.click(**wait(f"the {label} button", lambda: button(b, label), 20))

    def register():
        b.open("https://www.passkeys.io/")
        press("Create account")
        spot = wait("the email field", lambda: b.run("const node = [...document.querySelectorAll('input[type=email]')].find((item) => item.getBoundingClientRect().width > 0);"
                                                      "if (!node) return null; const r = node.getBoundingClientRect(); return {x: r.left + 20, y: r.top + r.height / 2};"), 20)
        typed = lambda: b.run("return [...document.querySelectorAll('input[type=email]')].some((item) => item.value);")
        for _ in range(3):
            time.sleep(1)
            b.click(**spot)
            b.type(email)
            if typed():
                break
        run.check("passkeys.io: the email is typed", typed())
        press("Continue")
        press("Create a passkey")
        view = run.sheet(lambda view: view["save"])
        run.shot("passkeys-io-create")
        run.check("passkeys.io: Create a passkey opens Tessera's sheet", email in view["detail"] and view["site"] == "www.passkeys.io", view)
        run.tap(view["save"])
        wait("passkeys.io to show the new account with its passkey", lambda: "successfully created" in text() and "Passkey-" in text(), 30)
        run.shot("passkeys-io-registered")
        run.check("passkeys.io: the account is created with the Tessera passkey", any(row[1] == email and row[2] == "www.passkeys.io" for row in run.passkeys()), run.passkeys())

    def sign_in():
        press("Sign out")
        press("Sign in with a passkey")
        view = run.sheet(lambda view: view["rows"])
        run.shot("passkeys-io-signin")
        mine = next((row for row in view["rows"] if row["title"] == email), None)
        run.check("passkeys.io: Sign in with a passkey lists it", mine, view)
        run.tap(mine["at"])
        wait("passkeys.io to show the signed-in profile", lambda: email in text() and "Passkey-" in text() and button(b, "Sign out"), 30)
        run.shot("passkeys-io-signed-in")
        run.check("passkeys.io: the site signs the user in", True)

    for name, step in [("register", register), ("sign in", sign_in)]:
        run.guarded(f"passkeys.io {name}", step)


def main():
    parser = argparse.ArgumentParser(description="Register and sign in with a Tessera passkey on public passkey demo sites")
    parser.add_argument("--host", required=True)
    parser.add_argument("--extension", required=True)
    parser.add_argument("--socket", required=True)
    parser.add_argument("--password", default="correct horse battery")
    parser.add_argument("--shots", required=True)
    parser.add_argument("--site", action="append", choices=["webauthn.io", "passkeys.io"], help="check only this site (repeatable)")
    arguments = parser.parse_args()
    arguments.site = arguments.site or ["webauthn.io", "passkeys.io"]
    shots = pathlib.Path(arguments.shots)
    shots.mkdir(parents=True, exist_ok=True)
    desk = Daemon(arguments.socket)
    desk.call({"op": "unlock", "password": arguments.password})
    profile = tempfile.TemporaryDirectory(prefix="tessera-real-passkeys-")
    written = install_manifests(arguments.host)
    firefox_profile(pathlib.Path(profile.name), 2833, False, "en-US", 1.0)
    process = subprocess.Popen(
        ["firefox", "--headless", "--marionette", "--remote-allow-system-access", "--no-remote", "--profile", profile.name, "about:blank"],
        stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, env={**os.environ, "TESSERA_SOCKET": arguments.socket, "MOZ_HEADLESS": "1", "MOZ_HEADLESS_WIDTH": "1280", "MOZ_HEADLESS_HEIGHT": "860"})
    run = None
    try:
        m = Marionette(2833)
        m.call("WebDriver:NewSession", capabilities={"pageLoadStrategy": "eager"})
        m.call("Addon:Install", path=arguments.extension, temporary=True)
        time.sleep(2)
        pair_firefox(m, desk)
        run = FirefoxRun(Firefox(m), desk, arguments.password, shots, "real")
        if "webauthn.io" in arguments.site:
            webauthn_io(run)
        if "passkeys.io" in arguments.site:
            passkeys_io(run)
    finally:
        process.terminate()
        process.wait(timeout=30)
        profile.cleanup()
        for path in written:
            path.unlink()
        desk.close()
    passed = sum(1 for _, ok in run.checks if ok) if run else 0
    print(f"{passed} of {len(run.checks) if run else 1} checks passed", flush=True)


if __name__ == "__main__":
    main()
