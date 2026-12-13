import json
import math
import os
import shutil
import socket
import string
import struct
import subprocess
import tempfile
import threading
import time
import unittest
from pathlib import Path
from types import SimpleNamespace
from unittest.mock import Mock, patch
from urllib.parse import parse_qs, urlsplit

os.environ.setdefault("QT_QPA_PLATFORM", "offscreen")

from PyQt6.QtCore import QBuffer, QEvent, QIODevice, QMetaObject, QPoint, QPointF, Qt, QUrl
from PyQt6.QtGui import QColor, QImage, QKeyEvent
from PyQt6.QtDBus import QDBusMessage
from PyQt6.QtQml import QJSEngine, QQmlApplicationEngine, QQmlEngine, QQmlExpression
from PyQt6.QtQuick import QQuickItem
from PyQt6.QtTest import QSignalSpy, QTest
from PyQt6.QtWidgets import QApplication

from icons import IconStore, declared_icons, drawn, largest, manifest_icons, manifest_url, site
from overlay import OVERLAY_IDLE_TIMEOUT, OWN_COMMAND, Overlay, installed_command
from qr_import import read_totp_uri
from tessera import (
    RECENT_SECONDS, EditConflict, TesseraClient, TesseraError, UnlockRequired, normalize_totp, totp_configuration, totp_period,
    touched,
)
from typer import RemoteTyper, keysym_for


class QrImportTests(unittest.TestCase):
    def test_editor_capture_uses_full_screen(self):
        uri = "otpauth://totp/Example?secret=JBSWY3DPEHPK3PXP"

        def run(arguments, **_kwargs):
            if arguments[0] == "spectacle":
                Path(arguments[-1]).write_bytes(b"image")
                return SimpleNamespace(returncode=0)
            return SimpleNamespace(returncode=0, stdout=uri)

        with patch("qr_import.subprocess.run", side_effect=run) as run_mock:
            self.assertEqual(read_totp_uri(region=False), uri)
        command = run_mock.call_args_list[0].args[0]
        self.assertIn("--fullscreen", command)
        self.assertNotIn("--region", command)

    def test_cancelled_region_capture_has_no_error(self):
        with patch("qr_import.subprocess.run", return_value=SimpleNamespace(returncode=0)):
            self.assertIsNone(read_totp_uri(region=True))


PHONE_TILES = ["#4a6178", "#4f6b5c", "#7a5c45", "#746843", "#46696e", "#5f6670", "#6e504a", "#56664a", "#3f5a73", "#6b6250"]


def phone_tile(title):
    value = 0
    for unit in title.strip().lower().encode("utf-16-le").hex(" ", 2).split():
        value = (31 * value + int(unit[2:] + unit[:2], 16)) & 0xFFFFFFFF
    signed = value - (1 << 32) if value & 0x80000000 else value
    return PHONE_TILES[signed % len(PHONE_TILES)]


class IconTests(unittest.TestCase):
    def setUp(self):
        self.directory = tempfile.TemporaryDirectory()
        self.addCleanup(self.directory.cleanup)
        self.store = IconStore(self.directory.name)
        page = patch.object(IconStore, "_page", return_value=None)
        page.start()
        self.addCleanup(page.stop)

    def image(self, size):
        image = QImage(size, size, QImage.Format.Format_ARGB32)
        image.fill(QColor("#336699"))
        return image

    def test_sites_come_from_web_addresses_only(self):
        self.assertEqual(site("https://www.GitHub.com:443/login?next=/"), "github.com")
        self.assertEqual(site("mail.example.com/inbox"), "mail.example.com")
        for value in ("", "androidapp://com.example", "https://localhost/", "https://../../etc", "file:///etc/passwd"):
            with self.subTest(value=value):
                self.assertEqual(site(value), "")

    def test_icons_are_cached_scaled_and_misses_retry_after_a_week(self):
        self.assertTrue(self.store.wanted("example.com"))
        with patch.object(IconStore, "_download", side_effect=[None, self.image(512)]) as download:
            icon = self.store.fetch("login.example.com")
        self.assertEqual(download.call_args_list[0].args[0], "https://login.example.com/apple-touch-icon.png")
        self.assertTrue(icon.startswith("file://"))
        self.assertEqual(icon, self.store.cached("login.example.com"))
        self.assertFalse(self.store.wanted("login.example.com"))
        stored = QImage(QUrl(icon).toLocalFile())
        self.assertEqual((stored.width(), stored.height()), (128, 128))
        self.assertEqual(stored.pixelColor(0, 0).alpha(), 0)
        self.assertEqual(stored.pixelColor(127, 127).alpha(), 0)
        self.assertEqual(stored.pixelColor(64, 64).name(), "#336699")
        self.assertEqual(stored.pixelColor(64, 2).alpha(), 255)

        with patch.object(IconStore, "_download", return_value=None) as download:
            self.assertEqual(self.store.fetch("www.example.org"), "")
        self.assertEqual(
            [call.args[0] for call in download.call_args_list][4:],
            ["https://example.org/apple-touch-icon.png", "https://example.org/apple-touch-icon-precomposed.png",
             "https://example.org/favicon.svg", "https://example.org/favicon.ico"],
        )
        self.assertFalse(self.store.wanted("www.example.org"))
        missing = Path(self.directory.name) / "www.example.org.missing"
        old = time.time() - 8 * 24 * 60 * 60
        os.utime(missing, (old, old))
        self.assertTrue(self.store.wanted("www.example.org"))

    def test_the_icon_a_site_declares_is_tried_first_and_old_misses_are_retried(self):
        html = '<link rel="icon" href="/favicon.ico" sizes="32x32"><link rel="apple-touch-icon" sizes="180x180" href="https://www.gstatic.com/touch.png">'
        pages = {"https://gmail.com/": (html, "https://www.google.com/gmail/about/", [])}
        old_miss = Path(self.directory.name) / "gmail.com.none"
        old_miss.write_text("")
        self.assertTrue(self.store.wanted("gmail.com"), "a miss recorded by the old rules does not block the new ones")
        self.assertFalse(old_miss.exists())
        with patch.object(IconStore, "_page", side_effect=lambda address: pages.get(address)), \
                patch.object(IconStore, "_download", side_effect=[None, self.image(180)]) as download:
            self.assertTrue(self.store.fetch("gmail.com").startswith("file://"))
        self.assertEqual(
            [call.args[0] for call in download.call_args_list],
            ["https://www.gstatic.com/touch.png", "https://www.google.com/favicon.ico"],
        )

    def test_an_svg_icon_is_drawn_sharp_and_beats_a_tiny_favicon(self):
        svg = b'<?xml version="1.0"?><svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 10 10"><rect width="10" height="10" fill="#336699"/></svg>'

        class Response:
            status = 200

            def __enter__(self):
                return self

            def __exit__(self, *_):
                return False

            def read(self, _limit):
                return svg

        with patch("icons.urllib.request.urlopen", return_value=Response()):
            image = IconStore._download("https://bank.example.am/favicon.svg")
        self.assertEqual((image.width(), image.height()), (256, 256))
        self.assertEqual(image.pixelColor(128, 128).name(), "#336699")
        sized = drawn(b'<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16"><circle cx="8" cy="8" r="8" fill="#ff0000"/></svg>')
        self.assertEqual(sized.pixelColor(128, 128).name(), "#ff0000", "a small declared size still fills the icon")
        self.assertIsNone(drawn(b"<svg"))
        with patch.object(IconStore, "_download", side_effect=[self.image(16), image]) as download:
            self.store.fetch("bank.example.am")
        self.assertEqual(download.call_count, 2)
        stored = QImage(QUrl(self.store.cached("bank.example.am")).toLocalFile())
        self.assertEqual((stored.width(), stored.height()), (128, 128))
        self.assertEqual(stored.pixelColor(64, 64).name(), "#336699")

    def test_every_site_on_the_way_through_redirects_is_asked_for_an_icon(self):
        visit = (None, "https://accounts.google.com/v3/signin/identifier", ["mail.google.com", "accounts.google.com"])
        gmail = "https://mail.google.com/favicon.ico"
        with patch.object(IconStore, "_page", side_effect=lambda address: visit if address == "https://gmail.com/" else None), \
                patch.object(IconStore, "_download", side_effect=lambda address: self.image(256) if address == gmail else None) as download:
            self.assertTrue(self.store.fetch("gmail.com").startswith("file://"))
        tried = [call.args[0] for call in download.call_args_list]
        self.assertEqual(tried[-1], gmail, "the search stops at the full size Gmail icon")
        self.assertEqual(tried[:4], [f"https://gmail.com/{icon}" for icon in ("apple-touch-icon.png", "apple-touch-icon-precomposed.png", "favicon.svg", "favicon.ico")])

    def test_the_largest_picture_inside_an_icon_file_is_used(self):
        def png(size):
            buffer = QBuffer()
            buffer.open(QIODevice.OpenModeFlag.WriteOnly)
            self.image(size).save(buffer, "PNG")
            return bytes(buffer.data())
        pictures = [png(16), png(32)]
        header = struct.pack("<HHH", 0, 1, len(pictures))
        offset = 6 + 16 * len(pictures)
        entries = b""
        for size, data in zip((16, 32), pictures):
            entries += struct.pack("<BBBBHHII", size, size, 0, 0, 1, 32, len(data), offset)
            offset += len(data)
        image = largest(header + entries + b"".join(pictures))
        self.assertEqual((image.width(), image.height()), (32, 32))

    def test_a_tiny_favicon_is_used_only_when_nothing_larger_exists(self):
        with patch.object(IconStore, "_download", side_effect=[self.image(16), None, None, None, None, None, None, None]):
            icon = self.store.fetch("bank.example.am")
        self.assertTrue(icon.startswith("file://"), "a 16 pixel favicon beats a letter")
        with patch.object(IconStore, "_download", side_effect=[self.image(16), self.image(160)]) as download:
            self.store.fetch("shop.example.am")
        self.assertEqual(download.call_count, 2, "a full size icon further down wins and ends the search")
        stored = QImage(QUrl(self.store.cached("shop.example.am")).toLocalFile())
        self.assertEqual(stored.pixelColor(64, 64).name(), "#336699")

    def test_declared_icons_prefer_large_touch_icons_and_skip_what_cannot_be_used(self):
        html = """
            <link rel="stylesheet" href="/style.css">
            <link rel="icon" href="/favicon.ico" sizes="32x32">
            <LINK REL="apple-touch-icon" SIZES="120x120" HREF="/touch-120.png">
            <link href='https://www.gstatic.com/touch-180.png' rel='apple-touch-icon' sizes='180x180'>
            <link rel="shortcut icon" href=//cdn.example.com/plain.png>
            <link rel="icon" href="data:image/png;base64,AAAA">
            <link rel="icon" type="image/svg+xml" href="/logo.svg?v=2">
            <link rel="icon" href="http://insecure.example.com/i.png">
        """
        self.assertEqual(
            declared_icons(html, "https://www.google.com/gmail/about/"),
            ["https://www.gstatic.com/touch-180.png", "https://www.google.com/touch-120.png",
             "https://www.google.com/favicon.ico", "https://cdn.example.com/plain.png",
             "https://www.google.com/logo.svg?v=2"],
        )
        self.assertEqual(declared_icons("<link rel=icon>", "https://example.com/"), [])
        self.assertIn("https://www.google.com/logo.svg?v=2", declared_icons(html, "https://www.google.com/gmail/about/"))

    def test_pictures_named_in_meta_tags_come_after_link_icons(self):
        html = """
            <meta property="og:image" content="https://www.google.com/og.png">
            <meta itemprop="image" content="/images/branding/googleg/1x/googleg_standard_color_128dp.png">
            <meta name="msapplication-TileImage" content="/tile.png">
            <meta name="description" content="/not-a-picture.png">
            <meta property="og:image" content="data:image/png;base64,AAAA">
            <link rel="icon" href="/favicon.ico">
        """
        self.assertEqual(
            declared_icons(html, "https://www.google.com/"),
            ["https://www.google.com/favicon.ico", "https://www.google.com/tile.png",
             "https://www.google.com/images/branding/googleg/1x/googleg_standard_color_128dp.png",
             "https://www.google.com/og.png"],
        )

    def test_manifest_icons_come_largest_first_without_monochrome_or_insecure_ones(self):
        html = '<link rel="stylesheet" href="/a.css"><link rel="manifest" href="/static/app.webmanifest">'
        manifest = manifest_url(html, "https://mail.example.com/inbox")
        self.assertEqual(manifest, "https://mail.example.com/static/app.webmanifest")
        self.assertIsNone(manifest_url('<link rel="icon" href="/i.png">', "https://mail.example.com/"))
        text = json.dumps({"icons": [
            {"src": "icon-192.png", "sizes": "192x192"},
            {"src": "mono-512.png", "sizes": "512x512", "purpose": "monochrome"},
            {"src": "/icon-512.png", "sizes": "48x48 512x512", "purpose": "any maskable"},
            {"src": "http://mail.example.com/plain.png", "sizes": "1024x1024"},
            {"src": "data:image/png;base64,AAAA", "sizes": "256x256"},
            "broken",
            {"src": "icon-192.png", "sizes": "192x192"},
        ]})
        self.assertEqual(manifest_icons(text, manifest), ["https://mail.example.com/icon-512.png", "https://mail.example.com/static/icon-192.png"])
        self.assertEqual(manifest_icons("{not json", manifest), [])
        self.assertEqual(manifest_icons("[]", manifest), [])
        self.assertEqual(manifest_icons('{"icons": null}', manifest), [])

    def test_icons_the_page_and_its_manifest_name_are_tried_before_fixed_paths(self):
        page = ('<link rel="manifest" href="/app.webmanifest"><meta itemprop="image" content="/logo-128.png">'
                '<link rel="icon" href="/favicon.ico">', "https://bank.example.am/", [])
        listed = json.dumps({"icons": [{"src": "/icon-512.png", "sizes": "512x512"}]})
        with patch.object(IconStore, "_page", side_effect=lambda address: page if address == "https://bank.example.am/" else None), \
                patch.object(IconStore, "_text", return_value=listed) as text, \
                patch.object(IconStore, "_download", return_value=None) as download:
            self.assertEqual(self.store.fetch("bank.example.am"), "")
        text.assert_called_once_with("https://bank.example.am/app.webmanifest")
        tried = [call.args[0] for call in download.call_args_list]
        self.assertEqual(tried[:4], ["https://bank.example.am/favicon.ico", "https://bank.example.am/logo-128.png",
                                     "https://bank.example.am/icon-512.png", "https://bank.example.am/apple-touch-icon.png"])
        self.assertEqual(len(tried), len(set(tried)), "an address is asked for once")

    def test_wide_banners_are_not_taken_for_icons(self):
        class Response:
            def __init__(self, data):
                self.status = 200
                self.data = data

            def __enter__(self):
                return self

            def __exit__(self, *_):
                return False

            def read(self, _limit):
                return self.data

        def png(width, height):
            buffer = QBuffer()
            buffer.open(QIODevice.OpenModeFlag.WriteOnly)
            picture = QImage(width, height, QImage.Format.Format_ARGB32)
            picture.fill(QColor("#336699"))
            picture.save(buffer, "PNG")
            return bytes(buffer.data())

        for (width, height), usable in (((1200, 630), False), ((630, 1200), False), ((180, 160), True), ((180, 180), True)):
            with patch("icons.urllib.request.urlopen", return_value=Response(png(width, height))):
                image = IconStore._download("https://www.google.com/og.png")
            self.assertEqual(image is not None, usable, f"{width}x{height}")

    def test_a_small_icon_sits_sharp_in_the_middle_and_its_quality_is_kept(self):
        with patch.object(IconStore, "_download", side_effect=[self.image(32)] + [None] * 7):
            self.store.fetch("accounts.google.com")
        stored = QImage(QUrl(self.store.cached("accounts.google.com")).toLocalFile())
        self.assertEqual(stored.pixelColor(64, 64).name(), "#336699")
        self.assertEqual(stored.pixelColor(20, 64).name(), "#ffffff", "a 32 pixel icon is not stretched over the whole tile")
        self.assertEqual(self.store.sharpness("accounts.google.com"), 32)
        with patch.object(IconStore, "_download", return_value=self.image(256)):
            self.store.fetch("gmail.com")
        self.assertEqual(self.store.sharpness("gmail.com"), 256)
        self.assertEqual(self.store.sharpness("unknown.example"), 0)

    def test_unwritable_cache_is_not_an_error(self):
        blocker = Path(self.directory.name) / "file"
        blocker.write_text("")
        store = IconStore(blocker / "icons")
        with patch.object(IconStore, "_download", return_value=self.image(64)):
            self.assertEqual(store.fetch("example.com"), "")

    def test_a_quiet_refresh_leaves_the_list_usable_and_queues_a_second_one(self):
        root = SimpleNamespace(setProperty=Mock())
        fake = SimpleNamespace(
            locking=False, loading_entries=False, refreshing=False, refresh_again=False, session_generation=1,
            root=root, _reload_error="", client=SimpleNamespace(entries=Mock(return_value=[])), entriesLoaded=SimpleNamespace(emit=Mock()),
        )
        with patch("overlay.threading.Thread") as thread:
            Overlay.load_entries(fake, quiet=True)
            self.assertTrue(fake.refreshing)
            self.assertFalse(fake.loading_entries)
            root.setProperty.assert_not_called()
            Overlay.load_entries(fake, quiet=True)
            self.assertTrue(fake.refresh_again)
            self.assertEqual(thread.call_count, 1)

    def test_controller_shows_cached_icons_and_fetches_only_missing_ones(self):
        app = QApplication.instance() or QApplication([])
        store = SimpleNamespace(
            cached=lambda host: "file:///icons/a.png" if host == "a.example.com" else "",
            sharpness=lambda host: {"a.example.com": 128, "b.example.com": 64}.get(host, 0),
            wanted=lambda host: host == "b.example.com",
            fetch=Mock(return_value="file:///icons/b.png"),
        )
        root = SimpleNamespace(setProperty=Mock(), setEntries=Mock(), showError=Mock())
        fake = SimpleNamespace(
            session_generation=1, client=SimpleNamespace(unlocked=True, groups={"Work"}), loading_entries=True,
            root=root, _reload_error="",
            icons=store, fetching_icons=False, iconReady=SimpleNamespace(emit=Mock()), refresh_again=False,
        )
        fake.fetch_icons = lambda hosts: Overlay.fetch_icons(fake, hosts)
        entries = [{"urls": "androidapp://com.example.a\nhttps://a.example.com"}, {"urls": "https://b.example.com/x"}, {"urls": ""}]
        with patch("overlay.threading.Thread") as thread:
            Overlay._entries_loaded(fake, 1, entries)
            thread.call_args.kwargs["target"]()
        shown = root.setEntries.call_args.args[0]
        self.assertEqual([(entry["site"], entry["icon"]) for entry in shown],
                         [("a.example.com", "file:///icons/a.png"), ("b.example.com", ""), ("", "")])
        store.fetch.assert_called_once_with("b.example.com")
        fake.iconReady.emit.assert_called_once_with("b.example.com", "file:///icons/b.png", 64)
        self.assertEqual([entry["sites"] for entry in shown], ["a.example.com", "b.example.com", ""])
        self.assertFalse(fake.fetching_icons)


class KeysymTests(unittest.TestCase):
    def test_text_keysyms(self):
        self.assertEqual(keysym_for("a"), (ord("a"), False))
        self.assertEqual(keysym_for("A"), (ord("a"), True))
        self.assertEqual(keysym_for("?"), (ord("/"), True))
        self.assertEqual(keysym_for("я"), (0x01000000 + ord("я"), False))
        self.assertEqual(keysym_for("\n"), (0xFF0D, False))

    def test_uppercase_unicode_uses_unicode_keysym(self):
        self.assertEqual(keysym_for("Я"), (0x01000000 + ord("Я"), False))
        self.assertEqual(keysym_for("İ"), (0x01000000 + ord("İ"), False))


