#!/usr/bin/env python3
"""Capture Desktop screenshots in both themes and languages in an isolated session."""
import os
import pathlib
import re
import sys
import time

from e2e import Desktop, Failure, MASTER, wait

LABELS = {
    "en": {
        "unlock": "Unlock",
        "passwords": "Passwords",
        "settings": "Settings",
        "change": "Change master password",
        "cancel": "Cancel",
    },
    "ru": {
        "unlock": "Разблокировать",
        "passwords": "Пароли",
        "settings": "Настройки",
        "change": "Изменить мастер-пароль",
        "cancel": "Отмена",
    },
}


def update_setting(home, section, key, value):
    path = home / ".config" / "tessera-desktop" / "settings.ini"
    path.parent.mkdir(parents=True, exist_ok=True)
    text = path.read_text() if path.exists() else ""
    if not re.search(rf"(?m)^\[{re.escape(section)}\]$", text):
        if text and not text.endswith("\n"):
            text += "\n"
        text += f"[{section}]\n"
    pattern = re.compile(rf"(?ms)^\[{re.escape(section)}\]\n(?:(?!\[).*\n?)*")
    match = pattern.search(text)
    block = match.group(0)
    if re.search(rf"(?m)^{re.escape(key)}=", block):
        block = re.sub(rf"(?m)^{re.escape(key)}=.*$", f"{key}={value}", block)
    else:
        if not block.endswith("\n"):
            block += "\n"
        block += f"{key}={value}\n"
    text = text[: match.start()] + block + text[match.end() :]
    path.write_text(text)


def unlock(app, lang):
    labels = LABELS[lang]
    frame = wait("the main frame", lambda: app.frame(width_min=700), 15.0)
    field = wait("the unlock field", lambda: app.find("password text", "", scope=frame), 10.0)
    app.set_text(field, MASTER)
    app.click_found("button", labels["unlock"], scope=frame)
    wait("the unlocked main window", lambda: app.find("password text", "", scope=frame) is None, 15.0)
    app.assert_alive()


def wheel(app, x, y, clicks):
    app.x11.xtst.XTestFakeMotionEvent(app.x11.dpy, -1, x, y, 0)
    app.x11.x11.XSync(app.x11.dpy, 0)
    for _ in range(clicks):
        app.x11.xtst.XTestFakeButtonEvent(app.x11.dpy, 5, 1, 0)
        app.x11.xtst.XTestFakeButtonEvent(app.x11.dpy, 5, 0, 0)
        app.x11.x11.XSync(app.x11.dpy, 0)
        time.sleep(0.05)


def select_visible_entry(app, title):
    frame = app.main_frame()
    for node in app.find_all("label", title, scope=frame):
        area = app.extents(node)
        if area is not None and area.x < 600:
            app.click(node)
            time.sleep(0.4)
            return
    raise Failure(f"no entry row for {title!r}")


def capture(app, out, lang, theme):
    labels = LABELS[lang]
    out.mkdir(parents=True, exist_ok=True)
    prefix = f"{lang}-{theme}"
    app.assert_alive()
    app.focus_main()
    app.select_section(labels["passwords"])
    time.sleep(0.6)
    app.screenshot(f"{prefix}-main-list.png")

    select_visible_entry(app, "GitHub")
    wait("the entry details", lambda: app.find("button", "Edit", scope=app.main_frame()) is not None or app.find("button", "Изменить", scope=app.main_frame()) is not None, 8.0)
    time.sleep(0.4)
    app.screenshot(f"{prefix}-entry-details.png")

    app.select_section(labels["settings"])
    wait("the settings section", lambda: app.find("label", "General", scope=app.main_frame()) is not None or app.find("label", "Общие", scope=app.main_frame()) is not None, 10.0)
    time.sleep(0.4)
    app.screenshot(f"{prefix}-settings-top.png")

    frame = app.main_frame()
    area = app.extents(frame)
    if area is not None:
        wheel(app, area.x + area.width // 2, area.y + area.height // 2, 6)
        time.sleep(0.5)
        app.screenshot(f"{prefix}-settings-appearance.png")
        wheel(app, area.x + area.width // 2, area.y + area.height // 2, 8)
        time.sleep(0.5)
        app.screenshot(f"{prefix}-settings-bottom.png")

    button = app.find("button", labels["change"], scope=app.main_frame())
    if button is None:
        button = app.find("label", labels["change"], scope=app.main_frame())
    if button is not None:
        app.click(button)
        time.sleep(0.5)
        app.screenshot(f"{prefix}-change-password-dialog.png")
        cancel = app.find("button", labels["cancel"], scope=app.main_frame())
        if cancel is not None:
            app.click(cancel)
            time.sleep(0.3)

    # Quick window
    app.focus_main()
    app.send_combo([0xFFE3], ord("w"))
    wait("the main window to close", lambda: not app.main_visible(), 8.0)
    app.dbus_show()
    wait("the quick window", app.quick_visible, 10.0)
    time.sleep(0.5)
    app.screenshot(f"{prefix}-quick-list.png")
    qframe = app.quick_frame()
    quick_rows = [n for n in app.find_all("label", "GitHub", scope=qframe)]
    if quick_rows:
        app.click(quick_rows[0])
        time.sleep(0.6)
        app.screenshot(f"{prefix}-quick-details.png")
    app.dbus_show()
    wait("the quick window to hide", lambda: not app.quick_visible(), 8.0)


def run(binary, daemon, fixture, out):
    app = Desktop(binary, daemon, fixture)
    try:
        app.start_services()
        app.start_app()
        unlock(app, "en")
        time.sleep(0.6)
        entries = [
            ("GitHub", "octocat", "correct-horse-42", "github.com", "Work account"),
            ("Госуслуги", "alex.morgan", "correct-horse-42", "gosuslugi.ru", ""),
            ("RuTracker", "alex_morgan", "correct-horse-42", "rutracker.org", ""),
            ("Seven Sky", "alex.morgan", "correct-horse-42", "lk.seven-sky.net", ""),
            ("Apple", "alex.morgan@icloud.com", "correct-horse-42", "apple.com", ""),
            ("X", "alex_morgan", "correct-horse-42", "x.com", ""),
            ("Library", "alex_morgan", "correct-horse-42", "", "Card number"),
        ]
        for title, username, password, website, notes in entries:
            secret = password
            app.create_entry(title, username=username, **{'password': secret, "website": website, "notes": notes})
        app.select_section("Passwords")
        time.sleep(8.0)
        app.assert_alive()
        for lang in ("en", "ru"):
            for theme in ("light", "dark"):
                update_setting(app.home, "general", "language", lang)
                update_setting(app.home, "general", "theme", theme)
                app.stop_app()
                time.sleep(0.4)
                app.start_app()
                unlock(app, lang)
                time.sleep(1.0)
                capture(app, pathlib.Path(out), lang, theme)
                app.check_logs()
        print("captured screenshots in", out)
    finally:
        app.close()


if __name__ == "__main__":
    if len(sys.argv) != 5:
        raise SystemExit("usage: shots.py <tessera-desktop> <tesserad> <fixture> <out-dir>")
    run(sys.argv[1], sys.argv[2], sys.argv[3], sys.argv[4])
