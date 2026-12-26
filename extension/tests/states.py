#!/usr/bin/env python3
import argparse
import time

from walk import FRESH, OTHER, SITE, Walk, options, wait

LOGIN = SITE + "/login.html"


def main():
    walk = Walk(options(argparse.ArgumentParser(description="Walk the states of Tessera around an open page: locked, unlocked, stopped, asleep, and what a click says when nothing can be filled")))
    b = lambda: walk.b
    english = walk.english

    def prepare():
        walk.clear(SITE, OTHER, FRESH)
        walk.login("Main login", "main@example.com", "states-Main-1", SITE)

    def unlocked_later():
        prepare()
        walk.lock()
        b().open(LOGIN)
        walk.click("username")
        walk.check("a locked vault says so under the field", walk.seen(lambda view: view["state"] == "locked"))
        b().key("Escape")
        walk.click("password")
        walk.check("a click into the next field says it again", walk.seen(lambda view: view["state"] == "locked"))
        b().key("Escape")
        walk.unlock()
        walk.click("username")
        view = walk.seen(lambda view: view["rows"])
        walk.check("after unlocking the first field lists the logins without a reload", view and view["rows"] == ["Main login"], view)
        b().key("Escape")
        walk.click("password")
        view = walk.seen(lambda view: view["rows"])
        walk.check("and so does the other field", view and view["rows"] == ["Main login"], view)
        walk.lock()
        walk.click("username")
        view = walk.seen(lambda view: view["state"] == "locked")
        walk.check("locked again, a click says so again", view, view)
        walk.unlock()

    def locked_other_fields():
        prepare()
        walk.lock()
        b().open(SITE + "/register.html")
        walk.click("new")
        view = walk.seen()
        walk.check("a new password field says that Tessera is locked", view and view["state"] == "locked", view)
        walk.unlock()
        view = walk.seen(lambda view: view["rows"])
        walk.check("the strong password comes by itself after unlocking", view and view["rows"] == [english("strongPassword")], view)
        walk.lock()
        b().open(SITE + "/code.html")
        walk.click("code")
        view = walk.seen()
        walk.check("a one-time code field says that Tessera is locked", view and view["state"] == "locked", view)
        walk.unlock()

    def nothing_saved():
        prepare()
        b().open(OTHER + "/login.html")
        walk.click("username")
        view = walk.seen()
        walk.shot("nothing saved")
        walk.check("a click says that this site has no logins", view and view["state"] == "menu_empty", view)
        b().key("Escape")
        walk.click("password")
        walk.check("it says so once, not on every field", walk.silent())
        added = walk.login("Added later", "later@example.com", "states-Later-2", OTHER)
        walk.click("username")
        view = walk.seen(lambda view: view["rows"])
        walk.check("a login added while the page is open appears", view and view["rows"] == ["Added later"], view)
        walk.desk.call({"op": "trash", "id": added})
        b().open(OTHER + "/autofocus.html")
        walk.check("a field the page focused itself stays quiet", walk.silent())

    def stopped():
        prepare()
        b().open(LOGIN)
        walk.stop_daemon()
        walk.click("username")
        view = walk.seen()
        walk.check("a page open while the daemon stops says so on a click", view and view["state"] == "not_running", view)
        words = b().system("return document.querySelector('tessera-inline').openOrClosedShadowRoot.querySelector('iframe').contentDocument.getElementById('state').textContent;") if walk.arguments.browser == "firefox" else None
        walk.check("it tells what to do on this system", words is None or english("notRunningBodyLinux") in words and "daemon" not in words, words)
        b().open(LOGIN)
        walk.click("username")
        view = walk.seen()
        walk.check("a page opened after the daemon stopped says so on a click", view and view["state"] == "not_running", view)
        b().key("Escape")
        walk.start_daemon()
        walk.click("password")
        view = walk.seen()
        walk.check("the restarted daemon is found again: it is locked", view and view["state"] == "locked", view)
        walk.unlock()
        view = walk.seen(lambda view: view["rows"])
        walk.check("and lists the logins after unlocking", view and view["rows"] == ["Main login"], view)

    def shrinking():
        prepare()
        for number in range(6):
            walk.login(f"Row {number}", f"row{number}@example.com", "states-Row-1", SITE)
        b().open(LOGIN)
        walk.click("username")
        walk.seen(lambda view: len(view["rows"]) == 7)
        time.sleep(0.5)
        tall = b().menu()["height"]
        walk.stop_daemon()
        walk.seen(lambda view: view["state"] == "not_running")
        time.sleep(0.5)
        after = b().menu()["height"]
        b().key("Escape")
        b().open(LOGIN)
        walk.click("username")
        walk.seen(lambda view: view["state"] == "not_running")
        time.sleep(0.5)
        fresh = b().menu()["height"]
        walk.shot("shrunk")
        walk.check("a message after a long list is as high as the same message alone", abs(after - fresh) < 2 and fresh < tall, (tall, after, fresh))
        walk.start_daemon()
        walk.unlock()

    def out_of_sight():
        prepare()
        asked = []
        b().open(LOGIN)
        walk.click("username")
        walk.seen(lambda view: view["rows"])
        with walk.between(lambda op, when: asked.append(op) if when == "asked" else None):
            b().elsewhere(20)
            hidden = len(asked)
            added = walk.login("Second login", "second@example.com", "states-Second-1", SITE)
            view = walk.seen(lambda view: len(view["rows"]) == 2, 6)
        walk.check("a menu left open in a hidden tab asks for nothing", hidden <= 3, asked)
        walk.check("and goes on once it is seen again", view, b().view())
        walk.desk.call({"op": "trash", "id": added})

    def helper_missing():
        prepare()
        kept = [(path, path.read_text()) for path in walk.written]
        for path, _ in kept:
            path.unlink()
        b().open(LOGIN)
        walk.click("password")
        view = walk.seen()
        walk.shot("helper missing")
        walk.check("a missing helper is named on a click into the password field", view and view["state"] == "missing", view)
        for path, manifest in kept:
            path.write_text(manifest)
        b().key("Escape")
        time.sleep(3)
        walk.click("username")
        view = walk.seen(lambda view: view["rows"])
        walk.check("once it is back the logins appear without a reload", view and view["rows"] == ["Main login"], view)

    def asleep():
        prepare()
        b().open(LOGIN)
        b().sleep_background()
        walk.click("username")
        view = walk.seen(lambda view: view["rows"])
        walk.check("a sleeping background wakes for the menu", view and view["rows"] == ["Main login"], view)
        b().sleep_background()
        walk.pick()
        time.sleep(2)
        walk.check("and for the fill", walk.value("password") == "states-Main-1", walk.value("password"))

    def unpaired():
        prepare()
        paired = walk.desk.call({"op": "browsers"})
        for browser in paired:
            walk.desk.call({"op": "remove-browser", "id": browser["id"]})
        b().open(LOGIN)
        walk.click("username")
        view = walk.seen()
        walk.shot("unpaired")
        walk.check("a browser taken off the list says so on a click", view and view["state"] == "unpaired", view)
        menu = b().menu()
        b().click(menu["left"] + menu["width"] / 2, menu["top"] + menu["height"] - 32)
        pending = wait("the pairing request after Connect", lambda: walk.desk.call({"op": "browser-pending"}) or None, 20)
        walk.desk.call({"op": "browser-answer", "code": pending[0]["code"], "allow": True})
        walk.check("Connect opens the page that pairs by itself", bool(pending), pending)

    def alone():
        prepare()
        b().open(LOGIN)
        walk.click("username")
        walk.seen(lambda view: view["rows"])
        walk.check("the browser's own list is told to stay away from a field Tessera offers for", b().run("return document.getElementById('username').getAttribute('autocomplete');") == "off")
        if walk.arguments.browser != "firefox":
            return
        setting = "return Services.prefs.getBoolPref('signon.rememberSignons');"
        inside = lambda script: (walk.b.m.context("chrome"), walk.b.m.run(script), walk.b.m.context("content"))[1]
        host = inside("const extension = WebExtensionPolicy.getByID('tessera@panzer.dev').extension; const { ExtensionPermissions } = ChromeUtils.importESModule('resource://gre/modules/ExtensionPermissions.sys.mjs'); return ExtensionPermissions.add(extension.id, { permissions: ['privacy'], origins: [] }, extension).then(() => extension.uuid);")
        inside("Services.prefs.setBoolPref('signon.rememberSignons', true); return true;")
        walk.b.m.call("WebDriver:SwitchToWindow", handle=walk.b.m.call("WebDriver:GetWindowHandle")["value"], focus=True)
        b().open(f"moz-extension://{host}/welcome.html")
        walk.click("document.querySelector('#state .primary')")
        time.sleep(2)
        walk.check("Let Tessera do it alone turns that off", inside(setting) is False)
        told = lambda: walk.english("aloneDone").split("$")[-1] in b().run("return document.body.innerText;").replace("\n", " ")
        try:
            wait("the end state", lambda: told() or None, 15)
        except AssertionError:
            walk.shot("alone stuck")
        walk.check("and the page says so", told(), b().run("return document.body.innerText;"))
        b().open(LOGIN)
        inside("const { AddonManager } = ChromeUtils.importESModule('resource://gre/modules/AddonManager.sys.mjs'); return AddonManager.getAddonByID('tessera@panzer.dev').then((addon) => addon.uninstall()).then(() => true);")
        time.sleep(2)
        walk.check("removing Tessera gives Firefox its setting back", inside(setting) is True)

    walk.run([("unlocked later", unlocked_later), ("locked other fields", locked_other_fields), ("nothing saved", nothing_saved), ("stopped", stopped), ("shrinking", shrinking), ("out of sight", out_of_sight), ("helper missing", helper_missing), ("asleep", asleep), ("unpaired", unpaired), ("alone", alone)])


if __name__ == "__main__":
    main()
