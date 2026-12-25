#!/usr/bin/env python3
import argparse
import json
import os
import pathlib
import subprocess
import tempfile
import time
import urllib.request

from e2e import Daemon, Marionette, firefox_profile, install_manifests, wait
from passkeys import MENU, SHEET
from real_sites import CHROMIUM_ID, Chromium, Firefox, WebSocket, devtools_ready, pair_firefox

KEY = "MEECAQAwEwYHKoZIzj0CAQYIKoZIzj0DAQcEJzAlAgEBBCBOjplfAyNTPNJh2qJjZtxrmL6KNwC_GkGejEcf607ijw"
CREDENTIAL = "mmwvWi0bdIdxjNJQPDDWrQ"
ACCOUNT = "tessera-check"
SITES = [
    {"name": "github.com", "url": "https://github.com/login", "button": "Sign in with a passkey", "field": "#login_field"},
    {"name": "google.com", "url": "https://accounts.google.com/signin", "field": "#identifierId"},
    {"name": "microsoft.com", "url": "https://login.live.com/", "field": "input[name=loginfmt], input[type=email]"},
    {"name": "amazon.com", "url": "https://www.amazon.com/ap/signin?openid.pape.max_auth_age=0&openid.return_to=https%3A%2F%2Fwww.amazon.com%2F&openid.identity=http%3A%2F%2Fspecs.openid.net%2Fauth%2F2.0%2Fidentifier_select&openid.assoc_handle=usflex&openid.mode=checkid_setup&openid.claimed_id=http%3A%2F%2Fspecs.openid.net%2Fauth%2F2.0%2Fidentifier_select&openid.ns=http%3A%2F%2Fspecs.openid.net%2Fauth%2F2.0", "field": "#ap_email, input[type=email]"},
    {"name": "paypal.com", "url": "https://www.paypal.com/signin", "field": "#email"},
    {"name": "bitwarden.com", "url": "https://vault.bitwarden.com/#/login", "button": "Log in with passkey", "field": "input[type=email]"},
    {"name": "ebay.com", "url": "https://signin.ebay.com/", "field": "#userid"},
    {"name": "shopify.com", "url": "https://accounts.shopify.com/lookup", "field": "input[type=email]"},
    {"name": "tiktok.com", "url": "https://www.tiktok.com/login/phone-or-email/email", "field": "input[name=username]"},
    {"name": "adobe.com", "url": "https://account.adobe.com/", "field": "input[type=email]"},
]
HOOKS = (
    "if (!window.tesseraProbe) {"
    " window.tesseraProbe = { calls: [], sent: [], errors: [] };"
    " const probe = window.tesseraProbe; const container = navigator.credentials;"
    " for (const kind of ['get', 'create']) { const original = container[kind]; container[kind] = function (options) {"
    "  const key = options?.publicKey ?? {}; probe.calls.push({ kind, mediation: options?.mediation ?? 'optional', rpId: key.rpId ?? key.rp?.id ?? null, allow: (key.allowCredentials ?? []).length });"
    "  return original.call(this, options).catch((error) => { probe.errors.push(`${error.name}: ${error.message}`); throw error; }); }; }"
    " const ours = (body) => typeof body === 'string' && (body.includes('authenticatorData') || body.includes('" + CREDENTIAL + "') || body.includes('clientDataJSON'));"
    " const fetching = window.fetch; window.fetch = function (input, init) { const body = init?.body; if (ours(typeof body === 'string' ? body : body instanceof URLSearchParams ? body.toString() : '')) { probe.sent.push(String(input?.url ?? input)); return Promise.reject(new TypeError('held by the Tessera check')); } return fetching.apply(this, arguments); };"
    " const sending = XMLHttpRequest.prototype.send; XMLHttpRequest.prototype.send = function (body) { if (ours(typeof body === 'string' ? body : body instanceof URLSearchParams ? body.toString() : '')) { probe.sent.push('xhr'); this.abort(); return; } return sending.apply(this, arguments); };"
    " addEventListener('submit', (event) => { const data = new FormData(event.target); if ([...data.values()].some((value) => ours(String(value)))) { probe.sent.push('form'); } event.preventDefault(); event.stopImmediatePropagation(); }, true);"
    "} return true;"
)


