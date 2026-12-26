#!/usr/bin/env python3
import argparse
import json
import pathlib
import time

from real_sites import GUARD, box
from walk import Walk, options

ANY = "(() => { const all = []; const walk = (root) => { for (const node of root.querySelectorAll('*')) { if (node.shadowRoot) walk(node.shadowRoot); if (node.localName === 'input' && %s && !node.disabled && !node.readOnly && node.getBoundingClientRect().width > 20 && node.checkVisibility({opacityProperty: true, visibilityProperty: true})) all.push(node); } }; walk(document); return all[0]; })()"
NAME = ANY % "(/user|login|mail|phone|account|ident|name|handle/i.test([node.type, node.name, node.id, node.autocomplete, node.placeholder, node.getAttribute('aria-label')].join(' ')) && !/search|q$/i.test(node.name + node.type) && !['password', 'hidden', 'checkbox', 'radio', 'submit'].includes(node.type))"
BANNER = "[...document.querySelectorAll('button, [role=button], a')].find((node) => /^(accept( all)?( cookies)?|allow all|decline( all)?|reject all|agree|ok|got it|принять|соглас\\w*|hyväksy.*|salli.*)$/i.test(node.textContent.trim()) && node.getBoundingClientRect().width > 0)"
PASSWORD = ANY % "node.type === 'password'"
SITES = [
    ("mail", "google", "https://accounts.google.com/signin"), ("mail", "microsoft", "https://login.live.com/"), ("mail", "yahoo", "https://login.yahoo.com/"), ("mail", "proton", "https://account.proton.me/login"),
    ("mail", "mail.ru", "https://account.mail.ru/login"), ("mail", "yandex", "https://passport.yandex.ru/auth"), ("mail", "fastmail", "https://app.fastmail.com/login/"), ("mail", "zoho", "https://accounts.zoho.com/signin"),
    ("big", "apple", "https://account.apple.com/sign-in"), ("big", "amazon", "https://www.amazon.com/ap/signin?openid.pape.max_auth_age=0&openid.return_to=https%3A%2F%2Fwww.amazon.com%2F&openid.identity=http%3A%2F%2Fspecs.openid.net%2Fauth%2F2.0%2Fidentifier_select&openid.assoc_handle=usflex&openid.mode=checkid_setup&openid.claimed_id=http%3A%2F%2Fspecs.openid.net%2Fauth%2F2.0%2Fidentifier_select&openid.ns=http%3A%2F%2Fspecs.openid.net%2Fauth%2F2.0"),
    ("big", "facebook", "https://www.facebook.com/login/"), ("big", "instagram", "https://www.instagram.com/accounts/login/"), ("big", "x", "https://x.com/i/flow/login"), ("big", "linkedin", "https://www.linkedin.com/login"), ("big", "netflix", "https://www.netflix.com/login"),
    ("money", "paypal", "https://www.paypal.com/signin"), ("money", "wise", "https://wise.com/login"), ("money", "chase", "https://secure.chase.com/web/auth/dashboard"), ("money", "ameriabank", "https://online.ameriabank.am/"), ("money", "stripe", "https://dashboard.stripe.com/login"), ("money", "coinbase", "https://login.coinbase.com/signin"),
    ("shop", "ebay", "https://signin.ebay.com/signin/"), ("shop", "etsy", "https://www.etsy.com/signin"), ("shop", "aliexpress", "https://login.aliexpress.com/"), ("shop", "booking", "https://account.booking.com/sign-in"), ("shop", "airbnb", "https://www.airbnb.com/login"),
    ("work", "github", "https://github.com/login"), ("work", "gitlab", "https://gitlab.com/users/sign_in"), ("work", "notion", "https://www.notion.so/login"), ("work", "slack", "https://slack.com/signin"), ("work", "atlassian", "https://id.atlassian.com/login"), ("work", "figma", "https://www.figma.com/login"),
    ("work", "dropbox", "https://www.dropbox.com/login"), ("work", "zoom", "https://zoom.us/signin"), ("work", "adobe", "https://auth.services.adobe.com/en_US/index.html"), ("work", "digitalocean", "https://cloud.digitalocean.com/login"), ("work", "npm", "https://www.npmjs.com/login"), ("work", "docker", "https://login.docker.com/u/login/identifier"), ("work", "openai", "https://auth.openai.com/log-in"),
    ("forum", "reddit", "https://www.reddit.com/login/"), ("forum", "stackoverflow", "https://stackoverflow.com/users/login"), ("forum", "habr", "https://account.habr.com/login/"), ("forum", "wikipedia", "https://en.wikipedia.org/wiki/Special:UserLogin"), ("forum", "hackernews", "https://news.ycombinator.com/login"), ("forum", "pikabu", "https://pikabu.ru/"),
    ("fun", "discord", "https://discord.com/login"), ("fun", "steam", "https://store.steampowered.com/login/"), ("fun", "twitch", "https://www.twitch.tv/login"), ("fun", "spotify", "https://accounts.spotify.com/login"), ("fun", "pinterest", "https://www.pinterest.com/login/"), ("fun", "tumblr", "https://www.tumblr.com/login"),
    ("ru", "vk", "https://id.vk.com/auth"), ("ru", "avito", "https://www.avito.ru/#login?authsrc=h"), ("ru", "ozon", "https://www.ozon.ru/ozonid"), ("ru", "gosuslugi", "https://esia.gosuslugi.ru/login/"), ("ru", "rutracker", "https://rutracker.org/forum/login.php"),
    ("am", "list.am", "https://www.list.am/login"), ("am", "juicysms", "https://juicysms.com/login"),
]
USER = "tessera.check@example.com"
SECRET = "not-a-real-Password-1"