class TotpTests(unittest.TestCase):
    def test_overlay_idle_timeout_is_24_hours(self):
        self.assertEqual(OVERLAY_IDLE_TIMEOUT, 86400)

    def test_totp_period_defaults_and_custom_values(self):
        self.assertEqual(totp_period("JBSWY3DPEHPK3PXP"), 30)
        self.assertEqual(totp_period("otpauth://totp/test?secret=ABC&period=60"), 60)
        self.assertEqual(totp_period("otpauth://totp/test?secret=ABC&period=invalid"), 30)

    def test_totp_normalization_supports_secrets_and_otpauth_uris(self):
        self.assertEqual(
            normalize_totp("jbsw y3dp ehpk 3pxp", "Example Login"),
            "otpauth://totp/Example%20Login?secret=JBSWY3DPEHPK3PXP",
        )
        uri = normalize_totp(
            "otpauth://totp/Label?secret=KRSXG5DSMRVXIZLT&issuer=Example",
            "Ignored", 45, 7, "sha512",
        )
        parsed = urlsplit(uri)
        self.assertEqual(parsed.path, "/Label")
        self.assertEqual(parse_qs(parsed.query), {
            "secret": ["KRSXG5DSMRVXIZLT"],
            "issuer": ["Example"],
            "period": ["45"],
            "digits": ["7"],
            "algorithm": ["SHA512"],
        })
        self.assertEqual(totp_configuration(uri), {"period": 45, "digits": 7, "algorithm": "SHA512"})

    def test_totp_validation_rejects_malformed_configuration(self):
        for value, period, digits, algorithm in (
            ("otpauth://hotp/Label?secret=JBSWY3DPEHPK3PXP", 30, 6, "SHA1"),
            ("JBSWY3DPEHPK3PXP", 0, 6, "SHA1"),
            ("JBSWY3DPEHPK3PXP", 30, 5, "SHA1"),
            ("JBSWY3DPEHPK3PXP", 30, 6, "MD5"),
        ):
            with self.subTest(value=value, period=period, digits=digits, algorithm=algorithm):
                with self.assertRaises(TesseraError):
                    normalize_totp(value, "Example", period, digits, algorithm)


MASTER = "correct horse battery"
TOTP = "otpauth://totp/Mail?secret=JBSWY3DPEHPK3PXP"


class TesseraDaemon:
    def __init__(self):
        self.directory = tempfile.TemporaryDirectory(prefix="tessera-overlay-")
        self.socket = str(Path(self.directory.name) / "tessera.sock")
        with socket.socket() as probe:
            probe.bind(("127.0.0.1", 0))
            port = probe.getsockname()[1]
        self.process = subprocess.Popen(
            [
                shutil.which("tesserad"), "--state", str(Path(self.directory.name) / "state"), "--socket", self.socket,
                "--owner", str(os.getuid()), "--listen", f"127.0.0.1:{port}", "--advertise", "127.0.0.1",
            ],
            stdout=subprocess.DEVNULL,
        )
        deadline = time.monotonic() + 20
        while not Path(self.socket).exists():
            if time.monotonic() > deadline:
                self.stop()
                raise RuntimeError("tesserad did not start")
            time.sleep(0.05)
        self.request({"op": "init", "password": MASTER})

    def request(self, *requests):
        with socket.socket(socket.AF_UNIX) as connection:
            connection.connect(self.socket)
            reader = connection.makefile("rb")
            replies = []
            for request in requests:
                connection.sendall(json.dumps(request).encode() + b"\n")
                replies.append(json.loads(reader.readline()))
            return replies[-1]

    def kill(self):
        if self.process.poll() is None:
            self.process.kill()
        self.process.wait()

    def stop(self):
        self.kill()
        self.directory.cleanup()


class TesseraClientTests(unittest.TestCase):
    def setUp(self):
        if not shutil.which("tesserad"):
            self.skipTest("tesserad is required")
        self.daemon = TesseraDaemon()
        self.addCleanup(self.daemon.stop)
        self.socket = self.daemon.socket
        self.request = self.daemon.request
        self.client = TesseraClient(self.socket)
        self.addCleanup(self.client.close)
        self.client.unlock(MASTER)

    def save(self, title, kind="login", group="", path="", snapshot="", **values):
        return self.client.save_entry({
            "originalPath": path, "kind": kind, "group": group, "title": title, "values": values, "snapshot": snapshot,
        })

    def add(self, title, group="", username="", url="", totp=""):
        return self.save(title, group=group, username=username, password="secret-" + title, urls=url, totp=totp)

    def item(self, path):
        return self.request({"op": "unlock", "password": MASTER}, {"op": "item", "id": path})["ok"]

    def test_new_and_used_entries_come_back_as_recent(self):
        mail = self.add("Mail")
        time.sleep(0.01)
        self.add("Bank")
        recent = {entry["title"]: entry["recent"] for entry in self.client.entries()}
        self.assertGreater(recent["Bank"], recent["Mail"], "the newest entry is the most recent one")
        self.assertGreater(recent["Mail"], 0)
        time.sleep(0.01)
        self.client.mark_used(mail)
        recent = {entry["title"]: entry["recent"] for entry in self.client.entries()}
        self.assertGreater(recent["Mail"], recent["Bank"], "using an entry lifts it above a newer one")

    def test_unlock_needs_the_right_password_and_a_running_daemon(self):
        with self.assertRaisesRegex(TesseraError, "wrong password"):
            TesseraClient(self.socket).unlock("not it")
        with self.assertRaisesRegex(TesseraError, "not running"):
            TesseraClient(str(Path(self.daemon.directory.name) / "missing.sock")).unlock(MASTER)

    def test_entries_carry_searchable_metadata_and_every_group(self):
        self.add("Mail", "Work", "me@example.com", "https://mail.example.com", TOTP)
        self.add("Bank")
        self.save("Wi-Fi", kind="note", notes="ASUS")
        self.client.create_group("Empty")
        entries = self.client.entries()
        self.assertEqual([entry["title"] for entry in entries], ["Bank", "Mail", "Wi-Fi"])
        mail = entries[1]
        self.assertEqual(
            {key: mail[key] for key in ("kind", "url", "username", "group", "hasPassword", "hasTotp", "totpPeriod")},
            {"kind": "login", "url": "https://mail.example.com", "username": "me@example.com", "group": "Work",
             "hasPassword": True, "hasTotp": True, "totpPeriod": 30},
        )
        self.assertEqual(entries[0]["group"], "")
        self.assertEqual((entries[2]["kind"], entries[2]["hasPassword"]), ("note", False))
        self.assertEqual([entry["tags"] for entry in entries], ["", "totp", "note"])
        self.assertEqual(self.client.groups, {"Work", "Empty"})

    def test_a_wifi_entry_shows_its_network_name(self):
        router = self.add("Wi-Fi .", username=".", url="androidapp://com.android.settings")
        mail = self.add("Mail", username="me@example.com", url="https://mail.example.com")
        tags = {entry["title"]: entry["tags"] for entry in self.client.entries()}
        self.assertEqual(tags, {"Wi-Fi .": "wifi", "Mail": ""})
        fields, _ = self.client.details(router)
        self.assertEqual([(field["label"], field["value"]) for field in fields if field["name"] == "username"], [("Network", ".")])
        fields, _ = self.client.details(mail)
        self.assertEqual([field["label"] for field in fields if field["name"] == "username"], ["Username"])

    def test_values_come_one_at_a_time(self):
        path = self.add("Mail", username="me", totp=TOTP)
        self.assertEqual(self.client.value(path, "password"), "secret-Mail")
        self.assertEqual(self.client.value(path, "username"), "me")
        self.assertRegex(self.client.value(path, "totp"), r"^\d{6}$")
        self.assertTrue(self.client.value(path, "totpUri").startswith("otpauth://totp/"))
        bare = self.add("Bare")
        self.assertEqual(self.client.value(bare, "totpUri"), "")
        with self.assertRaisesRegex(TesseraError, "no username"):
            self.client.value(bare, "username")
        with self.assertRaisesRegex(TesseraError, "Unsupported"):
            self.client.value(bare, "notes")
        card = self.save("Bank", kind="card", **{"card.number": "4111 1111 1111 1111", "card.expiry": "08/29", "card.cvv": "123"})
        self.assertEqual(self.client.value(card, "card.number"), "4111 1111 1111 1111")
        self.assertEqual(self.client.value(card, "card.expiry"), "08/29")
        self.assertEqual(self.client.value(card, "card.cvv"), "123")
        with self.assertRaisesRegex(TesseraError, "no pin"):
            self.client.value(card, "card.pin")

    def test_every_website_is_edited_gets_https_and_moves_between_groups(self):
        path = self.add("Mail", "Work", url="one.example.com")
        reply = self.request(
            {"op": "unlock", "password": MASTER},
            {"op": "update", "id": path, "fields": [{"name": "urls", "value": "https://one.example.com\nhttps://two.example.com"}]},
        )
        self.assertIn("ok", reply)
        editable = self.client.editable(path)
        self.assertEqual(editable["values"]["urls"], "https://one.example.com\nhttps://two.example.com")
        websites = " new.example.com/login \n\nhttp://plain.example.com\nNEW.example.com/login\nandroidapp://com.example\nhttps://\n"
        self.save("Mail", path=path, snapshot=editable["snapshot"], username="me", password="new", urls=websites)
        entry = self.client.entries()[0]
        self.assertEqual((entry["group"], entry["username"], entry["url"]), ("", "me", "https://new.example.com/login"))
        self.assertEqual(entry["urls"], "https://new.example.com/login\nhttp://plain.example.com\nandroidapp://com.example")
        urls = next(field["value"] for field in self.item(path)["fields"] if field["name"] == "urls")
        self.assertEqual(urls, entry["urls"])

    def test_edits_made_elsewhere_are_not_overwritten(self):
        path = self.add("Mail")
        snapshot = self.client.editable(path)["snapshot"]
        self.request(
            {"op": "unlock", "password": MASTER},
            {"op": "update", "id": path, "fields": [{"name": "notes", "value": "changed elsewhere"}]},
        )
        with self.assertRaises(EditConflict):
            self.save("Mail", path=path, snapshot=snapshot, password="mine")
        self.assertEqual(self.client.value(path, "password"), "secret-Mail")
        with self.assertRaisesRegex(TesseraError, "not loaded completely"):
            self.save("Mail", path=path, password="mine")
        with self.assertRaisesRegex(TesseraError, "type cannot change"):
            self.save("Mail", kind="note", path=path, snapshot=self.client.editable(path)["snapshot"])

    def test_invalid_entries_are_refused_before_reaching_the_daemon(self):
        for arguments, message in (
            ({"title": " "}, "Title is required"),
            ({"title": "Mail", "username": "a\nb"}, "several lines"),
            ({"title": "Card", "kind": "card", "card.number": "4111\n1111"}, "several lines"),
            ({"title": "Mail", "group": "Work/Due"}, "cannot contain /"),
            ({"title": "Mail", "kind": "group"}, "Unknown entry type"),
        ):
            with self.subTest(message=message):
                with self.assertRaisesRegex(TesseraError, message):
                    self.save(**arguments)
        self.assertEqual(self.client.entries(), [])
        self.save("Without password")
        self.assertFalse(self.client.entries()[0]["hasPassword"])

    def test_groups_rename_and_delete_without_losing_entries(self):
        path = self.add("Mail", "Work")
        with self.assertRaisesRegex(TesseraError, "already exists"):
            self.client.create_group("Work")
        self.client.rename_group("Work", "Job")
        self.assertEqual(self.client.entries()[0]["group"], "Job")
        self.client.delete_group("Job")
        self.assertEqual(self.client.groups, set())
        self.assertEqual(self.client.entries()[0]["path"], path)
        self.assertEqual(self.client.entries()[0]["group"], "")
        with self.assertRaisesRegex(TesseraError, "no longer exists"):
            self.client.delete_group("Job")

    def test_deleted_entries_go_to_the_trash(self):
        path = self.add("Mail")
        self.client.delete_entry(path)
        self.assertEqual(self.client.entries(), [])
        trash = self.request({"op": "unlock", "password": MASTER}, {"op": "trashed"})["ok"]
        self.assertEqual([entry["id"] for entry in trash], [path])
        with self.assertRaisesRegex(TesseraError, "no longer exists"):
            self.client.delete_entry(path)

    def test_any_totp_format_the_daemon_reads_is_accepted(self):
        for value in ("key=JBSWY3DPEHPK3PXP&step=30&size=6", "steam://JBSWY3DPEHPK3PXP", "3132333435363738393031323334353637383930"):
            with self.subTest(value=value):
                self.assertEqual(normalize_totp(value, "Example"), value)
                path = self.add("Format " + value[:5], totp=value)
                self.assertTrue(self.client.value(path, "totpUri").startswith("otpauth://totp/"))
                self.assertTrue(self.client.value(path, "totp"))
        with self.assertRaisesRegex(TesseraError, "Base32"):
            self.save("Broken", password="secret", totp="otpauth://totp/x?secret=not!base32")

    def test_notes_cards_and_ssh_keys_round_trip_with_custom_fields_and_files(self):
        note = self.save("Wi-Fi", kind="note", notes="ASUS\ncorrect horse", totp=TOTP)
        card = self.save(
            "Visa", kind="card", group="Bank", notes="Daily card", **{
                "card.holder": "J DOE", "card.number": "4111 1111 1111 1111", "card.expiry": "04/29",
                "card.cvv": "123", "card.pin": "0000",
            },
        )
        key = self.save("Deploy", kind="ssh", **{
            "ssh.public": "ssh-ed25519 AAAA deploy", "ssh.private": "-----BEGIN KEY-----\nabc\n-----END KEY-----",
            "ssh.passphrase": "pass",
        })
        self.request(
            {"op": "unlock", "password": MASTER},
            {"op": "update", "id": card, "fields": [{"name": "custom.Bank phone", "value": "+1 555"}]},
            {"op": "attach", "id": card, "name": "card.png", "data": "aGVsbG8="},
        )
        kinds = {entry["title"]: (entry["kind"], entry["hasTotp"]) for entry in self.client.entries()}
        self.assertEqual(kinds, {"Wi-Fi": ("note", True), "Visa": ("card", False), "Deploy": ("ssh", False)})

        fields, attachments = self.client.details(card)
        self.assertEqual(
            [(field["name"], field["label"], field["secret"]) for field in fields],
            [("card.holder", "Card holder", False), ("card.number", "Card number", True), ("card.expiry", "Expiry", False),
             ("card.cvv", "CVV", True), ("card.pin", "PIN", True), ("notes", "Notes", False),
             ("custom.Bank phone", "Bank phone", False)],
        )
        self.assertEqual(fields[1]["value"], "4111 1111 1111 1111")
        self.assertEqual(attachments, [{"name": "card.png", "size": "5 B"}])
        note_fields, _ = self.client.details(note)
        self.assertEqual([(field["name"], field["multiline"]) for field in note_fields], [("notes", True)])
        key_fields, _ = self.client.details(key)
        self.assertEqual([field["name"] for field in key_fields], ["ssh.public", "ssh.private", "ssh.passphrase"])
        self.assertTrue(key_fields[1]["multiline"] and key_fields[1]["secret"])

        editable = self.client.editable(card)
        self.assertEqual(editable["kind"], "card")
        self.assertEqual(editable["values"], {
            "card.holder": "J DOE", "card.number": "4111 1111 1111 1111", "card.expiry": "04/29", "card.cvv": "123",
            "card.pin": "0000", "notes": "Daily card", "totp": "",
        })
        changed = dict(editable["values"], **{"card.pin": "", "card.number": "5500 0000 0000 0004"})
        self.save("Visa", kind="card", group="Bank", path=card, snapshot=editable["snapshot"], **changed)
        values = {field["name"]: field["value"] for field in self.client.details(card)[0]}
        self.assertNotIn("card.pin", values)
        self.assertEqual(values["card.number"], "5500 0000 0000 0004")
        self.assertEqual(values["custom.Bank phone"], "+1 555")
        self.assertEqual(self.client.editable(note)["values"]["notes"], "ASUS\ncorrect horse")
        self.assertTrue(self.client.editable(note)["values"]["totp"].startswith("otpauth://totp/"))

    def test_passkeys_show_as_one_line_and_survive_edits(self):
        path = self.add("Shop", username="me@shop.test", url="https://shop.test")
        passkey = [
            {"name": "passkey.rp", "value": "shop.test"}, {"name": "passkey.id", "value": "AAEC"},
            {"name": "passkey.user", "value": "dXNlcg"}, {"name": "passkey.name", "value": "me@shop.test"},
            {"name": "passkey.key", "value": "private-key-bytes", "protected": True},
        ]
        self.request({"op": "unlock", "password": MASTER}, {"op": "update", "id": path, "fields": passkey})
        fields, _ = self.client.details(path)
        self.assertEqual(
            [(field["name"], field["value"]) for field in fields if field["name"].startswith("passkey")],
            [("passkey", "shop.test  ·  me@shop.test")],
        )
        self.assertNotIn("private-key-bytes", json.dumps(fields))
        editable = self.client.editable(path)
        self.save("Shop", path=path, snapshot=editable["snapshot"], **dict(editable["values"], password="changed"))
        stored = {field["name"]: field["value"] for field in self.item(path)["fields"]}
        self.assertEqual(stored["passkey.rp"], "shop.test")
        self.assertEqual(self.client.value(path, "password"), "changed")

    def test_sms_codes_are_read_only_by_an_unlocked_session(self):
        self.assertEqual(self.client.codes(), [])
        self.client.lock_session()
        with self.assertRaises(UnlockRequired):
            self.client.codes()

    def test_generated_passwords_are_kept_until_a_login_takes_them(self):
        strong = self.client.strong_password()
        self.assertRegex(strong, r"^[A-Za-z0-9]{6}-[A-Za-z0-9]{6}-[A-Za-z0-9]{6}$")
        self.client.keep_generated(strong, "Sign up \u2014 Shop\n" + "x" * 400)
        self.client.keep_generated("other-secret", "  ")
        kept = self.client.generated()
        self.assertEqual([item["password"] for item in kept], ["other-secret", strong])
        self.assertEqual(kept[0]["place"], "")
        self.assertEqual(kept[1]["place"], ("Sign up \u2014 Shop" + "x" * 400)[:256])
        self.save("Shop", password=strong)
        self.assertEqual([item["password"] for item in self.client.generated()], ["other-secret"])
        self.client.forget_generated(kept[0]["id"])
        self.assertEqual(self.client.generated(), [])
        self.client.lock_session()
        with self.assertRaises(UnlockRequired):
            self.client.generated()

    def test_qr_import_sets_the_totp_of_an_entry(self):
        path = self.add("Mail")
        normalized = self.client.import_totp(path, "jbsw y3dp ehpk 3pxp")
        self.assertEqual(normalized, "otpauth://totp/Imported%20TOTP?secret=JBSWY3DPEHPK3PXP")
        self.assertTrue(self.client.entries()[0]["hasTotp"])

    def test_locking_cancelling_and_a_restarted_daemon_require_unlocking(self):
        path = self.add("Mail")
        self.client.lock_session()
        self.assertFalse(self.client.unlocked)
        with self.assertRaises(UnlockRequired):
            self.client.value(path, "password")
        self.client.unlock(MASTER)
        self.client.cancel()
        with self.assertRaises(UnlockRequired):
            self.client.entries()
        self.client.unlock(MASTER)
        self.daemon.kill()
        with self.assertRaises(UnlockRequired):
            self.client.entries()
        self.assertFalse(self.client.unlocked)


class TargetMetadataTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.app = QApplication.instance() or QApplication([])

    def test_kwin_script_follows_the_target_window_and_its_caption(self):
        engine = QJSEngine()
        engine.evaluate("""
            var sent = []
            var activationHandler = null
            var removalHandler = null
            function signal() {
                return {
                    handlers: [],
                    connect: function(handler) { this.handlers.push(handler) },
                    disconnect: function(handler) { this.handlers = this.handlers.filter(function(known) { return known !== handler }) },
                    emit: function() { this.handlers.forEach(function(handler) { handler() }) }
                }
            }
            function window(id, caption, resourceClass) {
                return {
                    normalWindow: true,
                    internalId: id,
                    caption: caption,
                    resourceClass: resourceClass,
                    desktopFileName: resourceClass,
                    captionChanged: signal()
                }
            }
            var first = window("window-one", "GitHub — Mozilla Firefox", "firefox")
            var second = window("window-two", "GitLab", "org.example.Browser")
            var overlay = window("overlay", "Tessera", "dev.panzer.tessera.Overlay")
            overlay.desktopFileName = "dev.panzer.tessera.Overlay"
            var additionHandler = null
            var workspace = {
                activeWindow: first,
                windowActivated: { connect: function(handler) { activationHandler = handler } },
                windowRemoved: { connect: function(handler) { removalHandler = handler } },
                windowAdded: { connect: function(handler) { additionHandler = handler } },
                windowList: function() { return [first, second] },
                clientArea: function(area, window) { return { x: 1920, y: 40, width: 2560, height: 1400 } }
            }
            var KWin = { PlacementArea: 0 }
            function callDBus() { sent.push(Array.prototype.slice.call(arguments).slice(-4)) }
        """)
        result = engine.evaluate(Path(__file__).with_name("kwin-target.js").read_text(encoding="utf-8"))
        self.assertFalse(result.isError(), result.toString())

        def sent():
            return engine.evaluate("sent").toVariant()

        self.assertEqual(sent(), [["window-one", "GitHub — Mozilla Firefox", "firefox", "firefox"]])
        engine.evaluate('first.caption = "GitLab — Mozilla Firefox"; first.captionChanged.emit()')
        self.assertEqual(sent()[-1], ["window-one", "GitLab — Mozilla Firefox", "firefox", "firefox"])

        engine.evaluate("activationHandler(second)")
        self.assertEqual(sent()[-1], ["window-two", "GitLab", "org.example.Browser", "org.example.Browser"])
        self.assertEqual(engine.evaluate("first.captionChanged.handlers.length").toInt(), 0)
        count = len(sent())
        engine.evaluate('first.caption = "Ignored"; first.captionChanged.emit()')
        self.assertEqual(len(sent()), count)

        engine.evaluate("""
            overlay.frameGeometry = { x: 2700, y: 600, width: 500, height: 120 }
            overlay.frameGeometryChanged = signal()
            additionHandler(overlay)
        """)
        self.assertEqual(engine.evaluate("[overlay.frameGeometry.x, overlay.frameGeometry.y]").toVariant(), [2950, 500])
        engine.evaluate("""
            overlay.frameGeometry = { x: 2950, y: 420, width: 500, height: 380 }
            overlay.frameGeometryChanged.emit()
        """)
        self.assertEqual(engine.evaluate("[overlay.frameGeometry.y, overlay.frameGeometry.height]").toVariant(), [500, 380])
        engine.evaluate("""
            overlay.move = true
            overlay.frameGeometry = { x: 100, y: 100, width: 500, height: 380 }
            overlay.frameGeometryChanged.emit()
        """)
        self.assertEqual(engine.evaluate("overlay.frameGeometry.y").toInt(), 100)
        engine.evaluate("additionHandler(first)")
        self.assertEqual(engine.evaluate("first.frameGeometry === undefined").toBool(), True)

        engine.evaluate("activationHandler(overlay)")
        self.assertEqual(sent()[-1], ["window-two", "GitLab", "org.example.Browser", "org.example.Browser"])
        engine.evaluate("removalHandler(second); activationHandler(null)")
        self.assertEqual(sent()[-1], ["window-two", "GitLab", "org.example.Browser", "org.example.Browser"])

    def test_target_changed_forgets_the_last_search_only_for_another_window(self):
        fake = SimpleNamespace(
            current_target="window-id",
            last_search="github",
            root=SimpleNamespace(setTargetContext=Mock()),
        )
        Overlay.targetChanged(fake, "window-id", "New caption", "browser", "browser.desktop")
        self.assertEqual(fake.last_search, "github")
        fake.root.setTargetContext.assert_called_once_with("New caption", "browser", "browser.desktop")

        Overlay.targetChanged(fake, "other-window", "Other", "editor", "editor.desktop")
        self.assertEqual((fake.current_target, fake.last_search), ("other-window", ""))
        fake.root.setTargetContext.assert_called_with("Other", "editor", "editor.desktop")


class OverlayLogicTests(unittest.TestCase):
    def test_entries_untouched_for_a_month_are_not_recent(self):
        now = time.time()
        fresh = {"used": int((now - 60) * 1000), "modified": 0}
        old = {"used": int((now - RECENT_SECONDS - 60) * 1000), "modified": int((now - RECENT_SECONDS - 120) * 1000)}
        self.assertGreater(touched(fresh, now), 0)
        self.assertEqual(touched(old, now), 0)

    def service_dirs(self, *commands):
        root = tempfile.TemporaryDirectory()
        self.addCleanup(root.cleanup)
        directories = []
        for index, command in enumerate(commands):
            directory = Path(root.name) / str(index)
            if command is not None:
                service = directory / "dbus-1" / "services" / "dev.panzer.tessera.Overlay.service"
                service.parent.mkdir(parents=True)
                service.write_text(f"[D-BUS Service]\nName=dev.panzer.tessera.Overlay\nExec={command}\n")
            directories.append(str(directory))
        return patch.dict(os.environ, {"XDG_DATA_DIRS": ":".join(directories)})

    def test_installed_command_comes_from_the_first_service_file(self):
        with self.service_dirs(None, "/nix/store/new/bin/tessera-overlay", "/nix/store/old/bin/tessera-overlay"):
            self.assertEqual(installed_command(), "/nix/store/new/bin/tessera-overlay")
        with self.service_dirs(None):
            self.assertIsNone(installed_command())
        with self.service_dirs(OWN_COMMAND, "/nix/store/new/bin/tessera-overlay"):
            own = Path(os.environ["XDG_DATA_DIRS"].split(":")[0])
            self.assertEqual(installed_command(), OWN_COMMAND)
            with patch("overlay.OWN_SHARE", own.resolve()):
                self.assertEqual(installed_command(), "/nix/store/new/bin/tessera-overlay", "the wrapper puts its own package first")

    def test_overlay_hands_over_to_a_newer_install_only_when_idle(self):
        fake = SimpleNamespace(busy=False)
        fake._busy = lambda: fake.busy
        with self.service_dirs("/nix/store/new/bin/tessera-overlay"), \
                patch("overlay.QDBusInterface") as bus, patch("overlay.QApplication") as application:
            fake.busy = True
            Overlay._restart_if_updated(fake)
            application.instance.return_value.quit.assert_not_called()
            fake.busy = False
            Overlay._restart_if_updated(fake)
            bus.return_value.call.assert_called_once_with("ReloadConfig")
            application.instance.return_value.quit.assert_called_once()
        with self.service_dirs(OWN_COMMAND), patch("overlay.QApplication") as application:
            Overlay._restart_if_updated(fake)
            application.instance.return_value.quit.assert_not_called()

    def test_overlay_is_busy_while_shown_typing_or_holding_the_clipboard(self):
        idle = dict(typing_active=False, pending_value=False, reading_value=False, _clipboard_value=None)

        def state(visible=False, **values):
            return SimpleNamespace(root=SimpleNamespace(property=lambda name: visible), **{**idle, **values})

        self.assertFalse(Overlay._busy(state()))
        for name, value in (("visible", True), ("typing_active", True), ("pending_value", True), ("reading_value", True), ("_clipboard_value", "secret")):
            with self.subTest(name=name):
                self.assertTrue(Overlay._busy(state(**{name: value})))

    def test_generator_honours_length_character_sets_and_exclusions(self):
        value = Overlay.generate_value(48, True, True, True, True, True)
        self.assertEqual(len(value), 48)
        self.assertTrue(any(character in string.ascii_lowercase for character in value))
        self.assertTrue(any(character in string.ascii_uppercase for character in value))
        self.assertTrue(any(character in string.digits for character in value))
        self.assertTrue(any(character in string.punctuation for character in value))
        self.assertFalse(set(value) & set("Il1O0o|`"))
        digits = Overlay.generate_value(16, False, False, True, False, False)
        self.assertTrue(digits.isdigit())
        self.assertEqual(Overlay.generate_value(16, False, False, False, False, False), "")

    def test_changed_or_lost_target_fails_closed_without_clipboard_fallback(self):
        copied = []
        typed = []
        statuses = []
        fake = SimpleNamespace(
            value_generation=1,
            current_target="new-window",
            copy_value=copied.append,
            typer=SimpleNamespace(type_text=lambda value, *_: typed.append(value)),
            root=SimpleNamespace(showStatus=statuses.append),
        )
        Overlay._type_or_copy(fake, 1, "old-window", "secret")
        self.assertEqual(copied, [])
        self.assertEqual(typed, [])
        self.assertIn("nothing was copied", statuses[-1])

        for expected, current in (("old-window", ""), ("", "")):
            with self.subTest(expected=expected, current=current):
                fake.current_target = current
                Overlay._type_or_copy(fake, 1, expected, "secret")
                self.assertEqual(copied, [])
                self.assertEqual(typed, [])

        fake.current_target = "old-window"
        Overlay._type_or_copy(fake, 1, "old-window", "secret")
        self.assertEqual(typed, ["secret"])
        self.assertEqual(copied, [])

    def test_cancelled_action_never_reaches_the_typer(self):
        typed = []
        fake = SimpleNamespace(
            value_generation=2,
            current_target="window",
            copy_value=lambda _value: None,
            typer=SimpleNamespace(type_text=lambda value, *_: typed.append(value)),
            root=SimpleNamespace(showStatus=lambda _message: None),
        )
        Overlay._type_or_copy(fake, 1, "window", "secret")
        self.assertEqual(typed, [])

    def test_copy_action_marks_the_entry_used(self):
        fake = SimpleNamespace(
            value_generation=1,
            pending_value=True,
            reading_value=True,
            mark_used=Mock(),
            root=SimpleNamespace(hide=Mock(), setProperty=Mock()),
            copy_value=Mock(),
        )
        Overlay._value_fetched(fake, 1, "/Work/GitHub", "password", "secret", "copy", 0.0)
        fake.mark_used.assert_called_once_with("/Work/GitHub")
        fake.copy_value.assert_called_once_with("secret", True)

    def test_autotype_rejects_control_characters_in_password_and_totp(self):
        for field in ("password", "totp"):
            with self.subTest(field=field):
                fake = SimpleNamespace(
                    value_generation=1,
                    pending_value=True,
                    reading_value=True,
                    failed=Mock(),
                    mark_used=Mock(),
                    root=SimpleNamespace(hide=Mock(), setProperty=Mock()),
                )
                Overlay._value_fetched(fake, 1, "/Work/GitHub", field, "one\ttwo\n", "type", 0.0)
                fake.failed.emit.assert_called_once()
                self.assertIn("Auto-Type is disabled", fake.failed.emit.call_args.args[0])
                fake.mark_used.assert_not_called()
                fake.root.hide.assert_not_called()

    def test_expired_totp_response_is_not_copied(self):
        fake = SimpleNamespace(
            value_generation=1,
            pending_value=True,
            reading_value=True,
            failed=Mock(),
            mark_used=Mock(),
            copy_value=Mock(),
            root=SimpleNamespace(hide=Mock(), setProperty=Mock()),
        )
        Overlay._value_fetched(fake, 1, "/Work/GitHub", "totp", "123456", "copy", time.time() - 1)
        fake.copy_value.assert_not_called()
        fake.failed.emit.assert_called_once()
        fake.mark_used.assert_not_called()

    def test_show_refreshes_activity_and_only_24h_inactivity_locks(self):
        fake = SimpleNamespace(last_activity=0.0, _show=Mock())
        with patch("overlay.time.monotonic", return_value=100.0), patch("overlay.QTimer.singleShot"):
            Overlay.show(fake)
        self.assertEqual(fake.last_activity, 100.0)

        fake = SimpleNamespace(
            locking=False,
            loading_entries=False,
            client=SimpleNamespace(unlocked=True),
            last_activity=1000.0,
            _lock_session=Mock(),
        )
        with patch("overlay.time.monotonic", return_value=1000.0 + OVERLAY_IDLE_TIMEOUT - 1):
            Overlay._check_inactivity(fake)
        fake._lock_session.assert_not_called()
        with patch("overlay.time.monotonic", return_value=1000.0 + OVERLAY_IDLE_TIMEOUT):
            Overlay._check_inactivity(fake)
        fake._lock_session.assert_called_once_with(False)

    def test_totp_refresh_is_queued_and_late_path_or_generation_is_discarded(self):
        fake = SimpleNamespace(
            loading_entries=False,
            locking=False,
            reading_value=True,
            details_path="/Work/GitHub",
            details_refresh_pending=False,
        )
        with patch("overlay.threading.Thread") as thread:
            Overlay.load_details(fake, "/Work/GitHub", True, True, 30)
        self.assertTrue(fake.details_refresh_pending)
        thread.assert_not_called()

        fake.reading_value = False
        fake.loading_entries = False
        fake.client = SimpleNamespace(unlocked=True)
        fake.details_has_totp = True
        fake.details_period = 30
        fake.load_details = Mock()
        Overlay._refresh_queued_details(fake)
        fake.load_details.assert_called_once_with("/Work/GitHub", True, True, 30)

        fake = SimpleNamespace(
            details_generation=2,
            details_path="/Work/New",
            reading_value=True,
            locking=False,
            client=SimpleNamespace(unlocked=True),
            root=SimpleNamespace(setDetails=Mock(), setDetailsTotp=Mock(), setProperty=Mock()),
        )
        Overlay._details_loaded(fake, 1, "/Work/Old", [], [], "123456", True, time.time() + 30)
        self.assertTrue(fake.reading_value)
        fake.root.setDetailsTotp.assert_not_called()

    def test_details_load_fields_once_and_refresh_only_the_totp(self):
        fields = [{"name": "notes", "label": "Notes", "value": "text", "secret": False, "multiline": True}]
        attachments = [{"name": "a.txt", "size": "1 B"}]
        fake = SimpleNamespace(
            loading_entries=False, locking=False, reading_value=False, details_path="/Note",
            details_generation=0, details_refresh_pending=False, root=SimpleNamespace(setProperty=Mock()),
            client=SimpleNamespace(details=Mock(return_value=(fields, attachments)), value=Mock(return_value="123456")),
            detailsLoaded=SimpleNamespace(emit=Mock()), detailsFailed=SimpleNamespace(emit=Mock()),
            _refresh_queued_details=Mock(),
        )
        for silent in (False, True):
            with patch("overlay.threading.Thread") as thread:
                Overlay.load_details(fake, "/Note", True, silent, 30)
                thread.call_args.kwargs["target"]()
            fake.reading_value = False
        fake.client.details.assert_called_once_with("/Note")
        first, second = [call.args for call in fake.detailsLoaded.emit.call_args_list]
        self.assertEqual(first[:6], (1, "/Note", fields, attachments, "123456", False))
        self.assertEqual(second[:6], (2, "/Note", [], [], "123456", True))
        self.assertGreater(second[6], time.time())

        fake.root = SimpleNamespace(setDetails=Mock(), setDetailsTotp=Mock(), setProperty=Mock())
        fake.client.unlocked = True
        fake.reading_value = True
        fake.mark_used = Mock()
        with patch("overlay.QTimer"):
            Overlay._details_loaded(fake, 2, "/Note", [], [], "654321", True, 99.0)
        fake.root.setDetailsTotp.assert_called_once_with("/Note", "654321", 99.0)
        fake.root.setDetails.assert_not_called()
        fake.mark_used.assert_not_called()

        fake.details_generation = 3
        fake.reading_value = True
        with patch("overlay.QTimer"):
            Overlay._details_loaded(fake, 3, "/Note", fields, attachments, "654321", False, 99.0)
        fake.mark_used.assert_called_once_with("/Note")

    def test_mutation_failure_reloads_entries_and_preserves_error(self):
        fake = SimpleNamespace(
            session_generation=1,
            locking=False,
            reading_value=True,
            client=SimpleNamespace(unlocked=True),
            root=SimpleNamespace(showError=Mock()),
            load_entries=Mock(),
            _reload_error="",
        )
        Overlay._mutation_failed(fake, 1, "injected failure")
        self.assertFalse(fake.reading_value)
        self.assertEqual(fake._reload_error, "injected failure")
        fake.root.showError.assert_called_once_with("injected failure")
        fake.load_entries.assert_called_once_with()

    def test_clipboard_clear_does_not_remove_external_or_newer_values(self):
        app = QApplication.instance() or QApplication([])
        clipboard = QApplication.clipboard()
        fake = SimpleNamespace(_clipboard_value=None, _clipboard_generation=0)
        fake.clear_clipboard = lambda: Overlay.clear_clipboard(fake)
        try:
            Overlay.copy_value(fake, "first")
            Overlay.copy_value(fake, "second")
            self.assertEqual(clipboard.text(), "second")
            clipboard.setText("external")
            fake.clear_clipboard()
            self.assertEqual(clipboard.text(), "external")
            Overlay.copy_value(fake, "third")
            fake.clear_clipboard()
            self.assertEqual(clipboard.text(), "")
        finally:
            clipboard.clear()

    def test_password_and_totp_clipboard_use_kde_secret_hint(self):
        app = QApplication.instance() or QApplication([])
        clipboard = QApplication.clipboard()
        fake = SimpleNamespace(_clipboard_value=None, _clipboard_generation=0)
        try:
            Overlay.copy_value(fake, "secret", True)
            data = clipboard.mimeData()
            self.assertTrue(data.hasFormat("x-kde-passwordManagerHint"))
            self.assertEqual(bytes(data.data("x-kde-passwordManagerHint")), b"secret")
            Overlay.copy_value(fake, "public", False)
            self.assertFalse(clipboard.mimeData().hasFormat("x-kde-passwordManagerHint"))
        finally:
            clipboard.clear()

    def test_sms_codes_are_copied_as_secrets_and_typed_like_other_values(self):
        fake = SimpleNamespace(
            locking=False, reading_value=False, loading_entries=False, typing_active=False, value_generation=4,
            pending_value=False, root=SimpleNamespace(setProperty=Mock(), hide=Mock()), mark_used=Mock(),
            copy_value=Mock(), failed=SimpleNamespace(emit=Mock()), current_target="window",
        )
        fake._value_fetched = lambda *arguments: Overlay._value_fetched(fake, *arguments)
        Overlay.select_sms(fake, "482913", "copy")
        fake.copy_value.assert_called_once_with("482913", True)
        fake.root.hide.assert_called_once_with()
        fake.mark_used.assert_not_called()
        fake.typing_active = True
        Overlay.select_sms(fake, "482913", "type")
        self.assertEqual(fake.copy_value.call_count, 1)

    def test_a_fresh_password_is_kept_before_it_is_typed_or_copied(self):
        events = []
        fake = SimpleNamespace(
            locking=False, reading_value=False, loading_entries=False, typing_active=False, value_generation=0,
            pending_value=False, root=SimpleNamespace(setProperty=Mock()),
            client=SimpleNamespace(keep_generated=lambda password, place: events.append(("keep", password, place))),
            valueFailed=SimpleNamespace(emit=Mock()),
        )
        fake._value_fetched = lambda *arguments: events.append(("use",) + arguments)
        fake.generatedKept = SimpleNamespace(emit=lambda *arguments: Overlay._generated_kept(fake, *arguments))
        immediate = lambda target, daemon: SimpleNamespace(start=target)
        with patch("overlay.threading.Thread", side_effect=immediate):
            Overlay.use_generated(fake, "", "fresh-secret", "Shop", "type")
            fake.reading_value = False
            Overlay.use_generated(fake, "kept-id", "kept-secret", "Bank", "copy")
        self.assertEqual(events, [
            ("keep", "fresh-secret", "Shop"),
            ("use", 1, "", "password", "fresh-secret", "type", 0.0),
            ("use", 2, "", "password", "kept-secret", "copy", 0.0),
        ])

        fake.client.keep_generated = Mock(side_effect=UnlockRequired("Unlock the vault"))
        fake.reading_value = False
        with patch("overlay.threading.Thread", side_effect=immediate):
            Overlay.use_generated(fake, "", "lost-secret", "Shop", "type")
        fake.valueFailed.emit.assert_called_once_with(3, "")
        self.assertEqual(len(events), 3)

    def test_expired_details_totp_copy_is_rejected_by_controller(self):
        fake = SimpleNamespace(copy_value=Mock(), root=SimpleNamespace(showStatus=Mock()))
        Overlay.copy_with_message(fake, "123456", "TOTP copied", time.time() - 1, True)
        fake.copy_value.assert_not_called()
        self.assertIn("expired", fake.root.showStatus.call_args.args[0])


