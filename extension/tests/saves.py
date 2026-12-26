#!/usr/bin/env python3
import argparse
import json
import signal
import time

from walk import FRESH, OTHER, SITE, Walk, options, wait

NAME = "saves@example.com"


def main():
    parser = argparse.ArgumentParser(description="Walk what Tessera offers to save: buttons of every kind, sign-ups over an existing login, a sign-in that failed")
    parser.add_argument("--older", action="store_true", help="the helper or the daemon is 1.3.1, which cannot keep a generated password apart")
    parser.add_argument("--away", type=float, default=2.2, help="minutes in another tab before a late answer")
    walk = Walk(options(parser))
    b = lambda: walk.b
    english = walk.english
    host = FRESH.split("//")[1]
    update = lambda name=NAME: english("updateAsk", user=name, site=host)

    def fresh(page):
        b().open(f"{FRESH}/{page}")
        shown = walk.asked("", 1)
        if shown and english("notNow") in shown["buttons"]:
            b().press_notice(english("notNow"))
            time.sleep(0.5)

    def sign_in(query, password, press=lambda: walk.click("go")):
        fresh(f"app.html?{query}")
        walk.type_into("username", NAME)
        walk.type_into("password", password)
        press()

    def buttons():
        for query in ("button=submit", "button=button", "button=role", "button=link", "button=plain", "formless&button=button", "formless&button=role", "formless&button=link", "formless&button=plain", "button=button&away", "formless&button=link&away"):
            walk.clear(FRESH)
            sign_in(query, "saves-Secret-1")
            walk.check(f"{query}: a new login is asked about", walk.asked(english("saveAsk")))

    def keyboard():
        def tabbed():
            for _ in range(3):
                b().key("Tab")
            b().key("Enter")
        for query in ("button=button", "formless&button=button"):
            walk.clear(FRESH)
            sign_in(query, "saves-Secret-1", tabbed)
            walk.check(f"{query}: the button pressed from the keyboard is noticed", walk.asked(english("saveAsk")))
        walk.clear(FRESH)
        sign_in("formless&button=button", "saves-Secret-1", lambda: b().key("Enter"))
        walk.check("Enter in the password field is noticed", walk.asked(english("saveAsk")))

    def not_yet():
        for query in ("button=submit", "formless&button=button"):
            for control in ("show", "forgot"):
                walk.clear(FRESH)
                sign_in(query, "saves-Secret-1", lambda: walk.click(control))
                walk.check(f"{query}: {control} is not a sign-in, nothing is asked", walk.asked(english("saveAsk"), 3) is None)

    def over_existing():
        walk.clear(FRESH)
        kept = walk.login("Existing", NAME, "saves-Good-1", FRESH)
        fresh("register.html")
        for field, text in (("username", NAME), ("new", "saves-Other-2"), ("confirm", "saves-Other-2")):
            walk.type_into(field, text)
        walk.click("submit")
        shown = walk.asked(update())
        walk.check("a sign-up under the name of a saved login does not replace its password by itself", walk.stored(kept) == "saves-Good-1", walk.stored(kept))
        walk.check("it asks instead", shown, b().notice())
        if shown:
            b().press_notice(english("notNow"))

    def change_nameless():
        walk.clear(FRESH)
        walk.login("Carl", "carl@example.com", "saves-Carl-1", FRESH)
        kept = walk.login("Without a name", None, "saves-Plain-1", FRESH)
        fresh("identifier.html")
        walk.click("document.querySelector('input')")
        walk.seen(lambda view: "Carl" in view["rows"])
        walk.pick(walk.seen()["rows"].index("Carl"))
        time.sleep(1)
        fresh("change.html")
        for field, text in (("current", "saves-Plain-1"), ("new", "saves-Plain-2"), ("confirm", "saves-Plain-2")):
            walk.type_into(field, text)
        walk.click("submit")
        shown = walk.asked(update("Without a name"))
        walk.check("a login without a username is named by its title, not by the account used before", shown, b().notice())
        if shown:
            b().press_notice(english("updatePassword"))
            walk.asked(english("updatedTitle"))
            walk.check("and it gets no name of another account", walk.stored(kept) == "saves-Plain-2" and [entry["username"] for entry in walk.entries(FRESH)].count("carl@example.com") == 1, walk.entries(FRESH))

    def nameless():
        walk.clear(FRESH)
        kept = walk.login("Only login", NAME, "saves-Good-1", FRESH)
        fresh("signup.html")
        for field in ("new", "confirm"):
            walk.type_into(field, "saves-Nameless-3")
        b().key("Enter")
        shown = walk.asked(english("eitherAsk", site=host, entry=f"Only login · {NAME}"))
        walk.check("a sign-up without a username does not replace the password of the site's only login by itself", walk.stored(kept) == "saves-Good-1", walk.stored(kept))
        walk.check("it asks whether it is a new one or that login, by name", shown, b().notice())
        walk.shot("either")
        if shown:
            b().press_notice(english("saveNew"))
            time.sleep(2)
            walk.check("Save as new keeps both", sorted(walk.stored(entry["id"]) for entry in walk.entries(FRESH)) == ["saves-Good-1", "saves-Nameless-3"], walk.entries(FRESH))
        walk.clear(FRESH)
        fresh("signup.html")
        for field in ("new", "confirm"):
            walk.type_into(field, "saves-Nameless-4")
        b().key("Enter")
        walk.check("on a new site it is saved without a username", walk.asked(english("savedTitle")) and [walk.stored(entry["id"]) for entry in walk.entries(FRESH)] == ["saves-Nameless-4"], walk.entries(FRESH))

    def generated_over_existing():
        walk.clear(FRESH)
        kept = walk.login("Existing", NAME, "saves-Good-1", FRESH)
        fresh("register.html")
        walk.type_into("username", NAME)
        walk.click("new")
        walk.seen(lambda view: view["rows"])
        walk.pick()
        shown = walk.asked(update())
        walk.check("a strong password made for the name of a saved login does not replace its password by itself", walk.stored(kept) == "saves-Good-1", walk.stored(kept))
        walk.check("it asks instead", shown, b().notice())
        if shown:
            b().press_notice(english("updatePassword"))
            walk.check("Update stores it", walk.asked(english("updatedTitle")) and walk.stored(kept) == walk.value("new"), walk.stored(kept))

    def generated_ignored():
        walk.clear(FRESH)
        kept = walk.login("Existing", NAME, "saves-Good-1", FRESH)
        recent = lambda: [found["password"] for found in walk.desk.call({"op": "generated"})]
        fresh("register.html")
        walk.type_into("username", NAME)
        walk.click("new")
        walk.seen(lambda view: view["rows"])
        walk.pick()
        walk.check("the question is there", walk.asked(update()))
        made = walk.value("new")
        walk.check("a strong password waiting for an answer is among the recently generated ones", made in recent(), recent())
        walk.b.open(OTHER + "/welcome.html")
        walk.check("the question comes back on the next page, on another site too", walk.asked(update()), b().notice())
        b().press_notice(english("notNow"))
        time.sleep(1)
        walk.check("after Not now it can still be found there", made in recent() and walk.stored(kept) == "saves-Good-1", recent())
        fresh("register.html")
        walk.type_into("username", NAME)
        walk.click("new")
        walk.seen(lambda view: view["rows"])
        walk.pick()
        walk.asked(update())
        made = walk.value("new")
        b().press_notice(english("updatePassword"))
        walk.asked(english("updatedTitle"))
        walk.check("once it is stored the recent list lets it go", made not in recent() and walk.stored(kept) == made, recent())

    def generated_older():
        walk.clear(FRESH)
        kept = walk.login("Existing", NAME, "saves-Good-1", FRESH)
        fresh("register.html")
        walk.type_into("username", NAME)
        walk.click("new")
        walk.seen(lambda view: view["rows"])
        walk.pick()
        shown = walk.asked(english("savedTitle"))
        stored = [walk.stored(entry["id"]) for entry in walk.entries(FRESH)]
        walk.check("an older Tessera saves the strong password as a new login and says so", shown and walk.value("new") in stored and walk.stored(kept) == "saves-Good-1", (b().notice(), stored))

    def failed():
        walk.clear(FRESH)
        kept = walk.login("Good", NAME, "saves-Good-1", FRESH)
        sign_in("button=submit", "wrong-Secret-9")
        time.sleep(3)
        walk.check("a failed sign-in never replaces a good password by itself", walk.stored(kept) == "saves-Good-1")
        walk.click("password")
        b().clear()
        b().type("saves-Good-1")
        walk.click("go")
        time.sleep(2)
        notice = b().notice()
        walk.check("the right password typed next takes the old question away", notice is None, notice)

    def pieces():
        walk.clear(FRESH)
        inner = lambda kind: f"document.querySelector('piece-field[kind={kind}]').shadowRoot.querySelector('input')"
        kept = walk.login("Pieces", NAME, "saves-Pieces-1", FRESH)
        b().open(FRESH + "/pieces.html?lone=1")
        walk.click(inner("email"))
        view = walk.seen(lambda view: view["rows"])
        walk.check("a lone field made of a custom element is offered the login", view and view["rows"] == ["Pieces"], view)
        b().open(FRESH + "/pieces.html")
        walk.click(inner("email"))
        walk.seen(lambda view: view["rows"])
        walk.pick()
        wait("the fill", lambda: walk.value(inner("password")) or None)
        walk.check("both fields made of custom elements are filled", (walk.value(inner("email")), walk.value(inner("password"))) == (NAME, "saves-Pieces-1"))
        b().open(FRESH + "/pieces.html?formless=1")
        walk.click(inner("email"))
        walk.seen(lambda view: view["rows"])
        walk.pick()
        time.sleep(2)
        walk.check("and without a form element too", (walk.value(inner("email")), walk.value(inner("password"))) == (NAME, "saves-Pieces-1"), walk.value(inner("password")))
        b().open(FRESH + "/pieces.html")
        walk.click(inner("password"))
        b().key("Escape")
        b().clear()
        b().type("saves-Pieces-2")
        walk.click("document.querySelector('piece-button')")
        walk.check("a new password in them is asked about", walk.asked(english("updatePassword")), b().notice())

    def boxed():
        walk.clear(FRESH)
        walk.login("Boxed", NAME, "saves-Boxed-1", FRESH)
        inner = lambda name: f"document.getElementById('box').contentDocument.getElementById('{name}')"
        b().open(FRESH + "/box.html")
        time.sleep(3)
        spot = b().run(f"const outer = document.getElementById('box').getBoundingClientRect(), field = {inner('password')}.getBoundingClientRect(); return [outer.left + field.left + 20, outer.top + field.top + 8];")
        b().click(*spot)
        view = walk.seen(lambda view: view["rows"])
        walk.shot("boxed")
        walk.check("a form built late inside a frame of the same site gets its menu on the first click", view and view["rows"] == ["Boxed"], view)
        walk.pick()
        wait("the fill", lambda: walk.value(inner("password")) or None)
        walk.check("and is filled", (walk.value(inner("username")), walk.value(inner("password"))) == (NAME, "saves-Boxed-1"))

    def emptied():
        walk.clear(FRESH)
        walk.login("Hydrated", NAME, "saves-Again-1", FRESH)
        both = lambda: (walk.value("username"), walk.value("password"))
        for query, what in (("", "empties its fields"), ("nodes", "draws its fields anew")):
            b().open(f"{FRESH}/hydrate.html?{query}")
            walk.click("username")
            walk.seen(lambda view: view["rows"])
            walk.pick()
            time.sleep(4)
            walk.check(f"a page that {what} right after the fill is filled again", both() == (NAME, "saves-Again-1"), both())
        b().open(f"{FRESH}/hydrate.html?click")
        walk.click("username")
        walk.seen(lambda view: view["rows"])
        walk.pick()
        wait("the fill", lambda: walk.value("password") or None)
        walk.click("go")
        time.sleep(4)
        walk.check("what the page empties after the person sent it stays empty", both() == ("", ""), both())

    def at_once():
        walk.clear(FRESH)
        question = json.dumps({"kind": "save", "username": NAME, "save": {"username": NAME, "password": "saves-Twice-1", "signup": False}})
        b().background(f"Promise.all([900001, 900002, 900003].map((tab) => store(tab, '{FRESH}', {question}))), true")
        time.sleep(4)
        walk.check("the same login saved from three tabs at the same moment is stored once", len(walk.entries(FRESH)) == 1, walk.entries(FRESH))

    def answer_lost():
        walk.clear(FRESH)
        seen = []

        def meddle(op, when):
            if when == "asked":
                seen.append(op)
            return "die" if (op, when) == ("page-save", "answered") else None
        sign_in("button=submit", "saves-Lost-1")
        walk.asked(english("saveAsk"))
        with walk.between(meddle):
            b().press_notice(english("saveLogin"))
            time.sleep(11)
            walk.check("a save whose answer got lost is sent once and never again by itself", seen.count("page-save") == 1 and len(walk.entries(FRESH)) == 1, (seen, walk.entries(FRESH)))
            walk.check("the question stays and says so", walk.asked(english("editFailed"), 1), b().notice())
        b().press_notice(english("saveLogin"))
        time.sleep(3)
        walk.check("Save pressed once more finds the login that is there", len(walk.entries(FRESH)) == 1, walk.entries(FRESH))

    def overtaken():
        walk.clear(FRESH)
        other = []

        def meddle(op, when):
            if (op, when) == ("page-save", "asked") and not other:
                other.append(walk.login("Overtaken", NAME, "saves-Other-1", FRESH))
        sign_in("button=submit", "saves-Mine-2")
        walk.asked(english("saveAsk"))
        with walk.between(meddle):
            b().press_notice(english("saveLogin"))
            shown = walk.asked(update())
        walk.check("a login that another tab saved in between with another password leads to a question", shown, b().notice())
        walk.check("and is neither doubled nor replaced", [walk.stored(entry["id"]) for entry in walk.entries(FRESH)] == ["saves-Other-1"], walk.entries(FRESH))
        if shown:
            b().press_notice(english("updatePassword"))
            walk.check("Update stores the new password", walk.asked(english("updatedTitle")) and walk.stored(other[0]) == "saves-Mine-2", walk.entries(FRESH))

    def conflict_without_end():
        walk.clear(FRESH)
        seen = []
        answers = {
            "page-save-check": {"ok": {"entry": None, "title": None, "username": None, "same": False, "choice": False}},
            "page-save": {"error": {"code": "conflict", "message": "always"}},
        }

        def meddle(op, when):
            if when == "asked" and op in answers:
                seen.append(op)
                return answers[op]
        sign_in("button=submit", "saves-Round-1")
        walk.asked(english("saveAsk"))
        with walk.between(meddle):
            b().press_notice(english("saveLogin"))
            shown = walk.asked(english("editFailed"))
            time.sleep(4)
            walk.check("a conflict without end is tried twice, not for ever", seen.count("page-save") == 2, len(seen))
            walk.check("then the question is back and says that nothing was saved", shown, b().notice())
        b().press_notice(english("saveLogin"))
        walk.check("and Save works once the conflict is over", walk.asked(english("savedTitle")) and len(walk.entries(FRESH)) == 1, b().notice())

    def late():
        minutes = walk.arguments.away
        for name, meanwhile in (("the vault locked meanwhile", walk.lock), ("the background asleep", lambda: b().sleep_background()), ("the background awake", lambda: b().keep_awake())):
            walk.clear(FRESH)
            sign_in("button=submit", "saves-Late-1")
            walk.asked(english("saveAsk"))
            meanwhile()
            b().elsewhere(minutes * 60 if "awake" in name else 5)
            shown = walk.asked(english("saveAsk"), 3)
            walk.check(f"{name}: the question still stands after another tab", shown, b().notice())
            if not shown:
                continue
            b().press_notice(english("saveLogin"))
            if "locked" in name:
                walk.check("Save asks to unlock first", walk.asked(english("lockedSaveTitle")), b().notice())
                walk.unlock()
            walk.check(f"{name}: a late Save stores the login", walk.asked(english("savedTitle")) and [walk.stored(entry["id"]) for entry in walk.entries(FRESH)] == ["saves-Late-1"], (b().notice(), len(walk.entries(FRESH))))

    def tab_closed():
        if walk.arguments.browser != "firefox":
            return
        m = b().m

        def held():
            b().background("browser.storage.session.get(null).then((all) => { window.kept = JSON.stringify(all); }), true")
            time.sleep(1)
            return "saves-Closed-1" in b().background("window.kept")
        for name, wait_first in (("a question", True), ("a sign-in not judged yet", False)):
            walk.clear(FRESH)
            here = m.call("WebDriver:GetWindowHandle")["value"]
            m.call("WebDriver:SwitchToWindow", handle=m.call("WebDriver:NewWindow", type="tab", focus=True)["handle"], focus=True)
            fresh("app.html?button=submit")
            walk.type_into("username", NAME)
            walk.type_into("password", "saves-Closed-1")
            if wait_first:
                walk.click("go")
                walk.asked(english("saveAsk"))
                walk.check("the password of an open question is kept by the browser's memory only", held())
            else:
                walk.pause_daemon(3)
                walk.click("go")
                time.sleep(0.5)
            m.call("WebDriver:CloseWindow")
            m.call("WebDriver:SwitchToWindow", handle=here, focus=True)
            time.sleep(5)
            walk.check(f"{name}: the password is forgotten with its tab", not held())

    def dying():
        walk.clear(FRESH)
        fresh("app.html?button=submit")
        walk.type_into("username", NAME)
        walk.type_into("password", "saves-Dying-1")
        walk.daemon.send_signal(signal.SIGSTOP)
        walk.click("go")
        time.sleep(1.5)
        walk.daemon.kill()
        walk.daemon.wait(timeout=20)
        walk.desk.close()
        walk.start_daemon()
        shown = walk.asked(english("lockedSaveTitle"), 12)
        walk.check("a sign-in in the very second in which the daemon dies is kept", shown, b().notice())
        walk.unlock()
        walk.check("and asked about once it is unlocked", walk.asked(english("saveAsk"), 12), b().notice())

    made = [("generated older", generated_older)] if walk.arguments.older else [("generated over existing", generated_over_existing), ("generated ignored", generated_ignored)]
    walk.run([("buttons", buttons), ("keyboard", keyboard), ("not yet", not_yet), ("over existing", over_existing), ("change nameless", change_nameless), ("nameless", nameless), *made, ("failed", failed), ("pieces", pieces), ("boxed", boxed), ("emptied", emptied), ("at once", at_once), ("answer lost", answer_lost), ("overtaken", overtaken), ("conflict without end", conflict_without_end), ("late", late), ("tab closed", tab_closed), ("dying", dying)])


if __name__ == "__main__":
    main()