def main():
    parser = argparse.ArgumentParser(description="Print a table of real sign-in pages: menu, place, fill, what a save would ask. Nothing is ever sent")
    parser.add_argument("--site", action="append", help="only this site (repeatable)")
    walk = Walk(options(parser))
    arguments = walk.arguments
    rows = []

    def one(kind, name, url):
        b = walk.b
        row = {"kind": kind, "site": name, "field": "-", "menu": "-", "place": "-", "fill": "-", "save": "-", "note": ""}
        b.open(url)
        for _ in range(2):
            banner = box(b, BANNER)
            if banner:
                b.click(banner["x"], banner["y"])
                time.sleep(1.5)
        spot = None
        deadline = time.time() + 14
        while spot is None and time.time() < deadline:
            spot = box(b, NAME) or box(b, PASSWORD)
            time.sleep(0.5)
        if not spot:
            row["note"] = (b.run("return document.title + ' | ' + (document.body?.innerText ?? '').trim().slice(0, 60) + ' | frames: ' + [...document.querySelectorAll('iframe')].map((frame) => { try { return new URL(frame.src).host; } catch { return ''; } }).filter(Boolean).slice(0, 3);") or "").replace("\n", " ")
            return row
        row["field"] = "yes"
        origin = b.run("return location.origin;")
        entry = walk.login(f"{name} check", USER, SECRET, origin)
        b.run(GUARD)
        field = NAME if box(b, NAME) else PASSWORD
        b.run(f"{field}?.setAttribute('data-checked', '');")
        b.click(spot["x"], spot["y"])
        view = walk.seen(lambda found: found["rows"], 6)
        if not view:
            b.click(spot["x"], spot["y"])
            view = walk.seen(lambda found: found["rows"], 4)
            row["note"] = "second click" if view else f"no menu: {walk.b.view()} {b.run('const a = document.activeElement; return a.localName + a.id + a.type;')}"
        row["menu"] = "yes" if view else "NO"
        walk.shot(name)
        if not view:
            return row
        menu = b.menu()
        at = box(b, "document.querySelector('[data-checked]')") or box(b, field)
        menu = b.menu() or menu
        row["place"] = "yes" if at and (0 <= menu["top"] - at["bottom"] <= 16 or 0 <= at["top"] - menu["top"] - menu["height"] <= 16) else "NO"
        walk.pick()
        time.sleep(2)
        value = b.run(f"const node = document.querySelector('[data-checked]') ?? {field}; return node ? node.value : null;")
        secret = b.run(f"const node = {PASSWORD}; return node ? node.value : null;")
        row["fill"] = "yes" if (value or "").replace(" ", "") in (USER, SECRET) and secret in (None, "", SECRET) and (secret or not box(b, PASSWORD)) else f"NO {value!r} {secret!r}"
        if secret == SECRET:
            walk.desk.call({"op": "update", "id": entry, "fields": [{"name": "password", "value": "another-Secret-2", "protected": True}], "revision": None})
            spot = box(b, PASSWORD)
            b.click(spot["x"], spot["y"])
            time.sleep(1)
            b.key("Escape")
            b.key("Enter")
            row["save"] = "asks" if walk.asked("Update the password", 6) else "NO"
        return row

    def table():
        for kind, name, url in SITES:
            if arguments.site and name not in arguments.site:
                continue
            try:
                row = one(kind, name, url)
            except Exception as error:
                row = {"kind": kind, "site": name, "field": "?", "menu": "?", "place": "?", "fill": "?", "save": "?", "note": repr(error)[:140]}
            rows.append(row)
            print(" | ".join(str(row[key]) for key in ("kind", "site", "field", "menu", "place", "fill", "save", "note"))[:300], flush=True)
        if arguments.shots:
            (pathlib.Path(arguments.shots) / f"{walk.b.label}.json").write_text(json.dumps(rows, indent=1))

    walk.run([("sites", table)])


if __name__ == "__main__":
    main()