def button(browser, label):
    return browser.run(
        f"const node = [...document.querySelectorAll('button, a, [role=button]')].find((item) => item.textContent.trim() === {label!r} && item.getBoundingClientRect().width > 0);"
        "if (!node) return null; node.scrollIntoView({block: 'center'}); const r = node.getBoundingClientRect(); return {x: r.left + r.width / 2, y: r.top + r.height / 2};"
    )


def field(browser, selector):
    return browser.run(
        f"const node = [...document.querySelectorAll({selector!r})].find((item) => item.getBoundingClientRect().width > 0);"
        "if (!node) return null; const r = node.getBoundingClientRect(); return {x: r.left + 20, y: r.top + r.height / 2};"
    )


class Probe:
    def __init__(self, browser, desk, firefox, shots, label):
        self.browser = browser
        self.desk = desk
        self.firefox = firefox
        self.shots = shots
        self.label = label

    def sheet(self):
        if self.firefox:
            self.browser.m.context("content")
            view = self.browser.m.call("WebDriver:ExecuteScript", script=SHEET, args=[], sandbox="system")["value"]
            return view if view and view.get("rows") else None
        return {"rows": [{}]} if self.browser.run("return Boolean(document.querySelector('tessera-passkey'));") else None

    def menu_rows(self):
        if self.firefox:
            self.browser.m.context("content")
            return self.browser.m.call("WebDriver:ExecuteScript", script=MENU, args=[], sandbox="system")["value"] or []
        return [{}] if self.browser.menu() else []

    def probe(self):
        return self.browser.run("return window.tesseraProbe ? JSON.parse(JSON.stringify(window.tesseraProbe)) : null;") or {"calls": [], "sent": [], "errors": []}

    def choose(self):
        if self.firefox:
            view = self.sheet()
            time.sleep(0.6)
            self.browser.click(view["rows"][0]["at"]["x"], view["rows"][0]["at"]["y"])
        else:
            time.sleep(2.5)
            self.browser.key("Enter")

    def shot(self, name):
        path = self.shots / f"{self.label}-{name}.png"
        try:
            self.browser.shot(path)
        except Exception as error:
            print(f"note  no screenshot {path.name}: {error}", flush=True)

    def site(self, site):
        result = {"site": site["name"], "browser": self.label}
        self.browser.open(site["url"])
        time.sleep(3)
        self.browser.run(HOOKS)
        if site.get("button") and (spot := button(self.browser, site["button"])):
            self.browser.click(spot["x"], spot["y"])
            time.sleep(4)
        calls = self.probe()["calls"]
        result["request"] = calls[-1] if calls else None
        rp = (calls[-1]["rpId"] if calls and calls[-1]["rpId"] else None) or site["name"]
        result["rp"] = rp
        entry = self.desk.call({"op": "create", "kind": "login", "fields": [
            {"name": "title", "value": f"{site['name']} check"}, {"name": "username", "value": ACCOUNT}, {"name": "urls", "value": f"https://{rp}"},
            {"name": "passkey.rp", "value": rp}, {"name": "passkey.id", "value": CREDENTIAL}, {"name": "passkey.user", "value": "CQgH"},
            {"name": "passkey.name", "value": ACCOUNT}, {"name": "passkey.key", "value": KEY}]})["id"]
        try:
            self.browser.open(site["url"])
            time.sleep(4)
            self.browser.run(HOOKS)
            opened = None
            if site.get("button") and (spot := button(self.browser, site["button"])):
                self.browser.click(spot["x"], spot["y"])
                if wait_quiet(self.sheet, 8):
                    opened = "sheet"
            if not opened and (spot := field(self.browser, site["field"])):
                self.browser.click(spot["x"], spot["y"])
                time.sleep(2.5)
                if any(row.get("subtitle", "Passkey").startswith(("Passkey", "Ключ")) for row in self.menu_rows()):
                    opened = "menu"
            result["opened"] = opened
            self.shot(f"{site['name']}-opened")
            if opened == "sheet":
                self.choose()
            elif opened == "menu":
                rows = self.menu_rows()
                if self.firefox:
                    row = next(row for row in rows if row["subtitle"].startswith("Passkey"))
                    self.browser.click(row["x"], row["y"])
                else:
                    menu = self.browser.menu()
                    self.browser.click(menu["left"] + 60, menu["top"] + 40 + 23)
            time.sleep(5)
            probe = self.probe()
            result["accepted"] = bool(probe["sent"]) if opened else None
            result["page_errors"] = probe["errors"][-2:]
            self.shot(f"{site['name']}-answered")
        finally:
            self.desk.call({"op": "trash", "id": entry})
            self.desk.call({"op": "purge", "id": entry})
        if site.get("button"):
            self.browser.open(site["url"])
            time.sleep(3)
            self.browser.run(HOOKS)
            if spot := button(self.browser, site["button"]):
                self.browser.click(spot["x"], spot["y"])
                time.sleep(4)
                probe = self.probe()
                result["native"] = {"sheet": bool(self.sheet()), "calls": len(probe["calls"]), "errors": probe["errors"][-1:]}
        print(json.dumps(result), flush=True)
        return result