class RemoteTyperTests(unittest.TestCase):
    def test_sync_dbus_error_removes_response_handler(self):
        bus = SimpleNamespace(connect=Mock(), disconnect=Mock())
        handler = Mock()
        failures = []
        typer = SimpleNamespace(
            bus=bus,
            handlers={},
            _generation=0,
            _request_path=lambda token: "/request/" + token,
            _fail=lambda message, *_: failures.append(message),
        )
        typer._response = lambda *args: RemoteTyper._response(typer, *args)
        typer._remove_handler = lambda *args: RemoteTyper._remove_handler(typer, *args)
        typer._request_timeout = lambda *args: RemoteTyper._request_timeout(typer, *args)
        interface = SimpleNamespace(call=Mock(return_value=SimpleNamespace(
            type=lambda: QDBusMessage.MessageType.ErrorMessage,
            errorMessage=lambda: "portal unavailable",
        )))
        with patch("typer.QDBusInterface", return_value=interface):
            RemoteTyper._call(
                typer, "RemoteDesktop", "", "CreateSession", handler, {"handle_token": "token"},
            )
        self.assertEqual(failures, ["portal unavailable"])
        self.assertEqual(typer.handlers, {})
        bus.disconnect.assert_called_once()
        typer._response("/request/token", 0, {})
        handler.assert_not_called()

    def test_create_session_requires_expected_handle(self):
        typer = SimpleNamespace(
            session_path="/expected/session",
            restore_token="",
            _call=Mock(),
            _selected=Mock(),
            _fail=Mock(),
        )
        RemoteTyper._created(typer, {})
        typer._fail.assert_called_once_with("Unexpected remote input session")
        typer._call.assert_not_called()

    def test_event_driven_typing_stops_when_target_guard_fails(self):
        typer = SimpleNamespace(
            _generation=1,
            _index=0,
            text="ab",
            _typing_guard=None,
            _send_keysym=Mock(),
            _fail=Mock(),
        )
        typer._type_next = lambda generation: RemoteTyper._type_next(typer, generation)
        with patch("typer.QTimer.singleShot") as timer:
            RemoteTyper._type_next(typer, 1)
            self.assertEqual(typer._index, 1)
            self.assertEqual(typer._send_keysym.call_count, 2)
            callback = timer.call_args.args[1]
            typer._typing_guard = lambda: False
            callback()
        typer._fail.assert_called_once_with("Window changed during Auto-Type. Typing stopped.", 1)
        self.assertEqual(typer._send_keysym.call_count, 2)

    def test_cancel_disconnects_handlers_and_invalidates_callbacks(self):
        receiver = SimpleNamespace(response=Mock())
        typer = SimpleNamespace(
            bus=SimpleNamespace(disconnect=Mock()),
            handlers={"/request/token": (Mock(), receiver, 0)},
            _generation=0,
            text="secret",
            session_path="",
            _index=1,
            _typing_guard=Mock(),
            _close_session=Mock(),
            finished=Mock(),
        )
        typer._invalidate = lambda: RemoteTyper._invalidate(typer)
        RemoteTyper.cancel(typer)
        self.assertEqual(typer._generation, 1)
        self.assertEqual(typer.handlers, {})
        self.assertEqual(typer.text, "")
        typer.bus.disconnect.assert_called_once()
        typer.finished.emit.assert_called_once_with()


class OverlayTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.app = QApplication.instance() or QApplication([])
        cls.engine = QQmlApplicationEngine()
        cls.engine.warnings.connect(lambda warnings: [print(warning.toString()) for warning in warnings])
        cls.engine.load(QUrl.fromLocalFile(str(Path(__file__).with_name("Overlay.qml"))))
        if not cls.engine.rootObjects():
            raise RuntimeError("Cannot load Overlay.qml")
        cls.root = cls.engine.rootObjects()[0]
        cls.root.valueSelected.connect(cls.record_selection)
        cls.root.copyValueRequested.connect(cls.record_copy)
        cls.root.urlOpenRequested.connect(cls.record_url)
        cls.root.detailsRequested.connect(cls.record_details)
        cls.root.totpImportRequested.connect(cls.record_totp_import)
        cls.root.generateRequested.connect(cls.record_generation)
        cls.root.saveEntryRequested.connect(cls.record_save)
        cls.root.unlockRequested.connect(cls.record_unlock)
        cls.root.entryDeleteRequested.connect(cls.record_entry_delete)
        cls.root.groupCreateRequested.connect(cls.record_group_create)
        cls.root.groupRenameRequested.connect(cls.record_group_rename)
        cls.root.groupDeleteRequested.connect(cls.record_group_delete)
        cls.root.smsCodeSelected.connect(cls.record_sms)
        cls.generated_requests = []
        cls.generated_uses = []
        cls.generated_forgets = []
        cls.root.generatedRequested.connect(lambda: cls.generated_requests.append("list"))
        cls.root.freshPasswordRequested.connect(lambda: cls.generated_requests.append("fresh"))
        cls.root.generatedUseRequested.connect(lambda *arguments: cls.generated_uses.append(arguments))
        cls.root.generatedForgetRequested.connect(cls.generated_forgets.append)
        cls.sms_selections = []
        cls.selected_values = []
        cls.copied_values = []
        cls.copy_metadata = []
        cls.opened_urls = []
        cls.detail_requests = []
        cls.totp_imports = []
        cls.generated_values = []
        cls.saved_entries = []
        cls.saved_snapshots = []
        cls.unlock_passwords = []
        cls.deleted_entries = []
        cls.created_groups = []
        cls.renamed_groups = []
        cls.deleted_groups = []

    @classmethod
    def record_selection(cls, path, field, action, _totp_period):
        cls.selected_values.append((path, field, action))

    @classmethod
    def record_copy(cls, value, message, valid_until, sensitive):
        cls.copied_values.append((value, message))
        cls.copy_metadata.append((valid_until, sensitive))

    @classmethod
    def record_url(cls, url):
        cls.opened_urls.append(url)

    @classmethod
    def record_details(cls, path, has_totp, silent, _totp_period):
        cls.detail_requests.append((path, has_totp, silent))

    @classmethod
    def record_totp_import(cls, path, uri):
        cls.totp_imports.append((path, uri))

    @classmethod
    def record_generation(cls, *arguments):
        cls.generated_values.append(arguments)

    @classmethod
    def record_save(cls, request):
        request = request.toVariant() if hasattr(request, "toVariant") else dict(request)
        cls.saved_snapshots.append(request.pop("snapshot"))
        cls.saved_entries.append(request)

    @classmethod
    def record_sms(cls, code, action):
        cls.sms_selections.append((code, action))

    @classmethod
    def record_unlock(cls, password):
        cls.unlock_passwords.append(password)

    @classmethod
    def record_entry_delete(cls, path):
        cls.deleted_entries.append(path)

    @classmethod
    def record_group_create(cls, path):
        cls.created_groups.append(path)

    @classmethod
    def record_group_rename(cls, old_path, new_path):
        cls.renamed_groups.append((old_path, new_path))

    @classmethod
    def record_group_delete(cls, path):
        cls.deleted_groups.append(path)

    def setUp(self):
        self.selected_values.clear()
        self.copied_values.clear()
        self.copy_metadata.clear()
        self.opened_urls.clear()
        self.detail_requests.clear()
        self.totp_imports.clear()
        self.generated_values.clear()
        self.saved_entries.clear()
        self.saved_snapshots.clear()
        self.unlock_passwords.clear()
        self.deleted_entries.clear()
        self.created_groups.clear()
        self.renamed_groups.clear()
        self.deleted_groups.clear()
        self.sms_selections.clear()
        self.generated_requests.clear()
        self.generated_uses.clear()
        self.generated_forgets.clear()
        self.root.setSmsCodes([])
        self.root.discardEditor()
        self.root.hideHelp()
        self.entries = [
            {
                "title": "GitHub",
                "url": "https://github.com",
                "username": "octocat",
                "group": "Work",
                "path": "/Work/GitHub",
                "kind": "login",
                "hasPassword": True,
                "hasTotp": True,
                "totpPeriod": 30,
                "recent": 0,
                "tags": "totp",
            },
            {
                "title": "GitLab",
                "url": "https://gitlab.com",
                "username": "developer",
                "group": "Work",
                "path": "/Work/GitLab",
                "kind": "login",
                "hasPassword": True,
                "hasTotp": False,
                "totpPeriod": 30,
                "recent": 0,
            },
            {
                "title": "Mail",
                "url": "https://mail.example.com",
                "username": "person@example.com",
                "group": "Personal",
                "path": "/Personal/Mail",
                "kind": "login",
                "hasPassword": True,
                "hasTotp": False,
                "totpPeriod": 30,
                "recent": 0,
            },
        ]
        self.root.setTargetContext("", "", "")
        self.root.setProperty("view", "list")
        self.root.setProperty("currentGroup", "")
        self.root.setProperty("rememberedEntryPath", "")
        self.root.setProperty("rememberedEntryTime", 0)
        self.root.setProperty("usedEntryPath", "")
        self.root.setProperty("usedEntryTime", 0)
        self.root.setProperty("pendingEntryPath", "")
        self.root.setProperty("helpVisible", False)
        self.root.setProperty("noticeUntil", 0)
        self.root.findChild(QQuickItem, "searchInput").setProperty("text", "")
        self.root.findChild(QQuickItem, "entryList").setProperty("currentIndex", -1)
        self.root.setEntries(self.entries, ["Personal", "Work"])
        self.root.openOverlay("")
        QTest.qWait(180)

    def tearDown(self):
        self.root.hide()
        self.root.setProperty("loading", False)

    @staticmethod
    def login(title, path="", group="", username="", password="", url="", totp="", period=30, digits=6, algorithm="SHA1"):
        return {
            "originalPath": path, "kind": "login", "group": group, "title": title,
            "values": {"notes": "", "totp": totp, "username": username, "password": password, "urls": url},
            "period": period, "digits": digits, "algorithm": algorithm,
        }

    @staticmethod
    def field(name, label, value, secret=False, multiline=False):
        return {"name": name, "label": label, "value": value, "secret": secret, "multiline": multiline}

    def github_fields(self):
        return [
            self.field("username", "Username", "octocat"),
            self.field("password", "Password", "secret", secret=True),
            self.field("urls", "URL", "https://github.com"),
        ]

    def load_editor(self, entry, password="secret", totp=""):
        values = {"username": entry.get("username", ""), "urls": entry.get("url", ""), "password": password, "totp": totp, "notes": ""}
        self.root.setEditorValues(entry["path"], values, "snapshot " + entry["path"])

    def descendants(self, item):
        stack = [item]
        while stack:
            current = stack.pop()
            yield current
            stack.extend(current.childItems())

    def find_item(self, name, inside=None):
        stack = [inside or self.root.contentItem()]
        while stack:
            current = stack.pop()
            if current.objectName() == name:
                return current
            stack.extend(current.childItems())
        return None

    def item(self, name):
        found = self.find_item(name)
        self.assertIsNotNone(found, f"no item named {name}")
        return found

    def kind_entries(self):
        base = {"username": "", "url": "", "group": "", "hasPassword": False, "hasTotp": False, "totpPeriod": 30, "recent": 0}
        note = dict(base, title="Wi-Fi", path="/Wi-Fi", kind="note", hasTotp=True, tags="note,totp")
        card = dict(base, title="Visa", path="/Visa", kind="card", group="Personal", tags="card")
        return note, card

    def details_text(self, name):
        return self.item("detailsValue:" + name).property("text")

    def click_at(self, item, x, y):
        QTest.qWait(140)
        center = item.mapToGlobal(QPointF(x, y))
        point = QPoint(int(center.x() - self.root.x()), int(center.y() - self.root.property("y")))
        QTest.mouseClick(self.root, Qt.MouseButton.LeftButton, Qt.KeyboardModifier.NoModifier, point)
        QTest.qWait(20)

    def click(self, item):
        self.click_at(item, item.width() / 2, item.height() / 2)

    def select_group_option(self, index):
        form = self.root.findChild(QQuickItem, "entryForm")
        name = form.property("groupOptions").toVariant()[index]
        QTest.qWait(30)
        strip = self.root.findChild(QQuickItem, "groupChoiceList")
        chips = [strip.itemAtIndex(position) for position in range(strip.property("count"))]
        chip = next((item for item in chips if item is not None and item.property("name") == name), None)
        self.assertIsNotNone(chip, name)
        self.click(chip)
        self.assertEqual(self.root.findChild(QQuickItem, "entryGroupField").property("editText"), name)

    def entry_paths(self):
        entry_list = self.root.findChild(QQuickItem, "entryList")
        return [entry_list.itemAtIndex(index).property("path") for index in range(entry_list.property("count"))]

    def assert_outer_grid(self):
        column = self.root.findChild(QQuickItem, "mainColumn")
        self.assertEqual(column.x(), 16)
        self.assertEqual(column.y(), 14)
        self.assertEqual(column.width(), self.root.property("width") - 32)
        self.assertEqual(self.root.property("panelHeight") - (column.y() + column.height()), 14)

    def test_outer_grid_is_consistent_in_every_view(self):
        self.assert_outer_grid()
        self.root.showDetails()
        QTest.qWait(180)
        self.assert_outer_grid()
        self.root.setProperty("view", "list")
        self.root.startAdd()
        QTest.qWait(180)
        self.assert_outer_grid()
        self.click(self.root.findChild(QQuickItem, "generatorSettingsButton"))
        QTest.qWait(180)
        self.assert_outer_grid()

    def test_unlock_has_exact_horizontal_and_vertical_rhythm(self):
        self.root.showUnlock()
        QTest.qWait(180)
        self.assert_outer_grid()
        panel = self.root.findChild(QQuickItem, "unlockPanel")
        button = self.root.findChild(QQuickItem, "unlockButton")
        self.assertEqual(panel.x(), 0)
        self.assertEqual(panel.width(), self.root.property("width") - 32)
        self.assertEqual(button.x(), 0)
        self.assertEqual(button.width(), panel.width())
        self.assertEqual(button.y(), panel.y() + panel.height() + 10)
        column = self.root.findChild(QQuickItem, "mainColumn")
        self.assertEqual(self.root.property("panelHeight") - (column.y() + button.y() + button.height()), 14)

    def test_height_follows_result_count(self):
        self.root.openOverlay("octocat")
        QTest.qWait(180)
        one_result_height = self.root.property("panelHeight")
        self.root.openOverlay("")
        QTest.qWait(180)
        several_results_height = self.root.property("panelHeight")
        self.assertLess(one_result_height, several_results_height)
        self.root.setEntries(self.entries * 12, ["Personal", "Work"])
        self.root.openOverlay("")
        QTest.qWait(180)
        many_results_height = self.root.property("panelHeight")
        self.assertGreater(many_results_height, several_results_height)
        self.assertLessEqual(many_results_height, self.root.property("fixedHeight"))
        self.assertEqual(self.root.property("height"), self.root.property("fixedHeight"))

    def test_only_the_panel_grows_and_clicks_below_it_pass_through(self):
        with patch("overlay.RemoteTyper"):
            controller = Overlay(self.root)
        try:
            window_height = self.root.property("height")
            self.root.openOverlay("octocat")
            QTest.qWait(250)
            small = self.root.property("panelHeight")
            self.assertEqual(self.root.mask().boundingRect().height(), math.ceil(small))
            self.root.openOverlay("")
            QTest.qWait(250)
            large = self.root.property("panelHeight")
            self.assertGreater(large, small)
            self.assertEqual(self.root.mask().boundingRect().height(), math.ceil(large))
            self.assertEqual(self.root.mask().boundingRect().width(), self.root.width())
            self.assertEqual(self.root.property("height"), window_height)
        finally:
            controller.deleteLater()
            QTest.qWait(20)

    def test_holding_ctrl_anywhere_shows_hotkeys_until_the_overlay_quits(self):
        with patch("overlay.RemoteTyper"):
            controller = Overlay(self.root)
        pressed = []
        controller.controlChanged.connect(pressed.append)
        shown = self.root.isVisible()

        def hold(key):
            for kind in (QEvent.Type.KeyPress, QEvent.Type.KeyRelease):
                QApplication.sendEvent(self.root, QKeyEvent(kind, key, Qt.KeyboardModifier.NoModifier))

        try:
            self.root.show()
            hold(Qt.Key.Key_Shift)
            self.assertEqual(pressed, [], "Shift is held for capitals, not for help")
            hold(Qt.Key.Key_Control)
            self.assertEqual((pressed[0], pressed[-1]), (True, False))
            seen = len(pressed)
            QApplication.instance().aboutToQuit.emit()
            hold(Qt.Key.Key_Control)
            self.assertEqual(len(pressed), seen, "a handover frees the window after the event loop, so nothing may reach it then")
        finally:
            self.root.setVisible(shown)
            controller.deleteLater()
            QTest.qWait(20)

    def test_top_edge_stays_anchored_during_resize_and_reopen(self):
        preferred_y = self.root.property("preferredY")
        self.assertEqual(self.root.property("y"), preferred_y)
        self.root.startAdd()
        QTest.qWait(45)
        self.assertEqual(self.root.property("y"), preferred_y)
        self.click(self.root.findChild(QQuickItem, "generatorSettingsButton"))
        QTest.qWait(45)
        self.assertEqual(self.root.property("y"), preferred_y)
        QTest.qWait(140)
        self.assertEqual(self.root.property("y"), preferred_y)
        self.root.setProperty("y", preferred_y + 100)
        self.root.openOverlay("")
        self.assertEqual(self.root.property("y"), preferred_y)

    def test_search_ranks_and_selects_by_username_and_url(self):
        self.root.openOverlay("octocat")
        QTest.qWait(20)
        self.root.choose("username", "type")
        self.assertEqual(self.selected_values, [("/Work/GitHub", "username", "type")])
        self.selected_values.clear()
        self.root.openOverlay("gitlab.com")
        QTest.qWait(20)
        self.root.choose("password", "type")
        self.assertEqual(self.selected_values, [("/Work/GitLab", "password", "type")])

    def test_number_hotkeys_follow_the_kind_of_the_entry(self):
        card = {"title": "Visa", "url": "", "username": "", "group": "", "path": "/Visa", "kind": "card",
                "hasPassword": False, "hasTotp": False, "totpPeriod": 30, "recent": 0, "tags": "card"}
        self.root.setEntries(self.entries + [card], ["Personal", "Work"])
        self.root.openOverlay("Visa")
        QTest.qWait(20)
        self.root.chooseSlot(1, "type")
        self.root.chooseSlot(5, "copy")
        self.assertEqual(self.selected_values, [("/Visa", "card.number", "type"), ("/Visa", "card.pin", "copy")])
        self.selected_values.clear()
        self.root.openOverlay("octocat")
        QTest.qWait(20)
        self.root.chooseSlot(2, "type")
        self.root.chooseSlot(4, "type")
        self.assertEqual(self.selected_values, [("/Work/GitHub", "password", "type")], "logins have no fourth value")

    def test_enter_and_a_click_open_the_entry_instead_of_typing_its_password(self):
        self.root.openOverlay("gitlab.com")
        QTest.qWait(20)
        QTest.keyClick(self.root, Qt.Key.Key_Return)
        self.assertEqual(self.root.property("view"), "details")
        self.assertEqual(self.selected_values, [], "Enter types nothing")
        self.root.detailsAction()
        self.root.openOverlay("")
        QTest.qWait(20)
        entry_list = self.root.findChild(QQuickItem, "entryList")
        self.click(entry_list.itemAtIndex(1))
        self.assertEqual(self.root.property("view"), "details")
        self.assertEqual(self.selected_values, [], "a click types nothing")
        self.root.detailsAction()
        QTest.keyClick(self.root, Qt.Key.Key_2, Qt.KeyboardModifier.ControlModifier)
        self.assertEqual(len(self.selected_values), 1, "the password still has its own key")

    def test_the_generated_passwords_have_their_own_button(self):
        self.root.openOverlay("")
        QTest.qWait(20)
        self.click(self.item("generatedButton"))
        self.assertEqual(self.root.property("view"), "generated")

    def test_fuzzy_search_and_copy_action(self):
        self.root.openOverlay("gh")
        QTest.qWait(20)
        self.root.choose("password", "copy")
        self.assertEqual(self.selected_values, [("/Work/GitHub", "password", "copy")])

    def test_qr_totp_import_selects_entry_with_enter_and_clears_on_hide(self):
        uri = "otpauth://totp/Example?secret=KRSXG5DSMRVXIZLT&period=45&digits=8&algorithm=SHA256"
        self.root.beginTotpImport(uri)
        self.root.openOverlay("gitlab.com")
        QTest.qWait(20)
        self.assertIn("press Enter", self.root.property("status"))
        QTest.keyClick(self.root, Qt.Key.Key_Return)
        self.assertEqual(self.totp_imports, [("/Work/GitLab", uri)])
        self.assertEqual(self.selected_values, [])
        self.assertEqual(self.root.property("pendingTotpImport"), "")

        self.root.beginTotpImport(uri)
        self.root.hide()
        self.assertEqual(self.root.property("pendingTotpImport"), "")

    def test_recent_entries_come_first_in_all(self):
        self.entries[2]["recent"] = time.time()
        self.root.setEntries(self.entries, ["Personal", "Work"])
        self.root.setProperty("rememberedEntryPath", "")
        self.root.openOverlay("")
        QTest.qWait(20)
        self.root.choose("password", "type")
        self.assertEqual(self.selected_values, [("/Personal/Mail", "password", "type")])

    def test_context_domain_precedes_title_and_recents_without_hiding_entries(self):
        without_url = dict(self.entries[0], path="/Work/GitHub without URL", url="", hasTotp=False)
        self.entries[1]["recent"] = time.time()
        self.root.setEntries([*self.entries, without_url], ["Personal", "Work"])
        self.root.setTargetContext("GitHub - Mozilla Firefox", "firefox", "firefox")
        self.root.openOverlay("")
        QTest.qWait(20)

        self.assertEqual(self.entry_paths(), [
            "/Work/GitHub", "/Work/GitHub without URL", "/Work/GitLab", "/Personal/Mail",
        ])

    def test_context_normalizes_url_and_keeps_duplicate_matches_stable(self):
        entries = [
            dict(self.entries[0], title="Same", path="/other", url="https://notgithub.com"),
            dict(self.entries[0], title="Same", path="/first", url="https://github.com/login"),
            dict(self.entries[0], title="Same", path="/second", url="HTTPS://WWW.GitHub.COM:8443/login"),
            dict(self.entries[0], title="Same", path="/third", url="https://gist.github.com/path"),
        ]
        self.assertEqual(self.context_order(entries, "https://WWW.GitHub.COM:443/login"), ["/first", "/second", "/third", "/other"])

    def test_context_title_matches_app_metadata_when_entry_has_no_url(self):
        app_entry = dict(self.entries[0], title="Tessera", path="/App", url="", recent=0)
        recent_entry = dict(self.entries[1], title="Recent", path="/Recent", url="", recent=time.time())
        self.assertEqual(self.context_order([recent_entry, app_entry], "Unrelated caption", "tessera"), ["/App", "/Recent"])

    def test_explicit_query_ignores_generic_target_title(self):
        self.root.setTargetContext("GitHub - Mozilla Firefox", "firefox", "firefox")
        self.root.openOverlay("gitlab")
        QTest.qWait(20)
        self.root.choose("password", "type")

        self.assertEqual(self.selected_values, [("/Work/GitLab", "password", "type")])

    def test_target_change_resorts_on_open_and_unknown_target_falls_back_to_recents(self):
        self.entries[2]["recent"] = time.time()
        self.root.setEntries(self.entries, ["Personal", "Work"])
        self.root.setTargetContext("GitHub", "firefox", "firefox")
        self.root.openOverlay("")
        self.assertEqual(self.root.currentEntry().property("path"), "/Work/GitHub")

        self.root.setTargetContext("GitLab", "firefox", "firefox")
        QTest.qWait(20)
        self.assertEqual(self.root.currentEntry().property("path"), "/Work/GitHub")
        self.root.hide()
        self.root.openOverlay("")
        self.assertEqual(self.root.currentEntry().property("path"), "/Work/GitLab")

        self.root.hide()
        self.root.setTargetContext("", "", "")
        self.root.openOverlay("")
        self.assertEqual(self.root.currentEntry().property("path"), "/Personal/Mail")
        self.assertEqual(len(self.entry_paths()), 3)

    def context_order(self, entries, caption, resource_class="firefox", query="", group=""):
        self.root.setEntries(entries, sorted({entry["group"] for entry in entries}))
        self.root.setProperty("currentGroup", group)
        self.root.setTargetContext(caption, resource_class, resource_class)
        self.root.openOverlay(query)
        QTest.qWait(20)
        return self.entry_paths()

    def test_context_ignores_the_browser_name_subdomains_and_short_titles(self):
        def entry(title, url, path):
            return dict(self.entries[0], title=title, url=url, path=path, hasTotp=False, recent=0)

        github = entry("GitHub", "https://github.com", "/github")
        account = entry("Firefox", "https://accounts.firefox.com", "/firefox")
        yandex = entry("Yandex ID", "https://accounts.yandex.ru", "/yandex")
        short = entry("Go", "", "/go")
        self.assertEqual(self.context_order([account, github], "Pull requests · GitHub — Mozilla Firefox"), ["/github", "/firefox"])
        self.assertEqual(self.context_order([yandex, short, github], "Accounts · Go to file · GitHub — Mozilla Firefox"), ["/github", "/go", "/yandex"])
        self.assertEqual(self.context_order([github, account], "New Tab — Mozilla Firefox"), ["/firefox", "/github"])

    def test_context_skips_addresses_that_are_not_web_sites(self):
        def entry(title, url, path):
            return dict(self.entries[0], title=title, url=url, path=path, hasTotp=False, recent=0)

        entries = [
            entry("Android", "androidapp://com.github.android", "/android"),
            entry("Reference", "{REF:U@I:0123456789ABCDEF}", "/reference"),
            entry("Router", "http://192.168.1.1", "/router"),
            entry("Bank", "https://bank.co.uk/login", "/bank"),
        ]
        self.assertEqual(self.context_order(entries, "I have 192 messages from com and github"), ["/android", "/bank", "/reference", "/router"])
        self.assertEqual(self.context_order(entries, "Welcome to Bank — online banking"), ["/bank", "/android", "/reference", "/router"])

    def test_context_words_are_split_by_any_punctuation(self):
        github = dict(self.entries[0], path="/github", hasTotp=False)
        gitlab = dict(self.entries[1], path="/gitlab")
        for caption in ("Issues·GitHub", "GitHub\u00a0— …", "🔥GitHub🔥", "«GitHub»"):
            self.assertEqual(self.context_order([gitlab, github], caption), ["/github", "/gitlab"], caption)

    def test_context_breaks_ties_of_a_typed_query(self):
        github = dict(self.entries[0], path="/github", hasTotp=False)
        gitlab = dict(self.entries[1], path="/gitlab")
        self.assertEqual(self.context_order([github, gitlab], "Merge requests · GitLab", query="git"), ["/gitlab", "/github"])
        self.assertEqual(self.context_order([github, gitlab], "Pull requests · GitHub", query="git"), ["/github", "/gitlab"])

    def test_groups_keep_alphabetical_order_instead_of_recents(self):
        github = dict(self.entries[0], path="/github", hasTotp=False, recent=0)
        gitlab = dict(self.entries[1], path="/gitlab", recent=time.time())
        self.assertEqual(self.context_order([github, gitlab], "", "", group="Work"), ["/github", "/gitlab"])
        self.assertEqual(self.context_order([github, gitlab], "", ""), ["/gitlab", "/github"])
        self.root.setProperty("currentGroup", "")

    def test_missing_totp_does_not_emit_selection(self):
        self.root.openOverlay("gitlab.com")
        QTest.qWait(20)
        self.root.choose("totp", "type")
        self.assertEqual(self.selected_values, [])
        self.assertEqual(self.root.property("status"), "This entry has no TOTP")

    def test_open_url_uses_selected_entry(self):
        self.root.openEntryUrl()
        self.assertEqual(self.opened_urls, ["https://github.com"])

    def test_groups_filter_entries_and_cycle_in_both_directions(self):
        self.assertEqual(self.root.property("currentGroup"), "")
        self.assertEqual(self.root.property("availableGroups").toVariant(), ["Personal", "Work"])
        self.root.cycleGroup(False)
        self.assertEqual(self.root.property("currentGroup"), "Personal")
        self.root.choose("password", "type")
        self.assertEqual(self.selected_values, [("/Personal/Mail", "password", "type")])
        self.root.cycleGroup(False)
        self.assertEqual(self.root.property("currentGroup"), "Work")
        self.root.cycleGroup(False)
        self.assertEqual(self.root.property("currentGroup"), "")
        self.root.cycleGroup(True)
        self.assertEqual(self.root.property("currentGroup"), "Work")

    def test_nested_and_empty_groups_are_available_and_filter_recursively(self):
        nested = {
            "title": "Nested",
            "url": "",
            "username": "nested-user",
            "group": "Work / Nested",
            "path": "/Work/Nested/Nested",
            "hasTotp": False,
            "totpPeriod": 30,
            "recent": 0,
        }
        self.root.setEntries([*self.entries, nested], ["Empty", "Personal", "Work", "Work/Nested"])
        self.assertIn("Empty", self.root.property("availableGroups").toVariant())
        self.assertIn("Work / Nested", self.root.property("availableGroups").toVariant())
        self.root.selectGroup("Work")
        self.assertEqual(self.root.findChild(QQuickItem, "entryList").property("count"), 3)
        self.root.selectGroup("Empty")
        self.assertEqual(self.root.findChild(QQuickItem, "entryList").property("count"), 0)

    def test_tab_switches_groups_and_preserves_search(self):
        self.root.openOverlay("git")
        QTest.qWait(20)
        QTest.keyClick(self.root, Qt.Key.Key_Tab)
        QTest.qWait(20)
        self.assertEqual(self.root.property("currentGroup"), "Personal")
        self.root.choose("password", "type")
        self.assertEqual(self.selected_values, [])
        QTest.keyClick(self.root, Qt.Key.Key_Tab)
        QTest.qWait(20)
        self.assertEqual(self.root.property("currentGroup"), "Work")
        self.root.choose("password", "type")
        self.assertEqual(self.selected_values, [("/Work/GitHub", "password", "type")])
        QTest.keyClick(self.root, Qt.Key.Key_Tab, Qt.KeyboardModifier.ShiftModifier)
        QTest.qWait(20)
        self.assertEqual(self.root.property("currentGroup"), "Personal")

    def test_help_does_not_leak_across_views(self):
        self.root.toggleHelp()
        self.assertTrue(self.root.property("helpVisible"))
        self.root.startAdd()
        self.assertFalse(self.root.property("helpVisible"))
        self.root.closeEditor()
        self.assertFalse(self.root.property("helpVisible"))
        self.root.toggleHelp()
        self.root.showDetails()
        self.assertFalse(self.root.property("helpVisible"))

    def test_question_mark_toggles_help_and_escape_dismisses_it_first(self):
        closed = []
        self.root.closeRequested.connect(lambda: closed.append(True))
        QTest.keyClick(self.root, Qt.Key.Key_Question, Qt.KeyboardModifier.ShiftModifier)
        QTest.qWait(180)
        self.assertTrue(self.root.property("helpVisible"))
        QTest.keyClick(self.root, Qt.Key.Key_Escape)
        QTest.qWait(180)
        self.assertFalse(self.root.property("helpVisible"))
        self.assertEqual(closed, [])
        QTest.keyClick(self.root, Qt.Key.Key_Question, Qt.KeyboardModifier.ShiftModifier)
        QTest.qWait(20)
        self.assertTrue(self.root.property("helpVisible"))
        QTest.keyClick(self.root, Qt.Key.Key_Question, Qt.KeyboardModifier.ShiftModifier)
        QTest.qWait(20)
        self.assertFalse(self.root.property("helpVisible"))

    def test_escape_requests_close(self):
        closed = []
        self.root.closeRequested.connect(lambda: closed.append(True))
        QTest.keyClick(self.root, Qt.Key.Key_Escape)
        QTest.qWait(20)
        self.assertEqual(closed, [True])

    def test_no_match_does_not_type(self):
        self.root.openOverlay("does-not-exist")
        QTest.qWait(20)
        self.root.choose("password", "type")
        self.assertEqual(self.selected_values, [])

    def test_editor_draft_survives_hide_and_reopen(self):
        self.root.startAdd()
        self.assertEqual(self.root.property("view"), "editor")
        self.root.generatedPassword("generated-secret")
        self.root.hide()
        self.root.openOverlay("")
        QTest.qWait(20)
        self.assertEqual(self.root.property("view"), "editor")
        self.root.discardEditor()
        self.assertEqual(self.root.property("view"), "list")

    def test_details_and_edit_password_loading(self):
        self.root.showDetails()
        self.assertEqual(self.root.property("view"), "details")
        self.root.startEdit(self.entries[0])
        self.assertEqual(self.root.property("view"), "editor")
        self.assertTrue(self.root.property("loading"))
        self.load_editor(self.entries[0])
        self.assertFalse(self.root.property("loading"))
        self.root.discardEditor()

    def test_controller_releases_read_state_after_edit_password_loads(self):
        with patch("overlay.RemoteTyper"):
            controller = Overlay(self.root)
        try:
            controller.reading_value = True
            controller.client.connection = object()
            self.root.startEdit(self.entries[0])
            controller.editLoaded.emit(0, "/Work/GitHub", {"kind": "login", "values": {"password": "secret"}, "snapshot": "s"})
            QTest.qWait(20)
            self.assertFalse(controller.reading_value)
            self.assertFalse(self.root.property("loading"))
            controller.client = SimpleNamespace(save_entry=Mock(return_value="/Work/GitHub"))
            with patch("overlay.threading.Thread") as thread:
                controller.save_entry(dict(self.login("GitHub", "/Work/GitHub", "Work", "octocat", "secret"), snapshot="s"))
            thread.assert_called_once()
            thread.return_value.start.assert_called_once_with()
        finally:
            controller.deleteLater()
            QTest.qWait(20)

    def test_editor_qr_button_hides_overlay_and_fills_current_draft(self):
        original = "otpauth://totp/GitHub?secret=JBSWY3DPEHPK3PXP"
        imported = "otpauth://totp/Imported?secret=KRSXG5DSMRVXIZLT&period=45&digits=8&algorithm=SHA256"
        self.root.startEdit(self.entries[0])
        self.load_editor(self.entries[0], totp=original)
        button = self.root.findChild(QQuickItem, "entryTotpQrButton")
        icon = button.findChild(QQuickItem, "buttonIcon")
        QTest.qWait(20)
        self.assertEqual(icon.property("progress"), 1.0)
        with patch("overlay.RemoteTyper"):
            controller = Overlay(self.root)
        try:
            with patch("overlay.read_totp_uri", return_value=imported) as read, patch("overlay.threading.Thread") as thread:
                self.click(button)
                self.assertFalse(self.root.property("visible"))
                self.assertTrue(controller.editor_qr_active)
                with patch("overlay.time.sleep"):
                    thread.call_args.kwargs["target"]()
                read.assert_called_once_with(region=False)
                thread.return_value.start.assert_called_once_with()

            QTest.qWait(20)
            form = self.root.findChild(QQuickItem, "entryForm")
            self.assertTrue(self.root.property("visible"))
            self.assertFalse(controller.editor_qr_active)
            self.assertEqual(form.property("totpUri"), imported)
            self.assertEqual(form.property("originalSnapshot"), "snapshot /Work/GitHub")
            self.assertEqual(self.root.findChild(QQuickItem, "entryPasswordField").property("text"), "secret")
            self.assertEqual(self.root.findChild(QQuickItem, "entryTotpPeriod").property("value"), 45)
            self.assertEqual(self.root.findChild(QQuickItem, "entryTotpDigits").property("value"), 8)
            self.assertEqual(self.root.findChild(QQuickItem, "entryTotpAlgorithm").property("currentText"), "SHA256")
        finally:
            controller.deleteLater()
            QTest.qWait(20)

    def test_add_button_generator_collapse_and_password_visibility(self):
        add = self.root.findChild(QQuickItem, "addEntryButton")
        self.assertIsNotNone(add)
        self.click(add)
        self.assertEqual(self.root.property("view"), "editor")
        form = self.root.findChild(QQuickItem, "entryForm")
        panel = self.root.findChild(QQuickItem, "generatorSettingsPanel")
        self.assertFalse(panel.property("visible"))

        self.click(self.root.findChild(QQuickItem, "generatePasswordButton"))
        self.assertEqual(self.generated_values, [(24, True, True, True, True, True)])
        collapsed_height = self.root.property("panelHeight")
        self.click(self.root.findChild(QQuickItem, "generatorSettingsButton"))
        QTest.qWait(180)
        self.assertTrue(panel.property("visible"))
        self.assertGreater(self.root.property("panelHeight"), collapsed_height)

        self.assertTrue(form.property("showPassword"), "a generated password is shown so it can be checked")
        self.click(self.root.findChild(QQuickItem, "passwordShowButton"))
        self.assertFalse(form.property("showPassword"))
        self.click(self.root.findChild(QQuickItem, "passwordShowButton"))
        self.assertTrue(form.property("showPassword"))

    def test_editor_tab_and_backtab_move_between_fields(self):
        self.root.startAdd()
        self.assertEqual(self.root.property("view"), "editor")
        title = self.root.findChild(QQuickItem, "entryTitleField")
        username = self.root.findChild(QQuickItem, "entryUsernameField")
        password = self.root.findChild(QQuickItem, "entryPasswordField")
        url = self.root.findChild(QQuickItem, "entryUrlField")
        group = self.root.findChild(QQuickItem, "entryGroupField")
        title.forceActiveFocus()
        self.assertTrue(title.property("activeFocus"))

        for expected in (group, username, password, url):
            QTest.keyClick(self.root, Qt.Key.Key_Tab)
            QTest.qWait(20)
            self.assertTrue(expected.property("activeFocus"), expected.objectName())
        for expected in (password, username, group):
            QTest.keyClick(self.root, Qt.Key.Key_Tab, Qt.KeyboardModifier.ShiftModifier)
            QTest.qWait(20)
            self.assertTrue(expected.property("activeFocus"), expected.objectName())
        QTest.keyClick(self.root, Qt.Key.Key_Tab, Qt.KeyboardModifier.ShiftModifier)
        QTest.qWait(20)
        self.assertTrue(title.property("activeFocus"))
        self.assertEqual(self.root.property("view"), "editor")

    def test_save_and_cancel_discards_the_form(self):
        self.click(self.root.findChild(QQuickItem, "addEntryButton"))
        self.root.findChild(QQuickItem, "entryTitleField").setProperty("text", "New login")
        self.root.findChild(QQuickItem, "entryPasswordField").setProperty("text", "secret")
        self.click(self.root.findChild(QQuickItem, "saveEntryButton"))
        self.assertEqual(self.saved_entries, [self.login("New login", password="secret")])

        self.click(self.root.findChild(QQuickItem, "laterButton"))
        self.assertEqual(self.root.property("view"), "editor", "a changed draft needs a second press")
        self.assertIn("again", self.root.property("status"))
        self.click(self.root.findChild(QQuickItem, "laterButton"))
        self.assertEqual(self.root.property("view"), "list")
        self.assertFalse(self.root.property("editorDraftAvailable"))
        self.click(self.root.findChild(QQuickItem, "addEntryButton"))
        self.assertEqual(self.root.property("view"), "editor")
        self.assertEqual(self.root.findChild(QQuickItem, "entryTitleField").property("text"), "")

    def test_save_interrupted_by_unlock_keeps_the_draft_and_saves_after_unlock(self):
        expected = self.login("New login", username="user", password="secret")
        self.root.startAdd()
        self.root.findChild(QQuickItem, "entryTitleField").setProperty("text", "New login")
        self.root.findChild(QQuickItem, "entryUsernameField").setProperty("text", "user")
        self.root.findChild(QQuickItem, "entryPasswordField").setProperty("text", "secret")
        self.click(self.root.findChild(QQuickItem, "saveEntryButton"))
        self.assertEqual(self.saved_entries, [expected])

        self.root.setProperty("loading", True)
        self.root.showUnlock()
        self.assertTrue(self.root.property("unlockVisible"))
        self.assertFalse(self.root.findChild(QQuickItem, "entryForm").property("visible"))
        self.root.setEntries(self.entries, ["Personal", "Work"])
        QTest.qWait(20)
        self.assertEqual(self.root.property("view"), "editor")
        self.assertEqual(self.saved_entries, [expected, expected])

        self.root.entrySaved("")
        self.root.setEntries(self.entries, ["Personal", "Work"])
        QTest.qWait(20)
        self.assertEqual(len(self.saved_entries), 2)
        self.assertEqual(self.root.property("view"), "list")

    def test_unlock_without_a_save_keeps_the_draft_and_locking_clears_it(self):
        self.root.startAdd()
        self.root.findChild(QQuickItem, "entryTitleField").setProperty("text", "Draft")
        self.root.showUnlock()
        self.root.setEntries(self.entries, ["Personal", "Work"])
        QTest.qWait(20)
        self.assertEqual(self.root.property("view"), "editor")
        self.assertEqual(self.root.findChild(QQuickItem, "entryTitleField").property("text"), "Draft")
        self.assertEqual(self.saved_entries, [])

        self.root.findChild(QQuickItem, "entryPasswordField").setProperty("text", "secret")
        self.click(self.root.findChild(QQuickItem, "saveEntryButton"))
        self.root.clearSecrets()
        self.root.showUnlock()
        self.root.setEntries(self.entries, ["Personal", "Work"])
        QTest.qWait(20)
        self.assertEqual(self.root.property("view"), "list")
        self.assertEqual(len(self.saved_entries), 1)
        self.assertFalse(self.root.property("editorDraftAvailable"))

    def test_totp_editor_accepts_uri_options_and_deletes_existing_totp(self):
        self.click(self.root.findChild(QQuickItem, "addEntryButton"))
        self.root.findChild(QQuickItem, "entryTitleField").setProperty("text", "TOTP login")
        self.root.findChild(QQuickItem, "entryPasswordField").setProperty("text", "secret")
        totp = self.root.findChild(QQuickItem, "entryTotpField")
        totp.forceActiveFocus()
        uri = "otpauth://totp/Example?secret=KRSXG5DSMRVXIZLT&period=45&digits=7&algorithm=SHA512"
        totp.setProperty("text", uri)
        QTest.qWait(20)
        self.assertEqual(self.root.findChild(QQuickItem, "entryTotpPeriod").property("value"), 45)
        self.assertEqual(self.root.findChild(QQuickItem, "entryTotpDigits").property("value"), 7)
        self.assertEqual(self.root.findChild(QQuickItem, "entryTotpAlgorithm").property("currentText"), "SHA512")
        self.click(self.root.findChild(QQuickItem, "saveEntryButton"))
        self.assertEqual(self.saved_entries, [
            self.login("TOTP login", password="secret", totp=uri, period=45, digits=7, algorithm="SHA512"),
        ])

        self.saved_entries.clear()
        self.root.discardEditor()
        self.root.startEdit(self.entries[0])
        original = "otpauth://totp/GitHub?secret=JBSWY3DPEHPK3PXP"
        self.load_editor(self.entries[0], totp=original)
        self.assertEqual(totp.property("text"), original)
        totp.setProperty("text", "")
        self.click(self.root.findChild(QQuickItem, "saveEntryButton"))
        self.assertEqual(self.saved_entries, [
            self.login("GitHub", "/Work/GitHub", "Work", "octocat", "secret", "https://github.com"),
        ])
        self.assertEqual(self.saved_snapshots[-1], "snapshot /Work/GitHub")

    def test_escape_inside_editor_field_returns_to_list_with_draft(self):
        self.click(self.root.findChild(QQuickItem, "addEntryButton"))
        title = self.root.findChild(QQuickItem, "entryTitleField")
        title.setProperty("text", "Preserve me")
        title.forceActiveFocus()
        QTest.keyClick(self.root, Qt.Key.Key_Escape)
        QTest.qWait(20)
        self.assertEqual(self.root.property("view"), "list")
        self.assertTrue(self.root.property("editorDraftAvailable"))
        self.click(self.root.findChild(QQuickItem, "addEntryButton"))
        self.assertEqual(title.property("text"), "Preserve me")

    def test_add_after_edit_cancel_is_always_a_fresh_entry(self):
        self.root.startEdit(self.entries[0])
        self.load_editor(self.entries[0], "old-secret")
        self.click(self.root.findChild(QQuickItem, "laterButton"))
        self.assertEqual(self.root.property("view"), "list")
        self.click(self.root.findChild(QQuickItem, "addEntryButton"))

        form = self.root.findChild(QQuickItem, "entryForm")
        self.assertEqual(self.root.property("view"), "editor")
        self.assertTrue(form.property("creating"))
        self.assertEqual(form.property("originalPath"), "")
        self.assertEqual(self.root.findChild(QQuickItem, "entryTitleField").property("text"), "")
        self.assertEqual(self.root.findChild(QQuickItem, "entryPasswordField").property("text"), "")

    def test_pending_edit_cannot_leak_into_a_new_entry(self):
        self.root.startEdit(self.entries[0])
        self.click(self.root.findChild(QQuickItem, "laterButton"))
        self.assertTrue(self.root.property("loading"))
        add = self.root.findChild(QQuickItem, "addEntryButton")
        self.assertFalse(add.property("enabled"))

        self.load_editor(self.entries[0], "old-secret")
        self.assertFalse(self.root.property("loading"))
        self.click(add)
        self.assertTrue(self.root.findChild(QQuickItem, "entryForm").property("creating"))
        self.assertEqual(self.root.findChild(QQuickItem, "entryTitleField").property("text"), "")
        self.assertEqual(self.root.findChild(QQuickItem, "entryPasswordField").property("text"), "")

    def test_root_entry_keeps_an_empty_group_when_editing(self):
        root_entry = {
            "title": "Root entry",
            "url": "",
            "username": "",
            "group": "",
            "path": "/Root entry",
            "kind": "login",
            "hasPassword": True,
            "hasTotp": False,
        }
        self.root.startEdit(root_entry)
        self.load_editor(root_entry)
        self.assertEqual(self.root.findChild(QQuickItem, "entryGroupField").property("editText"), "General")
        save = self.root.findChild(QQuickItem, "saveEntryButton")
        self.assertTrue(save.property("enabled"))
        self.click(save)
        self.assertEqual(self.saved_entries, [self.login("Root entry", "/Root entry", password="secret")])

    def test_add_in_a_group_then_move_to_no_group_through_the_daemon(self):
        if not shutil.which("tesserad"):
            self.skipTest("tesserad is required")
        daemon = TesseraDaemon()
        client = TesseraClient(daemon.socket)
        errors = []
        saved_paths = []

        def save(request):
            try:
                saved_paths.append(client.save_entry(request.toVariant()))
                self.root.entrySaved("")
                self.root.setEntries(client.entries(), sorted(client.groups))
            except Exception as exc:
                errors.append(exc)

        self.root.saveEntryRequested.connect(save)
        try:
            client.unlock(MASTER)
            client.create_group("due")
            self.root.setEntries(client.entries(), sorted(client.groups))
            self.root.selectGroup("due")
            self.click(self.root.findChild(QQuickItem, "addEntryButton"))
            self.assertEqual(self.root.findChild(QQuickItem, "entryGroupField").property("editText"), "due")
            self.root.findChild(QQuickItem, "entryTitleField").setProperty("text", "Case")
            self.root.findChild(QQuickItem, "entryUsernameField").setProperty("text", "user")
            self.root.findChild(QQuickItem, "entryPasswordField").setProperty("text", "secret")
            self.click(self.root.findChild(QQuickItem, "saveEntryButton"))
            self.assertEqual(errors, [])
            self.assertEqual(len(saved_paths), 1)
            path = saved_paths[0]
            self.assertEqual(self.root.findChild(QQuickItem, "entryList").property("count"), 1)
            self.assertEqual(self.root.currentEntry().property("path"), path)

            self.root.startEdit(self.root.currentEntry())
            editable = client.editable(path)
            self.root.setEditorValues(path, editable["values"], editable["snapshot"])
            self.select_group_option(0)
            form = self.root.findChild(QQuickItem, "entryForm")
            combo = self.root.findChild(QQuickItem, "entryGroupField")
            self.assertEqual(combo.property("editText"), "General")
            self.assertEqual(form.normalizedGroup(), "")
            self.click(self.root.findChild(QQuickItem, "saveEntryButton"))

            self.assertEqual(errors, [])
            self.assertEqual(saved_paths, [path, path])
            self.assertEqual(client.entries()[0]["group"], "")
            self.assertEqual(client.groups, {"due"})
            self.assertEqual(self.root.property("currentGroup"), "due")
            self.assertEqual(self.root.findChild(QQuickItem, "entryList").property("count"), 0)

            self.root.openOverlay("Case")
            self.root.selectGroup("")
            self.assertEqual(self.root.findChild(QQuickItem, "entryList").property("count"), 1)
            self.root.showDetails()
            details = self.root.findChild(QQuickItem, "entryDetails")
            self.assertEqual(details.property("entry").toVariant()["group"], "")
            self.root.setDetails(path, *client.details(path), "", 0)
            fields = details.property("fields")
            self.assertEqual([(field["name"], field["value"], field["secret"]) for field in fields],
                             [("username", "user", False), ("password", "secret", True)])

            self.root.hide()
            client.close()
            client.unlock(MASTER)
            self.assertEqual([entry["path"] for entry in client.entries()], [path])
            self.root.setEntries(client.entries(), sorted(client.groups))
            self.root.openOverlay("Case")
            self.root.selectGroup("due")
            self.assertEqual(self.root.findChild(QQuickItem, "entryList").property("count"), 0)
            self.root.selectGroup("")
            self.assertEqual(self.root.currentEntry().property("path"), path)
        finally:
            self.root.saveEntryRequested.disconnect(save)
            client.close()
            daemon.stop()

    def test_existing_entry_can_move_to_root(self):
        self.root.startEdit(self.entries[0])
        self.load_editor(self.entries[0])
        self.root.findChild(QQuickItem, "entryGroupField").setProperty("editText", "General")
        save = self.root.findChild(QQuickItem, "saveEntryButton")
        self.assertTrue(save.property("enabled"))
        self.click(save)
        self.assertEqual(self.saved_entries, [self.login("GitHub", "/Work/GitHub", "", "octocat", "secret", "https://github.com")])

    def test_rows_keep_equal_side_margins_when_the_list_scrolls(self):
        many = [dict(self.entries[0], title=f"Entry {index:02d}", path=f"/Work/Entry {index:02d}") for index in range(30)]
        self.root.setEntries(many, ["Work"])
        self.root.openOverlay("")
        QTest.qWait(200)
        entry_list = self.root.findChild(QQuickItem, "entryList")
        column = self.root.findChild(QQuickItem, "mainColumn")
        self.assertGreater(entry_list.property("contentHeight"), entry_list.height())
        row = entry_list.itemAtIndex(0)
        left = column.x() + entry_list.x() + row.x()
        right = self.root.property("width") - (left + row.width())
        self.assertEqual(left, 16)
        self.assertEqual(right, 16)
        self.root.setEntries(self.entries, ["Personal", "Work"])

    def test_many_groups_scroll_and_a_new_group_is_typed_in_place(self):
        names = [f"Group {index:02d}" for index in range(14)]
        self.root.setEntries(self.entries, names)
        self.root.openOverlay("")
        QTest.qWait(60)
        strip = self.root.findChild(QQuickItem, "groupList")
        fade_start = self.root.findChild(QQuickItem, "groupFadeStart")
        fade_end = self.root.findChild(QQuickItem, "groupFadeEnd")
        self.assertGreater(strip.property("contentWidth"), strip.width())
        self.assertTrue(strip.property("interactive"))
        self.assertFalse(fade_start.property("visible"))
        self.assertTrue(fade_end.property("visible"))
        self.root.selectGroup("Group 13")
        QTest.qWait(60)
        self.assertGreater(strip.property("contentX"), 0)
        self.assertTrue(fade_start.property("visible"))
        last = next(strip.itemAtIndex(index) for index in range(strip.property("count")) if strip.itemAtIndex(index) and strip.itemAtIndex(index).property("name") == "Group 13")
        self.assertLessEqual(last.x() + last.width(), strip.property("contentX") + strip.width())
        self.root.selectGroup("")

        self.click(self.root.findChild(QQuickItem, "addEntryButton"))
        picker = self.root.findChild(QQuickItem, "entryGroupField")
        QMetaObject.invokeMethod(picker, "startNew")
        QTest.qWait(30)
        field = self.root.findChild(QQuickItem, "newGroupField")
        self.assertTrue(field.property("visible"))
        field.setProperty("text", "Servers/Home")
        field.forceActiveFocus()
        QTest.keyClick(self.root, Qt.Key.Key_Return)
        self.assertTrue(picker.property("creating"), "a name with / stays in the field instead of failing on save")
        self.assertFalse(self.root.findChild(QQuickItem, "addNewGroupButton").isEnabled())
        field.setProperty("text", " Servers ")
        QTest.keyClick(self.root, Qt.Key.Key_Return)
        self.assertEqual(picker.property("editText"), "Servers")
        self.assertFalse(picker.property("creating"))
        chips = picker.property("chips").toVariant()
        self.assertEqual(chips[-1], {"name": "Servers", "label": "Servers · new"})
        QTest.keyClick(self.root, Qt.Key.Key_Right)
        QTest.qWait(30)
        self.assertTrue(picker.property("creating"), "Right past the last group starts a new one")
        field.setProperty("text", "ignored")
        QTest.keyClick(self.root, Qt.Key.Key_Escape)
        self.assertEqual(picker.property("editText"), "Servers")
        picker.forceActiveFocus()
        QTest.keyClick(self.root, Qt.Key.Key_H)
        QTest.qWait(30)
        self.assertTrue(picker.property("creating"))
        self.assertEqual(field.property("text"), "h", "typing on the picker starts a new group with that letter")
        for key in (Qt.Key.Key_O, Qt.Key.Key_M, Qt.Key.Key_E):
            QTest.keyClick(self.root, key)
        QTest.keyClick(self.root, Qt.Key.Key_Tab)
        QTest.qWait(30)
        self.assertEqual(picker.property("editText"), "home", "Tab keeps what was typed")
        picker.forceActiveFocus()
        QTest.keyClick(self.root, Qt.Key.Key_Left)
        self.assertEqual(picker.property("editText"), names[-1])
        self.root.discardEditor()

    def test_group_select_is_editable_and_used_for_new_entries(self):
        self.root.setEntries(self.entries, ["Empty", "Personal", "Work"])
        self.click(self.root.findChild(QQuickItem, "addEntryButton"))
        combo = self.root.findChild(QQuickItem, "entryGroupField")
        form = self.root.findChild(QQuickItem, "entryForm")
        self.assertEqual(combo.property("editText"), "General")
        self.assertEqual(form.property("groupOptions").toVariant(), ["General", "Empty", "Personal", "Work"])
        combo.setProperty("editText", "Personal")
        self.root.findChild(QQuickItem, "entryTitleField").setProperty("text", "Selected group")
        self.root.findChild(QQuickItem, "entryPasswordField").setProperty("text", "secret")
        self.click(self.root.findChild(QQuickItem, "saveEntryButton"))
        self.assertEqual(self.saved_entries, [self.login("Selected group", group="Personal", password="secret")])

    def test_editor_live_validation_prevents_invalid_saves(self):
        self.click(self.root.findChild(QQuickItem, "addEntryButton"))
        form = self.root.findChild(QQuickItem, "entryForm")
        combo = self.root.findChild(QQuickItem, "entryGroupField")
        title = self.root.findChild(QQuickItem, "entryTitleField")
        save = self.root.findChild(QQuickItem, "saveEntryButton")
        combo.setProperty("editText", "Work")
        title.setProperty("text", "GitHub")
        self.assertEqual(form.property("validationError"), "An entry of this type with this group and title already exists")
        self.assertFalse(save.property("enabled"))

        self.click(self.item("entryKindButton:card"))
        self.assertEqual(form.property("validationError"), "", "a card may share the title of a login in the same group")
        self.click(self.item("entryKindButton:login"))
        self.assertEqual(form.property("validationError"), "An entry of this type with this group and title already exists")

        title.setProperty("text", "Unique")
        self.root.findChild(QQuickItem, "entryPasswordField").setProperty("text", "secret")
        self.assertEqual(form.property("validationError"), "")
        self.assertTrue(save.property("enabled"))
        combo.setProperty("editText", "")
        self.assertEqual(form.property("validationError"), "")
        self.assertTrue(save.property("enabled"))
        combo.setProperty("editText", "General")
        self.click(save)
        self.assertEqual(self.saved_entries, [self.login("Unique", password="secret")])

    def test_edit_validation_allows_clearing_existing_url(self):
        self.root.startEdit(self.entries[0])
        self.load_editor(self.entries[0])
        self.root.findChild(QQuickItem, "entryUrlField").setProperty("text", "")
        form = self.root.findChild(QQuickItem, "entryForm")
        self.assertEqual(form.property("validationError"), "")
        save = self.root.findChild(QQuickItem, "saveEntryButton")
        self.assertTrue(save.property("enabled"))
        self.click(save)
        self.assertEqual(self.saved_snapshots, ["snapshot /Work/GitHub"])
        self.assertEqual(self.saved_entries, [self.login("GitHub", "/Work/GitHub", "Work", "octocat", "secret")])

    def test_new_group_creation_and_live_validation(self):
        self.click(self.root.findChild(QQuickItem, "manageGroupsButton"))
        self.click(self.root.findChild(QQuickItem, "newGroupButton"))
        field = self.root.findChild(QQuickItem, "newGroupName")
        save = self.root.findChild(QQuickItem, "saveNewGroupButton")
        field.setProperty("text", "Personal")
        self.assertFalse(save.property("enabled"))
        field.setProperty("text", "Empty/Nested")
        self.assertFalse(save.property("enabled"))
        field.setProperty("text", "Family")
        self.assertTrue(save.property("enabled"))
        self.click(save)
        self.assertEqual(self.created_groups, ["Family"])

    def test_active_group_survives_reopen_and_unlock(self):
        self.root.selectGroup("Work")
        self.root.openOverlay("")
        self.assertEqual(self.root.property("currentGroup"), "Work")
        self.root.showUnlock()
        self.assertEqual(self.root.property("currentGroup"), "Work")

    def test_entry_delete_requires_confirmation(self):
        self.root.showDetails()
        details = self.root.findChild(QQuickItem, "entryDetails")
        self.click(self.root.findChild(QQuickItem, "detailsDeleteButton"))
        self.assertTrue(details.property("confirmDelete"))
        self.click(self.root.findChild(QQuickItem, "cancelDeleteEntryButton"))
        self.assertFalse(details.property("confirmDelete"))
        self.assertEqual(self.deleted_entries, [])
        self.click(self.root.findChild(QQuickItem, "detailsDeleteButton"))
        self.click(self.root.findChild(QQuickItem, "confirmDeleteEntryButton"))
        self.assertEqual(self.deleted_entries, ["/Work/GitHub"])

    def test_group_manager_rename_delete_and_back(self):
        self.click(self.root.findChild(QQuickItem, "manageGroupsButton"))
        self.assertEqual(self.root.property("view"), "groups")
        manager = self.root.findChild(QQuickItem, "groupManager")
        self.assertEqual(manager.property("groupCount"), 2)

        group_list = self.root.findChild(QQuickItem, "groupManagerList")
        delegate = group_list.itemAtIndex(0)
        self.click(delegate.findChild(QQuickItem, "groupRenameButton"))
        rename = delegate.findChild(QQuickItem, "groupRenameField")
        rename.setProperty("text", "Archive")
        self.click(delegate.findChild(QQuickItem, "saveGroupRenameButton"))
        self.assertEqual(self.renamed_groups, [("Personal", "Archive")])

        self.root.setEntries(self.entries, ["Personal", "Work"])
        QTest.qWait(180)
        delegate = group_list.itemAtIndex(0)
        self.click(delegate.findChild(QQuickItem, "groupDeleteButton"))
        self.click(delegate.findChild(QQuickItem, "confirmDeleteGroupButton"))
        self.assertEqual(self.deleted_groups, ["Personal"])
        self.click(self.root.findChild(QQuickItem, "groupManagerBack"))
        self.assertEqual(self.root.property("view"), "list")

    def test_ctrl_hold_and_plain_text_search(self):
        QTest.keyPress(self.root, Qt.Key.Key_Control)
        QTest.qWait(150)
        self.assertFalse(self.root.property("helpVisible"))
        QTest.qWait(500)
        self.assertTrue(self.root.property("helpVisible"))
        QTest.keyRelease(self.root, Qt.Key.Key_Control)
        QTest.qWait(20)
        self.assertFalse(self.root.property("helpVisible"))

        search = self.root.findChild(QQuickItem, "searchInput")
        for character in "gh":
            QTest.keyClick(self.root, getattr(Qt.Key, f"Key_{character.upper()}"))
        QTest.qWait(20)
        self.assertEqual(search.property("text"), "gh")
        self.root.choose("password", "type")
        self.assertEqual(self.selected_values, [("/Work/GitHub", "password", "type")])
        self.click(self.root.findChild(QQuickItem, "clearSearchButton"))
        self.assertEqual(search.property("text"), "")

    def test_details_secrets_and_totp_refresh(self):
        self.root.showDetails()
        self.assertEqual(self.detail_requests, [("/Work/GitHub", True, False)])
        details = self.root.findChild(QQuickItem, "entryDetails")
        self.assertFalse(details.property("fieldsLoaded"))
        self.root.setDetails("/Work/GitHub", self.github_fields(), [], "123456", time.time() + 30)
        QTest.qWait(20)
        self.assertEqual(details.property("totpCode"), "123456")
        self.assertFalse(details.property("loading"))
        self.assertEqual(self.details_text("username"), "octocat")
        self.assertEqual(self.details_text("password"), "••••••••••")

        self.click(self.item("detailsShowButton:password"))
        self.assertEqual(self.details_text("password"), "secret")
        details.setProperty("totpPeriod", 1)
        details.setProperty("expiresAt", time.time() - 1)
        self.root.copyDetailsTotp()
        self.assertEqual(self.detail_requests[-1], ("/Work/GitHub", True, True))
        self.assertEqual(details.property("totpCode"), "")
        self.assertEqual(self.copied_values, [])
        self.root.setDetailsTotp("/Work/GitHub", "654321", time.time() + 30)
        self.assertEqual(details.property("totpCode"), "654321")
        self.assertEqual(self.details_text("password"), "secret")
        self.root.clearDetailsSecrets()
        self.assertEqual(details.property("fields").toVariant(), [])
        self.assertEqual(details.property("totpCode"), "")

    def test_totp_badges_show_countdown(self):
        delegate = self.root.findChild(QQuickItem, "entryList").itemAtIndex(0)
        badge = delegate.findChild(QQuickItem, "totpBadge")
        self.assertEqual(badge.property("period"), 30)
        self.assertGreaterEqual(badge.property("remaining"), 1)
        self.assertLessEqual(badge.property("remaining"), 30)

    def test_details_copy_buttons(self):
        self.root.showDetails()
        self.root.setDetails("/Work/GitHub", self.github_fields(), [], "123456", time.time() + 30)
        QTest.qWait(20)
        self.click(self.root.findChild(QQuickItem, "detailsTitleCopyButton"))
        self.click(self.item("detailsCopyButton:username"))
        self.click(self.item("detailsCopyButton:urls"))
        self.click(self.item("detailsCopyButton:password"))
        self.click(self.root.findChild(QQuickItem, "detailsTotpCopyButton"))
        self.assertEqual(self.copied_values, [
            ("GitHub", "Title copied for 15 seconds."),
            ("octocat", "Username copied for 15 seconds."),
            ("https://github.com", "URL copied for 15 seconds."),
            ("secret", "Password copied for 15 seconds."),
            ("123456", "Code copied for 15 seconds."),
        ])
        self.assertEqual([sensitive for _, sensitive in self.copy_metadata], [
            False, False, False, True, True,
        ])
        self.assertGreater(self.copy_metadata[-1][0], time.time())

    def test_avatars_use_the_phone_colours_until_a_website_icon_arrives(self):
        entry_list = self.root.findChild(QQuickItem, "entryList")
        for index in range(entry_list.property("count")):
            delegate = entry_list.itemAtIndex(index)
            avatar = delegate.findChild(QQuickItem, "entryIcon")
            self.assertEqual(avatar.property("color").name(), phone_tile(delegate.property("title")))
            self.assertEqual(delegate.findChild(QQuickItem, "entryIconLetter").property("text"), delegate.property("title")[0])

        directory = tempfile.TemporaryDirectory()
        self.addCleanup(directory.cleanup)
        path = Path(directory.name) / "github.png"
        image = QImage(64, 64, QImage.Format.Format_ARGB32)
        image.fill(QColor("#000000"))
        image.save(str(path))
        github = dict(self.entries[0], site="github.com", icon="")
        self.root.setEntries([github, *self.entries[1:]], ["Personal", "Work"])
        self.root.openOverlay("github")
        QTest.qWait(20)
        self.root.showDetails()
        self.root.setWebsiteIcon("github.com", QUrl.fromLocalFile(str(path)).toString(), 64)
        QTest.qWait(200)
        details_icon = self.root.findChild(QQuickItem, "detailsIcon")
        self.assertTrue(details_icon.property("hasImage"))
        self.root.detailsAction()
        QTest.qWait(200)
        avatar = entry_list.itemAtIndex(0).findChild(QQuickItem, "entryIcon")
        self.assertTrue(avatar.property("hasImage"))
        self.assertFalse(entry_list.itemAtIndex(0).findChild(QQuickItem, "entryIconLetter").property("visible"))
        mail = dict(self.entries[0], path="/Mail", title="Mail", site="accounts.google.com", sites="accounts.google.com\ngmail.com", icon="file:///g.png", iconQuality=32)
        self.root.setEntries([mail], ["Personal", "Work"])
        self.root.setWebsiteIcon("gmail.com", "file:///gmail.png", 256)
        self.root.setWebsiteIcon("accounts.google.com", "file:///blurry.png", 16)
        self.assertEqual(self.root.property("allEntries").toVariant()[0]["icon"], "file:///gmail.png", "the sharper icon of another address of the entry wins")

    def test_notes_and_cards_show_their_kind_and_enter_opens_details(self):
        note, card = self.kind_entries()
        self.root.setEntries([*self.entries, note, card], ["Personal", "Work"])
        self.root.openOverlay("wi-fi")
        QTest.qWait(20)
        delegate = self.root.findChild(QQuickItem, "entryList").itemAtIndex(0)
        self.assertEqual(delegate.property("path"), "/Wi-Fi")
        self.assertTrue(self.find_item("entryTag:note", delegate).isVisible())
        self.assertIsNone(self.find_item("entryTag:totp", delegate), "the TOTP bar already stands for 2FA")
        self.root.choose("password", "type")
        self.assertEqual(self.root.property("status"), "This entry has no password")
        self.root.choose("username", "copy")
        self.assertEqual(self.root.property("status"), "This entry has no username")
        self.assertEqual(self.selected_values, [])
        self.root.choose("totp", "copy")
        self.assertEqual(self.selected_values, [("/Wi-Fi", "totp", "copy")])

        QTest.keyClick(self.root, Qt.Key.Key_Return)
        self.assertEqual(self.root.property("view"), "details")
        self.assertEqual(self.detail_requests[-1], ("/Wi-Fi", True, False))
        self.assertEqual(self.root.findChild(QQuickItem, "detailsKind").property("text"), "Note  ·  General")
        self.assertFalse(self.root.findChild(QQuickItem, "detailsOpenButton").property("visible"))
        self.assertEqual(len(self.selected_values), 1)

        self.root.detailsAction()
        self.root.openOverlay("card")
        QTest.qWait(20)
        self.assertEqual(self.entry_paths(), ["/Visa"])
        self.root.openOverlay("github")
        QTest.qWait(20)
        login = self.root.findChild(QQuickItem, "entryList").itemAtIndex(0)
        self.assertIsNone(self.find_item("entryTag:note", login))

    def test_tags_show_on_rows_and_their_filter_appears_only_while_searching(self):
        note, card = self.kind_entries()
        router = dict(note, title="Home router", path="/Router", kind="login", hasPassword=True, hasTotp=False,
                      url="androidapp://com.android.settings", tags="wifi")
        self.root.setEntries([*self.entries, note, card, router], ["Personal", "Work"])
        closed = []
        self.root.closeRequested.connect(lambda: closed.append(True))
        self.root.openOverlay("")
        QTest.qWait(20)
        strip = self.item("tagStrip")
        self.assertFalse(strip.isVisible(), "the tag filter takes no room until the search is used")
        self.assertEqual([chip["label"] for chip in self.root.property("tagChips").toVariant()], ["Note  1", "Card  1", "Wi-Fi  1", "2FA  2"])

        self.root.openOverlay("o")
        QTest.qWait(20)
        self.assertTrue(strip.isVisible())
        self.click(self.item("tag:wifi"))
        self.assertEqual(self.entry_paths(), ["/Router"])
        row = self.root.findChild(QQuickItem, "entryList").itemAtIndex(0)
        self.assertTrue(self.find_item("entryTag:wifi", row).isVisible())
        self.assertEqual(row.findChild(QQuickItem, "entrySubtitle").property("text"), "", "an app address is no subtitle")

        QTest.keyClick(self.root, Qt.Key.Key_Escape)
        self.assertEqual(self.root.property("currentTag"), "wifi")
        self.assertTrue(strip.isVisible(), "a chosen tag keeps its filter in sight")
        self.assertEqual(self.entry_paths(), ["/Router"])
        QTest.keyClick(self.root, Qt.Key.Key_Escape)
        self.assertEqual(self.root.property("currentTag"), "")
        self.assertFalse(strip.isVisible())
        self.assertEqual(self.root.findChild(QQuickItem, "entryList").property("count"), len(self.entries) + 3)
        self.assertEqual(closed, [])

        self.root.openOverlay("wifi")
        QTest.qWait(20)
        self.assertIn("/Router", self.entry_paths())
        self.root.openOverlay("2fa")
        QTest.qWait(20)
        self.assertEqual(sorted(self.entry_paths()), ["/Wi-Fi", "/Work/GitHub"])
        self.root.setEntries([card], ["Personal"])
        self.assertEqual([chip["name"] for chip in self.root.property("tagChips").toVariant()], ["card"])

    def test_details_show_any_fields_and_copy_the_main_secret(self):
        note, card = self.kind_entries()
        self.root.setEntries([*self.entries, note, card], ["Personal", "Work"])
        self.root.openOverlay("visa")
        QTest.qWait(20)
        self.root.showDetails()
        self.assertTrue(self.root.findChild(QQuickItem, "entryDetails").property("visible"))
        self.assertFalse(self.root.findChild(QQuickItem, "detailsEditButton").property("enabled"))
        fields = [
            self.field("card.holder", "Card holder", "J DOE"),
            self.field("card.number", "Card number", "4111 1111 1111 1111", secret=True),
            self.field("notes", "Notes", "line one\nline two", multiline=True),
            self.field("custom.Bank phone", "Bank phone", "+1 555"),
        ]
        self.root.setDetails("/Visa", fields, [{"name": "card.png", "size": "5 B"}], "", 0)
        QTest.qWait(20)
        self.assertTrue(self.root.findChild(QQuickItem, "detailsEditButton").property("enabled"))
        self.assertEqual(self.details_text("card.holder"), "J DOE")
        self.assertEqual(self.details_text("card.number"), "••••••••••")
        self.assertEqual(self.details_text("notes"), "line one\nline two")
        self.assertEqual(self.details_text("custom.Bank phone"), "+1 555")
        self.assertEqual(self.item("detailsFile:card.png").property("text"), "card.png  ·  5 B")
        self.assertFalse(self.item("detailsShowButton:card.holder").property("visible"))
        modifiers = Qt.KeyboardModifier.ControlModifier | Qt.KeyboardModifier.AltModifier
        QTest.keyClick(self.root, Qt.Key.Key_C, modifiers)
        self.click(self.item("detailsCopyButton:custom.Bank phone"))
        self.assertEqual(self.copied_values, [
            ("4111 1111 1111 1111", "Card number copied for 15 seconds."),
            ("+1 555", "Bank phone copied for 15 seconds."),
        ])
        self.assertEqual([sensitive for _, sensitive in self.copy_metadata], [True, False])

        self.root.detailsAction()
        self.root.openOverlay("wi-fi")
        QTest.qWait(20)
        self.root.showDetails()
        self.root.setDetails("/Wi-Fi", [self.field("notes", "Notes", "router: ASUS", multiline=True)], [], "123456", time.time() + 30)
        QTest.qWait(20)
        QTest.keyClick(self.root, Qt.Key.Key_C, modifiers)
        self.assertEqual(self.copied_values[-1], ("router: ASUS", "Notes copied for 15 seconds."))
        self.assertEqual(self.copy_metadata[-1][1], False)

    def test_editor_creates_each_kind_with_its_own_fields(self):
        self.root.startAdd()
        form = self.root.findChild(QQuickItem, "entryForm")
        title = self.root.findChild(QQuickItem, "entryTitleField")
        username = self.root.findChild(QQuickItem, "entryUsernameField")
        totp = self.root.findChild(QQuickItem, "entryTotpField")
        add_totp = self.root.findChild(QQuickItem, "addTotpButton")
        save = self.root.findChild(QQuickItem, "saveEntryButton")
        self.assertTrue(totp.property("visible"))
        self.assertFalse(add_totp.property("visible"))

        self.click(self.item("entryKindButton:card"))
        self.assertEqual(form.property("kind"), "card")
        self.assertFalse(username.property("visible"))
        self.assertFalse(totp.property("visible"))
        self.assertTrue(add_totp.property("visible"))
        title.setProperty("text", "Visa")
        number = self.root.findChild(QQuickItem, "entryCardNumberField").parentItem()
        self.assertFalse(number.property("shown"))
        self.click(self.root.findChild(QQuickItem, "entryCardNumberFieldShow"))
        self.assertTrue(number.property("shown"))
        for name, value in (("entryCardHolderField", "J DOE"), ("entryCardNumberField", "4111 1111 1111 1111"),
                            ("entryCardExpiryField", "04/29"), ("entryCardCvvField", "123"), ("entryCardPinField", "0000"),
                            ("entryNotesField", "Daily card")):
            self.root.findChild(QQuickItem, name).setProperty("text", value)
        self.click(add_totp)
        self.assertTrue(totp.property("visible"))
        self.click(save)
        self.assertEqual(self.saved_entries, [{
            "originalPath": "", "kind": "card", "group": "", "title": "Visa",
            "values": {"notes": "Daily card", "totp": "", "card.holder": "J DOE", "card.number": "4111 1111 1111 1111",
                       "card.expiry": "04/29", "card.cvv": "123", "card.pin": "0000"},
            "period": 30, "digits": 6, "algorithm": "SHA1",
        }])

        self.root.discardEditor()
        self.root.startAdd()
        self.assertEqual(form.property("kind"), "login")
        self.click(self.item("entryKindButton:ssh"))
        private = self.root.findChild(QQuickItem, "entrySshPrivateField")
        self.assertFalse(private.property("visible"))
        self.click(self.root.findChild(QQuickItem, "privateKeyShowButton"))
        self.assertTrue(private.property("visible"))
        title.setProperty("text", "Deploy")
        self.root.findChild(QQuickItem, "entrySshPublicField").setProperty("text", "ssh-ed25519 AAAA deploy\n")
        private.setProperty("text", "-----BEGIN KEY-----\nabc\n-----END KEY-----\n")
        self.root.findChild(QQuickItem, "entrySshPassphraseField").setProperty("text", "pass")
        self.click(save)
        self.assertEqual(self.saved_entries[-1]["values"], {
            "notes": "", "totp": "", "ssh.public": "ssh-ed25519 AAAA deploy",
            "ssh.private": "-----BEGIN KEY-----\nabc\n-----END KEY-----", "ssh.passphrase": "pass",
        })

        self.root.discardEditor()
        self.root.startAdd()
        self.click(self.item("entryKindButton:note"))
        title.setProperty("text", "Wi-Fi")
        self.root.findChild(QQuickItem, "entryNotesField").setProperty("text", "ASUS\ncorrect horse")
        self.click(save)
        self.assertEqual(self.saved_entries[-1]["kind"], "note")
        self.assertEqual(self.saved_entries[-1]["values"], {"notes": "ASUS\ncorrect horse", "totp": ""})

    def test_editing_keeps_the_kind_and_loads_every_field(self):
        _, card = self.kind_entries()
        self.root.setEntries([*self.entries, card], ["Personal", "Work"])
        self.root.startEdit(card)
        form = self.root.findChild(QQuickItem, "entryForm")
        self.assertEqual(form.property("kind"), "card")
        self.assertFalse(form.property("creating"))
        self.assertFalse(self.item("entryKindButton:login").isVisible())
        self.root.setEditorValues("/Visa", {
            "card.holder": "J DOE", "card.number": "4111", "card.expiry": "04/29", "card.cvv": "", "card.pin": "",
            "notes": "", "totp": TOTP,
        }, "snapshot /Visa")
        self.assertTrue(self.root.findChild(QQuickItem, "entryTotpField").property("visible"))
        self.root.findChild(QQuickItem, "entryCardCvvField").setProperty("text", "999")
        self.click(self.root.findChild(QQuickItem, "saveEntryButton"))
        self.assertEqual(self.saved_entries, [{
            "originalPath": "/Visa", "kind": "card", "group": "Personal", "title": "Visa",
            "values": {"notes": "", "totp": TOTP, "card.holder": "J DOE", "card.number": "4111", "card.expiry": "04/29",
                       "card.cvv": "999", "card.pin": ""},
            "period": 30, "digits": 6, "algorithm": "SHA1",
        }])
        self.assertEqual(self.saved_snapshots, ["snapshot /Visa"])

    def test_fresh_sms_codes_show_above_the_list_and_type_or_copy(self):
        banner = self.root.findChild(QQuickItem, "smsBanner")
        self.assertFalse(banner.property("visible"))
        self.root.chooseSms("type")
        self.assertEqual(self.root.property("status"), "No SMS code in the last 5 minutes")
        now = time.time() * 1000
        self.root.setSmsCodes([
            {"code": "482913", "sender": "Bank", "received": now - 130_000, "device": "Pixel, owner"},
            {"code": "111222", "sender": "Shop", "received": now - 200_000, "device": "Pixel, work"},
        ])
        QTest.qWait(60)
        self.assertTrue(banner.property("visible"))
        self.assertEqual(self.root.findChild(QQuickItem, "smsCodeText").property("text"), "482 913")
        self.assertEqual(self.root.findChild(QQuickItem, "smsCodeSource").property("text"), "Bank  ·  2 min ago")
        self.click(self.root.findChild(QQuickItem, "smsTypeButton"))
        QTest.keyClick(self.root, Qt.Key.Key_0, Qt.KeyboardModifier.ControlModifier | Qt.KeyboardModifier.AltModifier)
        self.click(self.root.findChild(QQuickItem, "smsCopyButton"))
        self.assertEqual(self.sms_selections, [("482913", "type"), ("482913", "copy"), ("482913", "copy")])

        self.root.setSmsCodes([{"code": "482913", "sender": "Bank", "received": now - 301_000, "device": "Pixel"}])
        QTest.qWait(60)
        self.assertFalse(banner.property("visible"))
        self.root.setSmsCodes([{"code": "4829", "sender": "Bank", "received": now, "device": "Pixel"}])
        QTest.qWait(60)
        self.assertEqual(self.root.findChild(QQuickItem, "smsCodeText").property("text"), "4829")
        self.root.clearSecrets()
        self.assertFalse(banner.property("visible"))

    def test_strong_passwords_are_typed_kept_and_saved_as_logins(self):
        view = self.root.findChild(QQuickItem, "generatedPasswords")
        self.root.setTargetContext("Create account \u2014 Shop \u2014 Mozilla Firefox", "firefox", "firefox")
        self.root.openOverlay("")
        QTest.keyClick(self.root, Qt.Key.Key_P, Qt.KeyboardModifier.ControlModifier)
        self.assertEqual(self.root.property("view"), "generated")
        self.assertTrue(view.property("visible"))
        self.assertEqual(self.generated_requests, ["fresh", "list"])
        self.root.setFreshPassword("abcdef-ghijkl-mnopq1")
        now = time.time() * 1000
        self.root.setGeneratedPasswords([
            {"id": "kept-1", "password": "kept-secret-1", "place": "Bank", "created": now - 3 * 3600_000, "username": "me@bank"},
            {"id": "kept-2", "password": "kept-secret-2", "place": "", "created": now - 30_000},
        ])
        QTest.qWait(60)
        self.assertEqual(self.root.findChild(QQuickItem, "freshPasswordText").property("text"), "abcdef-ghijkl-mnopq1")
        self.assertEqual(self.root.findChild(QQuickItem, "keptList").property("count"), 2)
        kept = self.root.findChild(QQuickItem, "keptList").itemAtIndex(0)
        labels = [child.property("text") for child in self.descendants(kept) if child.property("text")]
        self.assertTrue(any("Bank" in label and "me@bank" in label for label in labels), labels)

        QTest.keyClick(self.root, Qt.Key.Key_Return)
        QTest.keyClick(self.root, Qt.Key.Key_R, Qt.KeyboardModifier.ControlModifier)
        QTest.keyClick(self.root, Qt.Key.Key_Down)
        QTest.keyClick(self.root, Qt.Key.Key_2, Qt.KeyboardModifier.ControlModifier | Qt.KeyboardModifier.AltModifier)
        self.assertEqual(self.generated_uses, [
            ("", "abcdef-ghijkl-mnopq1", "Create account \u2014 Shop \u2014 Mozilla Firefox", "type"),
            ("kept-1", "kept-secret-1", "Bank", "copy"),
        ])
        self.assertEqual(self.generated_requests, ["fresh", "list", "fresh"])

        QTest.keyClick(self.root, Qt.Key.Key_Down)
        QTest.keyClick(self.root, Qt.Key.Key_Delete)
        self.assertEqual(self.generated_forgets, [])
        QTest.keyClick(self.root, Qt.Key.Key_Delete)
        self.assertEqual(self.generated_forgets, ["kept-2"])

        QTest.keyClick(self.root, Qt.Key.Key_Up)
        QTest.keyClick(self.root, Qt.Key.Key_Up)
        QTest.keyClick(self.root, Qt.Key.Key_S, Qt.KeyboardModifier.ControlModifier)
        self.assertEqual(self.root.property("view"), "editor")
        form = self.root.findChild(QQuickItem, "entryForm")
        self.assertEqual(form.property("title"), "Create account")
        self.assertEqual(self.root.findChild(QQuickItem, "entryPasswordField").property("text"), "abcdef-ghijkl-mnopq1")
        self.root.discardEditor()

        self.root.openOverlay("")
        QTest.keyClick(self.root, Qt.Key.Key_P, Qt.KeyboardModifier.ControlModifier)
        QTest.keyClick(self.root, Qt.Key.Key_Escape)
        self.assertEqual(self.root.property("view"), "list")
        self.root.clearSecrets()
        self.assertEqual(view.property("fresh"), "")
        self.assertEqual(view.property("keptCount"), 0)

    def test_selected_entry_and_search_survive_reopen_for_one_minute(self):
        entry_list = self.root.findChild(QQuickItem, "entryList")
        search = self.root.findChild(QQuickItem, "searchInput")
        entry_list.setProperty("currentIndex", 2)
        self.root.hide()
        self.root.openOverlay("")
        self.assertEqual(entry_list.property("currentIndex"), 2)
        self.assertEqual(search.property("text"), "")

        self.root.openOverlay("git")
        entry_list.setProperty("currentIndex", 1)
        self.root.hide()
        self.root.openOverlay("git")
        self.assertEqual(entry_list.property("currentIndex"), 1)
        self.assertEqual(search.property("text"), "git")

        self.root.setProperty("rememberedEntryTime", 0)
        self.root.openOverlay("git")
        self.assertEqual(entry_list.property("currentIndex"), 0)

    def test_used_entry_survives_other_windows_for_five_minutes(self):
        entry_list = self.root.findChild(QQuickItem, "entryList")
        self.root.setTargetContext("GitHub", "firefox", "firefox")
        self.root.openOverlay("")
        entry_list.setProperty("currentIndex", 2)
        self.root.choose("username", "type")
        self.root.hide()

        self.root.setTargetContext("Terminal", "foot", "foot")
        self.root.openOverlay("")
        self.assertEqual(self.root.currentEntry().property("path"), "/Personal/Mail")
        self.root.hide()
        self.root.setTargetContext("GitLab", "firefox", "firefox")
        self.root.openOverlay("")
        self.assertEqual(self.root.currentEntry().property("path"), "/Work/GitLab", "an entry made for this window wins over one used elsewhere")

        entry_list.setProperty("currentIndex", 2)
        remembered = self.root.currentEntry().property("path")
        self.root.hide()
        self.root.openOverlay("")
        self.assertEqual(self.root.currentEntry().property("path"), remembered)

        self.root.hide()
        self.root.setProperty("rememberedEntryTime", 0)
        self.root.setProperty("usedEntryTime", time.time() * 1000 - 301000)
        self.root.setTargetContext("GitHub", "firefox", "firefox")
        self.root.openOverlay("")
        self.assertEqual(self.root.currentEntry().property("path"), "/Work/GitHub")

    def test_details_copy_counts_as_a_use(self):
        self.root.setTargetContext("GitLab", "firefox", "firefox")
        self.root.openOverlay("mail")
        self.root.showDetails()
        self.root.setDetails("/Personal/Mail", [self.field("password", "Password", "secret", secret=True)], [], "", 0)
        QTest.qWait(20)
        self.click(self.item("detailsCopyButton:password"))
        self.root.hide()
        self.root.setTargetContext("Terminal", "foot", "foot")
        self.root.openOverlay("")
        self.assertEqual(self.root.currentEntry().property("path"), "/Personal/Mail")

    def test_chips_count_entries_and_general_holds_the_ungrouped(self):
        loose = dict(self.entries[0], title="Loose", group="", path="/Loose", url="https://loose.example")
        self.root.setEntries(self.entries + [loose], ["Personal", "Work"])
        labels = [chip["label"] for chip in self.root.property("groupChips").toVariant()]
        self.assertEqual(labels, ["All  4", "General  1", "Personal  1", "Work  2"])
        general = self.root.property("groupChips").toVariant()[1]["name"]
        self.root.selectGroup(general)
        self.assertEqual(self.root.currentEntry().property("path"), "/Loose")
        self.root.startAdd()
        self.assertEqual(self.root.findChild(QQuickItem, "entryGroupField").property("editText"), "General")
        self.root.discardEditor()
        self.root.selectGroup("Work")
        self.root.startAdd()
        self.root.closeEditor()
        self.root.selectGroup("Personal")
        self.root.startAdd()
        self.assertEqual(self.root.findChild(QQuickItem, "entryGroupField").property("editText"), "Personal", "a kept draft follows the chip until its group is picked by hand")
        self.root.discardEditor()

    def test_escape_closes_help_then_clears_search_then_hides(self):
        search = self.root.findChild(QQuickItem, "searchInput")
        search.setProperty("text", "git")
        self.root.toggleHelp()
        QTest.keyClick(self.root, Qt.Key.Key_Escape)
        self.assertFalse(self.root.property("helpVisible"))
        self.assertTrue(self.root.property("visible"))
        QTest.keyClick(self.root, Qt.Key.Key_Escape)
        self.assertEqual(search.property("text"), "")
        self.assertTrue(self.root.property("visible"))

    def test_details_delete_is_confirmed_with_enter_and_escape_backs_out(self):
        self.root.showDetails()
        QTest.qWait(30)
        details = self.root.findChild(QQuickItem, "entryDetails")
        QTest.keyClick(self.root, Qt.Key.Key_Delete)
        self.assertTrue(details.property("confirmDelete"))
        QTest.keyClick(self.root, Qt.Key.Key_Escape)
        self.assertFalse(details.property("confirmDelete"))
        self.assertEqual(self.root.property("view"), "details")
        QTest.keyClick(self.root, Qt.Key.Key_Delete)
        QTest.keyClick(self.root, Qt.Key.Key_Return)
        self.assertEqual(self.deleted_entries, ["/Work/GitHub"])

    def test_groups_are_managed_from_the_keyboard(self):
        self.root.showGroupManager()
        QTest.qWait(30)
        manager = self.root.findChild(QQuickItem, "groupManager")
        QTest.keyClick(self.root, Qt.Key.Key_N, Qt.KeyboardModifier.ControlModifier)
        QTest.qWait(30)
        self.assertTrue(self.root.findChild(QQuickItem, "newGroupName").property("activeFocus"))
        QTest.keyClick(self.root, Qt.Key.Key_Escape)
        self.assertFalse(manager.property("creatingNew"))
        self.assertEqual(self.root.property("view"), "groups")
        QTest.keyClick(self.root, Qt.Key.Key_Return)
        QTest.qWait(30)
        self.assertEqual(manager.property("editingPath"), "Personal")
        stack, fields = [self.root.contentItem()], []
        while stack:
            current = stack.pop()
            if current.objectName() == "groupRenameField" and current.isVisible():
                fields.append(current)
            stack.extend(current.childItems())
        self.assertEqual(len(fields), 1)
        self.assertTrue(fields[0].property("activeFocus"))
        self.root.mutationFinished("Group renamed")
        self.assertEqual(self.root.property("view"), "groups", "the manager stays open for the next change")
        self.assertEqual(self.root.property("status"), "Group renamed")

    def test_a_saved_entry_is_selected_and_its_notice_outlives_the_reload(self):
        search = self.root.findChild(QQuickItem, "searchInput")
        search.setProperty("text", "mail")
        self.root.entrySaved("/Work/GitLab")
        self.root.setEntries(self.entries, ["Personal", "Work"])
        self.assertEqual(search.property("text"), "")
        self.assertEqual(self.root.currentEntry().property("path"), "/Work/GitLab")
        self.assertEqual(self.root.property("status"), "Entry saved")

    def test_typing_a_search_selects_the_best_match_not_the_old_row(self):
        entry_list = self.root.findChild(QQuickItem, "entryList")
        entry_list.setProperty("currentIndex", 1)
        self.root.findChild(QQuickItem, "searchInput").setProperty("text", "mail")
        self.assertEqual(self.root.currentEntry().property("path"), "/Personal/Mail")
        self.root.findChild(QQuickItem, "searchInput").setProperty("text", "https")
        self.assertIsNone(self.root.currentEntry(), "a scheme no longer matches every website")

    def test_an_edit_kept_with_escape_resumes_and_discard_asks_twice(self):
        entry = self.root.currentEntry()
        self.root.startEdit(entry)
        self.root.setEditorValues(entry.property("path"), {"username": "octocat", "password": "secret"}, "snapshot")
        self.root.findChild(QQuickItem, "entryTitleField").setProperty("text", "GitHub work")
        QTest.keyClick(self.root, Qt.Key.Key_Escape)
        self.assertEqual(self.root.property("view"), "list")
        self.root.startEdit(self.root.currentEntry())
        self.assertEqual(self.root.findChild(QQuickItem, "entryTitleField").property("text"), "GitHub work")
        QTest.keyClick(self.root, Qt.Key.Key_W, Qt.KeyboardModifier.ControlModifier)
        self.assertEqual(self.root.property("view"), "editor")
        QTest.keyClick(self.root, Qt.Key.Key_W, Qt.KeyboardModifier.ControlModifier)
        self.assertEqual(self.root.property("view"), "list")
        self.assertEqual(self.root.property("status"), "Draft discarded")

    def test_deleting_twice_confirms_in_groups_and_enter_confirms_kept_passwords(self):
        self.root.showGroupManager()
        QTest.qWait(30)
        QTest.keyClick(self.root, Qt.Key.Key_Delete)
        QTest.keyClick(self.root, Qt.Key.Key_Delete)
        self.assertEqual(self.deleted_groups, ["Personal"])
        self.root.setProperty("view", "list")
        self.root.showGenerated()
        self.root.setGeneratedPasswords([{"id": "kept-1", "password": "kept-secret", "place": "Bank — Mozilla Firefox", "created": time.time() * 1000}])
        generated = self.root.findChild(QQuickItem, "generatedPasswords")
        generated.setProperty("currentIndex", 1)
        QTest.keyClick(self.root, Qt.Key.Key_Delete)
        QTest.keyClick(self.root, Qt.Key.Key_Escape)
        self.assertEqual(generated.property("deleteId"), "")
        self.assertEqual(self.root.property("view"), "generated")
        QTest.keyClick(self.root, Qt.Key.Key_Delete)
        QTest.keyClick(self.root, Qt.Key.Key_Return)
        self.assertEqual(self.generated_forgets, ["kept-1"])

    def test_escape_on_the_unlock_prompt_closes_and_never_saves_later(self):
        self.root.startAdd()
        self.root.findChild(QQuickItem, "entryTitleField").setProperty("text", "Draft")
        self.root.setProperty("savingEntry", True)
        self.root.showUnlock()
        closes = QSignalSpy(self.root.closeRequested)
        QTest.keyClick(self.root, Qt.Key.Key_Escape)
        self.assertEqual(len(closes), 1)
        self.assertEqual(self.root.property("view"), "editor", "the draft behind the prompt stays untouched")
        self.root.closeEditor()
        self.assertFalse(self.root.property("resubmitAfterUnlock"))

    def test_search_box_appears_only_with_text(self):
        search_box = self.root.findChild(QQuickItem, "searchBox")
        search = self.root.findChild(QQuickItem, "searchInput")
        add_button = self.root.findChild(QQuickItem, "addEntryButton")
        self.root.openOverlay("")
        QTest.qWait(20)
        self.assertEqual(search_box.property("height"), 0)
        self.assertEqual(search_box.property("opacity"), 0)
        self.assertTrue(search.property("activeFocus"))
        self.assertTrue(add_button.property("visible"))
        groups_top = add_button.mapToItem(self.root.findChild(QQuickItem, "mainColumn"), QPointF(0, 0)).y()
        self.assertLess(groups_top, 4)

        for character in "mail":
            QTest.keyClick(self.root, getattr(Qt.Key, f"Key_{character.upper()}"))
        QTest.qWait(20)
        self.assertEqual(search.property("text"), "mail")
        self.assertEqual(search_box.property("height"), 42)
        self.assertEqual(search_box.property("opacity"), 1)
        self.assertEqual(self.root.currentEntry().property("path"), "/Personal/Mail")

        for _ in "mail":
            QTest.keyClick(self.root, Qt.Key.Key_Backspace)
        QTest.qWait(20)
        self.assertEqual(search_box.property("height"), 0)
        self.assertTrue(search.property("activeFocus"))

        self.root.hide()
        self.root.openOverlay("git")
        QTest.qWait(20)
        self.assertEqual(search_box.property("height"), 42)

    def test_context_help_and_keyboard_actions(self):
        self.root.showDetails()
        QTest.keyClick(self.root, Qt.Key.Key_F1)
        self.assertTrue(self.root.property("helpVisible"))
        self.assertGreater(len(self.root.helpModel("details").toVariant()), 5)
        self.root.hideHelp()
        self.root.detailsAction()
        self.root.startAdd()
        self.root.findChild(QQuickItem, "entryTitleField").setProperty("text", "Keyboard")
        self.root.findChild(QQuickItem, "entryPasswordField").setProperty("text", "secret")
        QTest.keyClick(self.root, Qt.Key.Key_Return, Qt.KeyboardModifier.ControlModifier)
        self.assertEqual(self.saved_entries, [self.login("Keyboard", password="secret")])

        self.root.discardEditor()
        self.root.showGroupManager()
        QTest.keyClick(self.root, Qt.Key.Key_N, Qt.KeyboardModifier.ControlModifier)
        self.assertTrue(self.root.findChild(QQuickItem, "groupManager").property("creatingNew")
        )
        QTest.keyClick(self.root, Qt.Key.Key_F1)
        self.assertTrue(self.root.property("helpVisible"))
        self.assertGreater(len(self.root.helpModel("groups").toVariant()), 3)

    def test_details_buttons(self):
        self.root.showDetails()
        self.click(self.root.findChild(QQuickItem, "detailsOpenButton"))
        self.assertEqual(self.opened_urls, ["https://github.com"])
        self.click(self.root.findChild(QQuickItem, "detailsBackButton"))
        self.assertEqual(self.root.property("view"), "list")
        self.root.showDetails()
        self.root.setDetails("/Work/GitHub", self.github_fields(), [], "123456", time.time() + 30)
        self.click(self.root.findChild(QQuickItem, "detailsEditButton"))
        self.assertEqual(self.root.property("view"), "editor")
        self.assertTrue(self.root.property("loading"))

    def test_master_password_show_and_unlock_buttons(self):
        self.root.showUnlock()
        QTest.qWait(180)
        reveal = self.root.findChild(QQuickItem, "revealMasterPasswordButton")
        self.click(reveal)
        self.assertTrue(self.root.property("showMasterPassword"))
        self.click(reveal)
        self.assertFalse(self.root.property("showMasterPassword"))
        password = self.root.findChild(QQuickItem, "masterPasswordField")
        password.setProperty("text", "master secret")
        self.click(self.root.findChild(QQuickItem, "unlockButton"))
        self.assertEqual(self.unlock_passwords, ["master secret"])
        self.assertEqual(password.property("text"), "")

    def test_lock_clears_session_secrets_clipboard_and_stale_responses(self):
        with patch("overlay.RemoteTyper"):
            controller = Overlay(self.root)
        release_lock = threading.Event()
        try:
            controller.client.connection = object()

            def block_lock():
                controller.client.process = None
                release_lock.wait(2)

            controller.client.lock_session = Mock(side_effect=block_lock)
            controller.reading_value = True
            self.root.startEdit(self.entries[0])
            self.load_editor(self.entries[0], totp="otpauth://totp/GitHub?secret=JBSWY3DPEHPK3PXP")
            controller.copy_value("clipboard-secret", True)
            self.assertEqual(QApplication.clipboard().text(), "clipboard-secret")
            started = time.monotonic()
            controller.lock_session()
            self.assertLess(time.monotonic() - started, 0.2)
            self.assertTrue(controller.client._cancel_event.is_set())
            self.assertTrue(self.root.property("unlockVisible"))
            self.assertFalse(self.root.property("editorDraftAvailable"))
            self.assertEqual(self.root.findChild(QQuickItem, "entryPasswordField").property("text"), "")
            self.assertEqual(self.root.findChild(QQuickItem, "entryTotpField").property("text"), "")
            self.assertEqual(QApplication.clipboard().text(), "")
            QTest.qWait(20)
            controller.client.lock_session.assert_called_once_with()

            controller._edit_loaded(0, "/Work/GitHub", {"kind": "login", "values": {"password": "late-secret"}, "snapshot": "late"})
            self.assertEqual(self.root.findChild(QQuickItem, "entryPasswordField").property("text"), "")
        finally:
            release_lock.set()
            QTest.qWait(100)
            QApplication.clipboard().clear()
            controller.deleteLater()
            QTest.qWait(40)

    def test_unlock_and_error_are_dynamic_states(self):
        self.root.showUnlock()
        QTest.qWait(180)
        self.assertTrue(self.root.property("unlockVisible"))
        unlock_height = self.root.property("panelHeight")
        self.assertGreater(unlock_height, 0)
        self.root.showError("A representative error message")
        QTest.qWait(180)
        error_height = self.root.property("panelHeight")
        self.assertGreater(error_height, unlock_height)
        self.assertEqual(self.root.property("status"), "A representative error message")


if __name__ == "__main__":
    unittest.main()
