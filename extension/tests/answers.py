#!/usr/bin/env python3
import argparse
import time

from e2e import create
from walk import FRESH, OTHER, PORT, SITE, Walk, options

LOGIN = SITE + "/login.html"
NAME = "answers@example.com"
INSIDE = (100, 22)


def main():
    walk = Walk(options(argparse.ArgumentParser(description="Walk answers that come late, twice, never, after a navigation or after locking, and pages that outlive the extension")))
    b = lambda: walk.b
    english = walk.english
    listed = lambda seconds=6: walk.seen(lambda view: view["rows"], seconds)

    def prepare():
        walk.clear(SITE, OTHER, FRESH)
        walk.login("Main login", "main@example.com", "answers-Main-1", SITE)

    def sign_in(password):
        b().open(FRESH + "/app.html?button=submit")
        walk.type_into("username", NAME)
        walk.type_into("password", password)
        walk.click("go")

    def another_page():
        prepare()
        walk.login("Other login", "other@example.com", "answers-Other-2", OTHER)
        b().open(LOGIN)
        b().background(f"(async () => {{ const store = (globalThis.browser ?? chrome).storage.session; const all = await store.get(null); for (const key of Object.keys(all).filter((name) => name.startsWith('page:'))) await store.set({{[key]: {{...all[key], origin: '{OTHER}', logins: []}}}}); return true; }})()")
        walk.click("username")
        view = listed()
        walk.check("an answer meant for an earlier page never lists its logins here", view and view["rows"] == ["Main login"], view)
        if view:
            walk.pick()
            time.sleep(1.5)
        walk.check("and the login of this page fills", walk.value("password") == "answers-Main-1")

    def never():
        prepare()
        b().open(LOGIN)
        walk.pause_daemon(40)
        started = time.time()
        walk.click("username")
        view = walk.seen(seconds=30)
        walk.check("a daemon that does not answer is reported instead of waiting for ever", view and view["state"] == "failed", (view, round(time.time() - started)))
        time.sleep(max(0, 42 - (time.time() - started)))
        b().key("Escape")
        walk.click("password")
        view = listed(8)
        walk.check("once it answers again the logins appear without a reload", view and view["rows"] == ["Main login"], view)

    def locked_meanwhile():
        walk.clear(FRESH)
        sign_in("answers-New-3")
        walk.check("the question is there", walk.asked(english("saveAsk")))
        walk.lock()
        b().press_notice(english("saveLogin"))
        shown = walk.asked(english("lockedSaveTitle"))
        walk.check("Save pressed after Tessera locked says so and keeps the login", shown, b().notice())
        if shown:
            b().press_notice(english("unlock"))
            told = walk.asked(english("unlockFailed"), 6)
            walk.check("Unlock says when Tessera cannot be opened", told, b().notice())
            walk.shot("unlock failed")
        walk.unlock()
        walk.check("after unlocking the save is finished and named", walk.asked(english("savedTitle")), b().notice())
        walk.check("and the login is stored", [walk.stored(entry["id"]) for entry in walk.entries(FRESH)] == ["answers-New-3"])

    def stopped_meanwhile():
        walk.clear(FRESH)
        sign_in("answers-New-4")
        walk.asked(english("saveAsk"))
        walk.stop_daemon()
        b().press_notice(english("saveLogin"))
        shown = walk.asked(english("editFailed"))
        walk.check("Save that failed says so and stays", shown and english("saveLogin") in shown["buttons"], b().notice())
        walk.shot("save failed")
        walk.start_daemon()
        walk.unlock()
        if shown:
            b().press_notice(english("saveLogin"))
            walk.asked(english("savedTitle"))
        walk.check("pressed again it is stored", [walk.stored(entry["id"]) for entry in walk.entries(FRESH)] == ["answers-New-4"])

    def other_tab():
        walk.clear(FRESH)
        sign_in("answers-New-6")
        walk.asked(english("saveAsk"))
        b().elsewhere(33)
        walk.check("a question waits while the person is in another tab", walk.asked(english("saveAsk"), 3), b().notice())
        b().press_notice(english("notNow"))

    def low_field():
        prepare()
        b().open(FRESH + "/app.html?button=submit")
        b().run("document.body.style.paddingTop = `${innerHeight - 190}px`; return true;")
        walk.type_into("username", NAME)
        walk.type_into("password", "answers-Low-7")
        b().key("Enter")
        shown = walk.asked(english("saveAsk"))
        height = b().run("return innerHeight;")
        lowest = max(spot["y"] if isinstance(spot, dict) else spot[1] for spot in shown["buttons"].values()) if shown else None
        walk.shot("low field")
        walk.check("a question at the lower edge keeps its buttons in the window", shown and lowest < height - 10, (lowest, height))
        b().open(FRESH + "/app.html?button=submit")
        walk.asked(english("saveAsk"))
        walk.type_into("username", NAME)
        walk.type_into("password", "answers-Low-7")
        walk.check("an open question never covers the fields of the form", walk.value("password") == "answers-Low-7")

    def quick_tab():
        prepare()
        for wait in (0, 0.05, 0.15):
            b().open(LOGIN)
            walk.click("username")
            time.sleep(wait)
            b().key("Tab")
            view = listed()
            at = b().menu() or {}
            left = b().run("return document.getElementById('password').getBoundingClientRect().left;")
            walk.check(f"Tab {wait} s after the click brings the menu to the password field", view and abs(at.get("left", 0) - left) < 4, (view, at, left))

    def show_button():
        prepare()
        b().open(SITE + "/app.html?formless&button=button")
        walk.click("username")
        listed()
        walk.pick()
        time.sleep(1.5)
        walk.check("a show button beside the password does not split the form", (walk.value("username"), walk.value("password")) == ("main@example.com", "answers-Main-1"), (walk.value("username"), walk.value("password")))

    def framed():
        prepare()
        walk.login("Frame login", "frame@example.com", "answers-Frame-5", f"http://127.0.0.1:{PORT + 20}")
        b().open(f"{SITE}/company.html?http://127.0.0.1:{PORT + 20}/framed-login.html")
        time.sleep(1)
        spot = b().run("const r = document.getElementById('inner').getBoundingClientRect(); return {x: r.left, y: r.top};")
        b().click(spot["x"] + INSIDE[0], spot["y"] + INSIDE[1])
        view = listed()
        walk.shot("framed")
        walk.check("a sign-in in a frame of the same company lists the logins of the frame", view and view["rows"] == ["Frame login"], view)
        if view:
            walk.pick()
            time.sleep(2)
            told = b().run("return window.told;")
            walk.check("and fills them there", told == "frame@example.com|answers-Frame-5", told)
        b().open(f"{SITE}/company.html?http://localhost:{PORT + 20}/framed-login.html")
        time.sleep(1)
        b().click(spot["x"] + INSIDE[0], spot["y"] + INSIDE[1])
        walk.check("a frame of another site gets nothing", walk.silent())

    def list_keys():
        card = create(walk.desk, "card", [("title", "Visa"), ("card.holder", "Alex Doe"), ("card.number", "4242 4242 4242 4242"), ("card.expiry", "08/29"), ("card.cvv", "123")])
        b().open(SITE + "/rerender.html")
        b().run("document.getElementById('country').focus(); return true;")
        time.sleep(1.5)
        b().key("ArrowDown")
        time.sleep(1)
        walk.check("the arrow keys still choose in a list of the page", walk.value("country") == "AM" and b().menu() is None, (walk.value("country"), b().menu()))
        walk.desk.call({"op": "trash", "id": card})

    def typing_over():
        prepare()
        b().open(OTHER + "/login.html")
        walk.click("username")
        view = walk.seen(lambda view: view["state"] == "menu_empty")
        b().type("t")
        walk.check("a line that only explains goes with the first letter typed", view and b().menu() is None, (view, b().menu()))
        b().open(OTHER + "/login.html")
        walk.pause_daemon(3)
        walk.click("username")
        b().type("typed@example.com")
        time.sleep(5)
        walk.check("an answer that comes after the typing does not cover the next field", b().menu() is None, b().menu())

    def restarted():
        prepare()
        b().open(OTHER + "/account.html")
        walk.type_into("username", "restart@example.com")
        walk.type_into("password", "restart-Secret-1")
        b().key("Enter")
        walk.check("the question stands before the extension restarts", walk.asked(english("saveAsk")))
        b().reload_extension()
        time.sleep(4)
        left = b().notice()
        walk.shot("extension restarted")
        walk.check("a restarted extension leaves no dead question behind", left is None, left)

    def jealous():
        prepare()
        b().open(SITE + "/jealous.html")
        walk.click("username")
        time.sleep(3)
        removed = b().run("return window.removed;")
        walk.check("a page that removes what others add is not fought over", removed is not None and removed <= 20, removed)
        restored = b().run("return window.restored;")
        walk.check("a page that puts its field hints back is not fought over either", restored is not None and restored <= 2, restored)
        walk.b.open(LOGIN)
        walk.click("username")
        walk.check("and the next page works", listed())

    def wars():
        prepare()
        for kind in ("dialog", "popover", "trap", "restore", "redraw", "bounce", "storm"):
            b().open(f"{SITE}/wars.html?kind={kind}")
            walk.click("username")
            time.sleep(4)
            before = b().run("return [window.moves, window.frames60];")
            time.sleep(3)
            after = b().run("return [window.moves, window.frames60];")
            moves, frames = after[0] - before[0], after[1] - before[1]
            walk.check(f"{kind}: the page keeps drawing and nobody fights", frames >= 90 and (kind == "bounce" or moves < 30), (moves, frames))
            if kind not in ("bounce", "restore"):
                b().key("Escape")
                walk.click("username" if kind == "trap" else "password")
                walk.check(f"{kind}: a click still brings the menu", listed(8), b().view())
        b().open(LOGIN)
        walk.click("username")
        walk.check("and the next page works", listed())

    def twice():
        prepare()
        b().open(LOGIN)
        walk.click("username")
        listed()
        time.sleep(1)
        menu = b().menu()
        for _ in range(2):
            b().click(menu["left"] + 60, menu["top"] + 63)
        time.sleep(2)
        walk.check("a double click fills once and leaves the page alone", (walk.value("username"), walk.value("password")) == ("main@example.com", "answers-Main-1") and b().menu() is None)

    def back():
        prepare()
        b().open(LOGIN)
        walk.click("username")
        listed()
        b().run("location.href = 'welcome.html'; return true;")
        time.sleep(2)
        b().run("history.back(); return true;")
        time.sleep(3)
        walk.check("going back shows no dead menu", b().menu() is None or listed(1))
        b().key("Escape")
        walk.click("password")
        view = listed()
        walk.check("and the menu works there again", view and view["rows"] == ["Main login"], view)

    def one_key():
        keys = b().background("(async () => { const kept = await chrome.storage.local.get('key'); await chrome.storage.local.remove('key'); const made = await Promise.all([pairingKey(), pairingKey(), pairingKey()]); const { key } = await chrome.storage.local.get('key'); await chrome.storage.local.set(kept); return [...made, key]; })()")
        walk.check("several callers at once make one pairing key", len(set(keys)) == 1, len(set(keys)))

    def update_waits():
        walk.clear(FRESH)
        sign_in("answers-New-8")
        walk.asked(english("saveAsk"))
        b().background("chrome.storage.session.set({ update: true }).then(updateWhenSettled).then(() => true)")
        time.sleep(3)
        walk.check("an update waits for an open question", b().notice() and english("saveAsk") in b().notice()["text"], b().notice())
        b().press_notice(english("saveLogin"))
        walk.check("and the login is saved", walk.asked(english("savedTitle")))

    def reloaded():
        prepare()
        b().open(LOGIN)
        walk.click("username")
        listed()
        b().reload_extension()
        time.sleep(6)
        walk.check("an updated extension leaves no dead menu behind", b().menu() is None or listed(1), b().menu())
        walk.click("password")
        view = listed()
        walk.check("an open page works on after the extension was updated", view and view["rows"] == ["Main login"], view)
        if view:
            walk.pick()
            time.sleep(1.5)
        walk.check("and fills", walk.value("password") == "answers-Main-1", walk.value("password"))

    background = [("another page", another_page), ("one key", one_key), ("update waits", update_waits)] if walk.arguments.browser == "brave" else []
    walk.run([*background, ("restarted", restarted), ("locked meanwhile", locked_meanwhile), ("stopped meanwhile", stopped_meanwhile), ("other tab", other_tab), ("low field", low_field), ("quick tab", quick_tab), ("show button", show_button), ("framed", framed), ("typing over", typing_over), ("list keys", list_keys), ("jealous", jealous), ("wars", wars), ("twice", twice), ("back", back), ("never", never), ("reloaded", reloaded)])


if __name__ == "__main__":
    main()