def wait_quiet(check, seconds):
    try:
        return wait("it", check, seconds)
    except AssertionError:
        return None


def main():
    parser = argparse.ArgumentParser(description="Check Tessera's passkey answers on public sign-in pages without an account and without sending anything")
    parser.add_argument("--browser", choices=["firefox", "brave"], required=True)
    parser.add_argument("--host", required=True)
    parser.add_argument("--extension", required=True)
    parser.add_argument("--socket", required=True)
    parser.add_argument("--password", default="correct horse battery")
    parser.add_argument("--out", required=True)
    parser.add_argument("--site", action="append")
    arguments = parser.parse_args()
    out = pathlib.Path(arguments.out)
    out.mkdir(parents=True, exist_ok=True)
    desk = Daemon(arguments.socket)
    desk.call({"op": "unlock", "password": arguments.password})
    profile = tempfile.TemporaryDirectory(prefix="tessera-passkey-sites-")
    written, process, rows = [], None, []
    try:
        environment = {**os.environ, "TESSERA_SOCKET": arguments.socket}
        if arguments.browser == "firefox":
            written = install_manifests(arguments.host)
            firefox_profile(pathlib.Path(profile.name), 2838, False, "en-US", 1.0)
            process = subprocess.Popen(["firefox", "--headless", "--marionette", "--remote-allow-system-access", "--no-remote", "--profile", profile.name, "about:blank"],
                                       stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, env={**environment, "MOZ_HEADLESS": "1", "MOZ_HEADLESS_WIDTH": "1280", "MOZ_HEADLESS_HEIGHT": "900"})
            m = Marionette(2838)
            m.socket.settimeout(240)
            m.call("WebDriver:NewSession", capabilities={"pageLoadStrategy": "eager", "timeouts": {"pageLoad": 25000, "script": 20000}})
            m.call("Addon:Install", path=arguments.extension, temporary=True)
            time.sleep(2)
            pair_firefox(m, desk)
            browser = Firefox(m)
        else:
            hosts = pathlib.Path.home() / ".config/BraveSoftware/Brave-Browser/NativeMessagingHosts"
            hosts.mkdir(parents=True, exist_ok=True)
            manifest = hosts / "dev.panzer.tessera.json"
            manifest.write_text(json.dumps({"name": "dev.panzer.tessera", "description": "Tessera browser helper", "path": arguments.host, "type": "stdio", "allowed_origins": [f"chrome-extension://{CHROMIUM_ID}/"]}))
            written = [manifest]
            process = subprocess.Popen(["brave-browser", "--remote-debugging-port=9333", "--remote-allow-origins=*", f"--user-data-dir={profile.name}", f"--load-extension={arguments.extension}",
                                        "--no-first-run", "--no-default-browser-check", "--password-store=basic", "--window-size=1280,900", "about:blank"],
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
            browser.call("Page.addScriptToEvaluateOnNewDocument", source=f"(() => {{ {HOOKS} }})();")
        probe = Probe(browser, desk, arguments.browser == "firefox", out, arguments.browser)
        for site in SITES:
            if arguments.site and site["name"] not in arguments.site:
                continue
            try:
                rows.append(probe.site(site))
            except Exception as error:
                rows.append({"site": site["name"], "browser": arguments.browser, "error": repr(error)[:200]})
                print(json.dumps(rows[-1]), flush=True)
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
    (out / f"passkey-sites-{arguments.browser}.json").write_text(json.dumps(rows, indent=2) + "\n")


if __name__ == "__main__":
    main()
