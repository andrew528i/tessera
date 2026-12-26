import base64
import ctypes
import hashlib
import hmac
import json
import os
import pathlib
import re
import shutil
import socket
import subprocess
import sys
import tempfile
import time

from gi.repository import Gio, GLib


class Failure(Exception):
    pass


def assert_isolated():
    if os.environ.get("TESSERA_ISOLATED") != "1":
        raise Failure("Desktop tests only run in an isolated session: use make -C desktop e2e (or test)")
    bus = os.environ.get("DBUS_SESSION_BUS_ADDRESS", "").split(",")[0].strip()
    runtime = os.environ.get("XDG_RUNTIME_DIR", "")
    uid = os.getuid()
    defaults = {f"unix:path=/run/user/{uid}/bus"}
    if runtime:
        defaults.add(f"unix:path={runtime}/bus")
    if not bus.startswith("unix:") or bus in defaults:
        raise Failure(f"Desktop tests refuse the session bus {bus!r}: use make -C desktop e2e")


TABS = ["Passwords", "Devices", "Trash", "Settings"]
TOOLS = ["Password check", "Journal", "Import and export"]
SLOW = float(os.environ.get("TESSERA_E2E_SLOW", "4"))


def check(predicate):
    try:
        return predicate()
    except Exception:
        return None


def wait(describe, predicate, timeout=15.0, interval=0.1):
    deadline = time.time() + timeout * SLOW
    while time.time() < deadline:
        value = check(predicate)
        if value:
            return value
        time.sleep(interval)
    value = check(predicate)
    if value:
        return value
    raise Failure(f"timed out waiting for {describe}")


def totp_code(secret, digits=6, period=30):
    key = base64.b32decode(secret.upper() + "=" * (-len(secret) % 8))
    counter = int(time.time()) // period
    digest = hmac.new(key, counter.to_bytes(8, "big"), hashlib.sha1).digest()
    offset = digest[-1] & 0x0F
    value = int.from_bytes(digest[offset : offset + 4], "big") & 0x7FFFFFFF
    return str(value % (10 ** digits)).zfill(digits)


class Desktop:
    def __init__(self, binary, daemon, fixture):
        assert_isolated()
        self.binary = pathlib.Path(binary).resolve()
        self.daemon = pathlib.Path(daemon).resolve()
        self.fixture = pathlib.Path(fixture).resolve()
        if not self.binary.is_file():
            raise Failure(f"tessera-desktop binary not found: {self.binary}")
        if not self.daemon.is_file():
            raise Failure(f"tesserad binary not found: {self.daemon}")
        if not self.fixture.is_file():
            raise Failure(f"import fixture not found: {self.fixture}")
        self.base = pathlib.Path(tempfile.mkdtemp(prefix="tessera-e2e-"))
        self.home = self.base / "home"
        self.runtime = self.base / "run"
        for directory in [
            self.home / ".config",
            self.home / ".local" / "share",
            self.home / ".local" / "state",
            self.home / ".cache",
            self.runtime,
        ]:
            directory.mkdir(parents=True, exist_ok=True)
        os.chmod(self.runtime, 0o700)
        geometry = self.home / ".config" / "tessera-desktop" / "Tessera.conf"
        geometry.parent.mkdir(parents=True, exist_ok=True)
        geometry.write_text("[General]\nwidth=1200\nheight=780\n")
        self.socket = self.base / "tessera.sock"
        self.env = os.environ.copy()
        self.env.update(
            {
                "HOME": str(self.home),
                "XDG_RUNTIME_DIR": str(self.runtime),
                "XDG_CONFIG_HOME": str(self.home / ".config"),
                "XDG_DATA_HOME": str(self.home / ".local" / "share"),
                "XDG_STATE_HOME": str(self.home / ".local" / "state"),
                "XDG_CACHE_HOME": str(self.home / ".cache"),
                "QT_QPA_PLATFORM": "xcb",
                "QT_LINUX_ACCESSIBILITY_ALWAYS_ON": "1",
                "XDG_CURRENT_DESKTOP": "KDE",
                "LANG": "en_US.UTF-8",
                "LC_ALL": "C.UTF-8",
                "TESSERA_SOCKET": str(self.socket),
                "XDG_DATA_DIRS": ":".join(
                    directory
                    for directory in os.environ.get("XDG_DATA_DIRS", "/usr/local/share:/usr/share").split(":")
                    if directory and not (pathlib.Path(directory) / "dbus-1" / "services" / "dev.panzer.tessera.Desktop.service").exists()
                ),
            }
        )
        for key in ("AT_SPI_BUS_ADDRESS", "DBUS_SESSION_BUS_ADDRESS_ORIGINAL"):
            self.env.pop(key, None)
        self.processes = []
        self.app = None
        self.watcher_log = self.base / "watcher.log"
        self.app_log = self.base / "app.log"
        self.app_output = None
        self.gio = None
        self.atspi = None
        self.x11 = None

    def spawn(self, name, *arguments, log=None):
        output = open(log or (self.base / f"{name}.log"), "w")
        process = subprocess.Popen(list(arguments), env=self.env, stdout=output, stderr=subprocess.STDOUT)
        self.processes.append((name, process))
        return process

    def start_services(self):
        if not self.env.get("DISPLAY"):
            raise Failure("DISPLAY is not set; run the script under xvfb-run")
        if not self.env.get("DBUS_SESSION_BUS_ADDRESS"):
            raise Failure("DBUS_SESSION_BUS_ADDRESS is not set; run the script under dbus-run-session")
        self.spawn("watcher", sys.executable, str(pathlib.Path(__file__).with_name("watcher.py")), log=self.watcher_log)
        launcher = os.environ.get("TESSERA_AT_SPI_LAUNCHER", "/run/current-system/sw/libexec/at-spi-bus-launcher")
        registry = os.environ.get("TESSERA_AT_SPI_REGISTRYD", "/run/current-system/sw/libexec/at-spi2-registryd")
        if not pathlib.Path(registry).is_file():
            raise Failure(f"AT-SPI registry not found ({registry})")
        bus_config_source = pathlib.Path(os.environ.get("TESSERA_AT_SPI_CONFIG", str(pathlib.Path(launcher).parent.parent / "share" / "defaults" / "at-spi2" / "accessibility.conf")))
        if not bus_config_source.is_file():
            raise Failure(f"AT-SPI bus configuration not found ({bus_config_source})")
        atspi_dir = self.runtime / "at-spi"
        atspi_dir.mkdir(mode=0o700, exist_ok=True)
        bus_socket = atspi_dir / "bus_0"
        config = self.base / "accessibility.conf"
        config.write_text(bus_config_source.read_text().replace("<listen>unix:dir=/tmp</listen>", f"<listen>unix:path={bus_socket}</listen>"))
        dbus_daemon = os.environ.get("TESSERA_DBUS_DAEMON", "dbus-daemon")
        self.spawn("at-spi-bus", dbus_daemon, "--config-file", str(config), "--nofork")
        bus = wait("the accessibility bus", lambda: bus_socket if bus_socket.exists() else None, 10.0)
        self.env["AT_SPI_BUS_ADDRESS"] = "unix:path=" + str(bus)
        os.environ["AT_SPI_BUS_ADDRESS"] = self.env["AT_SPI_BUS_ADDRESS"]
        self.spawn("at-spi-registry", registry)
        self.spawn(
            "tesserad",
            self.daemon,
            "--state",
            str(self.base / "state"),
            "--socket",
            str(self.socket),
            "--owner",
            str(os.getuid()),
        )
        wait("the daemon socket", self.socket.exists, 15.0)
        self.request({"op": "init", "password": MASTER}, expect_ok=True)
        time.sleep(0.4)
        os.environ["AT_SPI_BUS_ADDRESS"] = self.env["AT_SPI_BUS_ADDRESS"]
        self.gio = Gio.bus_get_sync(Gio.BusType.SESSION, None)
        import pyatspi

        self.atspi = pyatspi
        self.x11 = X11(self.env["DISPLAY"])

    def request(self, *requests, expect_ok=False):
        stream = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
        stream.connect(str(self.socket))
        reader = stream.makefile("rw")
        reply = None
        for item in requests:
            reader.write(json.dumps(item) + "\n")
            reader.flush()
            reply = json.loads(reader.readline())
        stream.close()
        if expect_ok and "ok" not in reply:
            raise Failure(f"daemon refused {requests}: {reply}")
        return reply

    def start_app(self, *arguments):
        output = open(self.app_log, "w")
        process = subprocess.Popen([str(self.binary), *arguments], env=self.env, stdout=output, stderr=subprocess.STDOUT)
        self.app = process
        self.processes.append(("app", process))
        self.gio = Gio.bus_get_sync(Gio.BusType.SESSION, None)
        wait("the main window", lambda: self.main_frame() is not None, 15.0)
        return process

    def stop_app(self):
        if self.app and self.app.poll() is None:
            self.app.terminate()
            try:
                self.app.wait(timeout=3)
            except subprocess.TimeoutExpired:
                self.app.kill()
                self.app.wait()
        self.app = None

    def close(self):
        for name, process in reversed(self.processes):
            if process.poll() is None:
                process.terminate()
                try:
                    process.wait(timeout=3)
                except subprocess.TimeoutExpired:
                    process.kill()
                    process.wait()
        shutil.rmtree(self.base, ignore_errors=True)

    def call(self, name, path, interface, method, signature=None, arguments=None):
        params = GLib.Variant(signature, arguments) if signature else None
        return self.gio.call_sync(name, path, interface, method, params, None, Gio.DBusCallFlags.NONE, 10000, None)

    def screenshot(self, name):
        directory = pathlib.Path(os.environ.get("TESSERA_E2E_SHOT_DIR", str(self.base)))
        directory.mkdir(parents=True, exist_ok=True)
        target = directory / name
        target.write_bytes(self.x11.screenshot_png())
        return target

    def assert_alive(self):
        if self.app is None or self.app.poll() is not None:
            raise Failure(f"the application exited unexpectedly:\n{self.app_log.read_text()[-4000:]}")

    def check_logs(self):
        text = self.app_log.read_text()
        lines = [
            line
            for line in text.splitlines()
            if re.search(r"qrc:.*\.qml|file:///.*\.qml|QQml|TypeError|ReferenceError|Cannot assign|Unable to assign|is not a type|Cannot load", line)
        ]
        if lines:
            raise Failure("QML warnings in the application log:\n" + "\n".join(lines[:20]))

    # Accessibility

    def app_node(self):
        desktop = self.atspi.Registry.getDesktop(0)
        for index in range(len(desktop)):
            try:
                node = desktop[index]
                if node is not None and node.name == "Tessera":
                    return node
            except Exception:
                continue
        return None

    def nodes(self, root=None):
        result = []

        def collect(node, depth=0):
            if node is None or depth > 60:
                return
            result.append(node)
            try:
                count = node.childCount
            except Exception:
                return
            for index in range(min(count, 2000)):
                try:
                    child = node.getChildAtIndex(index)
                except Exception:
                    continue
                if child is not None:
                    collect(child, depth + 1)

        collect(root or self.app_node())
        return result

    def showing(self, node):
        try:
            return node.getState().contains(self.atspi.STATE_SHOWING)
        except Exception:
            return False

    def find(self, role=None, name=None, scope=None, substring=False, visible=True):
        for node in self.nodes(scope):
            try:
                if role and node.getRoleName() != role:
                    continue
                if name is not None:
                    text = node.name or ""
                    if not (name in text if substring else text == name):
                        continue
                if visible and not self.showing(node):
                    continue
                return node
            except Exception:
                continue
        return None

    def find_all(self, role=None, name=None, scope=None, visible=True):
        result = []
        for node in self.nodes(scope):
            try:
                if role and node.getRoleName() != role:
                    continue
                if name is not None and (node.name or "") != name:
                    continue
                if visible and not self.showing(node):
                    continue
                result.append(node)
            except Exception:
                continue
        return result

    def extents(self, node):
        try:
            area = node.queryComponent().getExtents(self.atspi.DESKTOP_COORDS)
            if area.width > 0 and area.height > 0:
                return area
        except Exception:
            pass
        return None

    def visible_frames(self):
        if self.app_node() is None:
            return []
        return [node for node in self.find_all(role="frame") if self.extents(node) is not None]

    def frame(self, width_min=None, width_max=None, visible=True):
        for node in self.find_all(role="frame", visible=visible):
            area = self.extents(node)
            if area is None:
                continue
            if width_min is not None and area.width < width_min:
                continue
            if width_max is not None and area.width > width_max:
                continue
            return node
        return None

    def is_quick(self, frame, depth=2):
        for index in range(frame.childCount):
            try:
                child = frame.getChildAtIndex(index)
                if child is None:
                    continue
                if child.get_accessible_id() == QUICK_ID or (depth > 1 and self.is_quick(child, depth - 1)):
                    return True
            except Exception:
                continue
        return False

    def main_frame(self):
        for frame in self.visible_frames():
            if not self.is_quick(frame):
                return frame
        return None

    def quick_frame(self):
        for frame in self.visible_frames():
            if self.is_quick(frame):
                return frame
        return None

    def main_visible(self):
        return self.main_frame() is not None

    def quick_visible(self):
        return self.quick_frame() is not None

    def click_tab_layout(self, name):
        frame = self.main_frame()
        frame_area = self.extents(frame) if frame is not None else None
        if frame_area is None or name not in TABS:
            raise Failure(f"no layout position for section tab {name!r}")
        print(f"clicking tab {name} from the frame layout")
        below = frame_area.height - 85 if name == "Settings" else 63 + 40 * TABS.index(name)
        self.x11.click(frame_area.x + 60, frame_area.y + below)
        time.sleep(0.15)

    def click_tab(self, name):
        tab = self.find("page tab", name)
        if tab is not None and self.extents(tab) is not None:
            self.click(tab)
            return
        frame = self.main_frame()
        if frame is not None:
            for label in self.find_all("label", name, scope=frame):
                area = self.extents(label)
                if area is not None and area.x < 250:
                    self.x11.click(area.x + area.width // 2, area.y + area.height // 2)
                    time.sleep(0.15)
                    return
        self.click_tab_layout(name)

    def click(self, node):
        if node is None:
            raise Failure("nothing to click")
        self.dismiss_messages(self.frame_of(node))
        area = self.extents(node)
        if area is not None:
            self.x11.click(area.x + area.width // 2, area.y + area.height // 2)
            time.sleep(0.15)
            return
        if node.getRoleName() == "page tab" and node.name in TABS:
            self.click_tab_layout(node.name)
            return
        try:
            action = node.queryAction()
            names = [action.getName(index) for index in range(action.nActions)]
            for index, name in enumerate(names):
                if name in ("Press", "Activate", "click", "Toggle"):
                    action.doAction(index)
                    time.sleep(0.15)
                    return
        except Exception:
            pass
        raise Failure(f"no action or screen area for {node.getRoleName()} {node.name!r}")

    def click_found(self, role, name, scope=None, substring=False):
        node = wait(f"{role} {name!r}", lambda: self.find(role, name, scope=scope, substring=substring), 10.0)
        self.click(node)

    def scroll_down(self, over):
        area = self.extents(over)
        self.x11.move(area.x + area.width // 2, area.y + area.height // 2)
        for _ in range(10):
            self.x11.button(5, True)
            self.x11.button(5, False)
        time.sleep(0.5)

    def set_text(self, node, text):
        if node is None:
            raise Failure("no text field")
        node.queryEditableText().setTextContents(text)
        time.sleep(0.25)

    def select_section(self, name):
        if name not in TOOLS:
            self.click_tab(name)
            return
        for _ in range(5):
            self.click_tab("Settings")
            if check(lambda: self.find("button", name, scope=self.main_frame())):
                break
            time.sleep(1.0)
        self.click_found("button", name, scope=self.main_frame())

    def wait_section(self, name, marker_role, marker_name=None, substring=False, any_of=None):
        def present():
            frame = self.main_frame()
            markers = any_of or [(marker_role, marker_name)]
            return any(self.find(role, text, scope=frame, substring=substring) is not None for role, text in markers)

        deadline = time.time() + 15.0 * SLOW
        attempts = 0
        while time.time() < deadline:
            if check(present):
                return
            self.select_section(name)
            attempts += 1
            settle = min(deadline, time.time() + 5.0)
            while time.time() < settle:
                if check(present):
                    return
                time.sleep(0.2)
        if check(present):
            return
        frame = self.main_frame()
        labels = [n.name for n in self.nodes(frame) if self.showing(n) and n.getRoleName() in ("label", "button") and n.name]
        raise Failure(f"the {name} section did not show after {attempts} clicks; visible: {labels[:40]}")

    # Tray

    def watcher_items(self):
        reply = self.call(
            "org.kde.StatusNotifierWatcher",
            "/StatusNotifierWatcher",
            "org.freedesktop.DBus.Properties",
            "Get",
            "(ss)",
            ("org.kde.StatusNotifierWatcher", "RegisteredStatusNotifierItems"),
        )
        return list(reply.unpack()[0])

    def sni(self):
        def ready():
            for item in reversed(self.watcher_items()):
                service = item.split("/")[0]
                try:
                    props = self.call(
                        service,
                        "/StatusNotifierItem",
                        "org.freedesktop.DBus.Properties",
                        "GetAll",
                        "(s)",
                        ("org.kde.StatusNotifierItem",),
                    ).unpack()[0]
                except Exception:
                    continue
                return service, props, str(props.get("Menu") or "/MenuBar")
            return None

        return wait("the StatusNotifierItem", ready, 10.0)

    def tray_menu(self):
        service, props, menu = self.sni()
        try:
            self.call(service, menu, "com.canonical.dbusmenu", "AboutToShow", "(i)", (0,))
        except Exception:
            pass
        reply = self.call(service, menu, "com.canonical.dbusmenu", "GetLayout", "(iias)", (0, -1, []))
        _, layout = reply.unpack()
        items = []

        def flatten(item):
            item_id, properties, children = item
            items.append((item_id, properties.get("label"), bool(properties.get("enabled", True)), bool(properties.get("visible", True))))
            for child in children:
                flatten(child)

        flatten(layout)
        return service, menu, items

    def tray_item(self, label):
        service, menu, items = self.tray_menu()
        for item_id, text, enabled, visible in items:
            if text == label and visible:
                return service, menu, item_id, enabled
        raise Failure(f"tray menu has no item {label!r}: {[(item[1], item[2]) for item in items]}")

    def tray_click(self, label):
        service, menu, item_id, enabled = self.tray_item(label)
        if not enabled:
            raise Failure(f"tray item {label!r} is disabled")
        self.call(
            service,
            menu,
            "com.canonical.dbusmenu",
            "Event",
            "(isvu)",
            (item_id, "clicked", GLib.Variant("s", ""), 0),
        )
        self.assert_alive()
        time.sleep(0.15)

    def tray_status(self):
        _, items = self.tray_menu_items()
        for _, text, _, _ in items:
            if text:
                return text
        return ""

    def tray_menu_items(self):
        service, menu, items = self.tray_menu()
        return service, items

    def tray_wait(self, describe, predicate, timeout=12.0):
        wait(describe, lambda: self.assert_alive() or predicate(), timeout)

    # X11 helpers for focus, keyboard shortcuts, and stacking

    def focus_main(self):
        area = self.extents(wait("the main window to focus", self.main_frame, 5.0))
        self.x11.focus(width_min=area.width, width_max=area.width)

    def send_combo(self, modifier_symbols, key_symbol):
        self.x11.combo(modifier_symbols, key_symbol)
        time.sleep(0.4)

    # Application actions

    def unlock_main(self):
        field = wait("the main unlock field", lambda: self.find("password text", "", scope=self.main_frame()), 10.0)
        self.set_text(field, MASTER)
        self.click_found("button", "Unlock", scope=self.main_frame())
        wait("the unlocked main window", lambda: self.find("button", "Lock") is not None, 15.0)
        self.assert_alive()

    def unlock_quick(self):
        frame = wait("the quick unlock window", lambda: self.quick_frame(), 10.0)
        field = wait("the quick unlock field", lambda: self.find("password text", "", scope=frame), 5.0)
        self.set_text(field, MASTER)
        self.click_found("label", "Unlock Tessera", scope=frame)
        wait("the unlocked vault", lambda: self.find("button", "Lock") is not None and self.find("button", "Unlock…") is None, 15.0)
        self.assert_alive()

    def assert_quick_hidden(self, context):
        if self.quick_visible():
            raise Failure(f"the quick window opened unexpectedly {context}")

    def editable_nodes(self, scope=None):
        return [n for n in self.nodes(scope or self.main_frame()) if self.showing(n) and n.getRoleName() in ("text", "password text")]

    def editor_fields(self, scope=None):
        scope = scope or self.main_frame()
        nodes = [n for n in self.editable_nodes(scope) if self.extents(n) is not None]
        if not self.is_quick(scope):
            nodes = [n for n in nodes if n.name != "Search"]
        return sorted(nodes, key=lambda n: self.extents(n).y)

    def editor_field(self, label, scope=None):
        scope = scope or self.main_frame()
        label_node = wait(f"the {label} label", lambda: self.find("label", label, scope=scope), 5.0)

        def beside():
            area = self.extents(label_node)
            candidates = [(node, self.extents(node)) for node in self.editor_fields(scope)]
            if area is None or not candidates or self.extents(label_node) != area or any(field is None for _, field in candidates):
                return None
            middle = area.y + area.height / 2
            return min(candidates, key=lambda candidate: abs(candidate[1].y + candidate[1].height / 2 - middle))[0]

        return wait(f"the editor field beside {label!r}", beside, 5.0)

    def frame_of(self, node):
        while node is not None and node.getRoleName() not in ("frame", "alert"):
            node = node.parent
        return node if node is not None and node.getRoleName() == "frame" else None

    def dismiss_messages(self, scope):
        if scope is None:
            return
        banners = [banner for banner in self.find_all("alert", scope=scope) if banner.name]
        for banner in banners:
            close = self.find("button", "Close", scope=banner)
            action = close.queryAction() if close is not None else None
            names = [action.getName(index) for index in range(action.nActions)] if action is not None else []
            if "Press" not in names:
                raise Failure(f"the message {banner.name!r} has no Close button")
            action.doAction(names.index("Press"))
        if banners:
            wait("the messages to close", lambda: not any(banner.name for banner in self.find_all("alert", scope=scope)), 8.0)

    def field_text(self, node):
        try:
            return node.queryText().getText(0, -1)
        except Exception:
            return ""

    def set_editor(self, title=None, username=None, password=None, website=None, notes=None, totp=None, scope=None):
        scope = scope or self.main_frame()
        self.dismiss_messages(scope)
        if title is None:
            wait("the edited entry values to load", lambda: (fields := self.editor_fields(scope)) and self.field_text(fields[0]) != "", 5.0)
        if title is not None:
            self.set_text(self.editor_fields(scope)[0], title)
        if username is not None:
            self.set_text(self.editor_field("Username", scope), username)
        if password is not None:
            self.set_text(self.editor_field("Password", scope), password)
        if website is not None:
            self.set_text(self.editor_field("Websites", scope), website)
        if notes is not None:
            self.set_text(self.editor_field("Notes", scope), notes)
        if totp is not None:
            self.set_text(self.editor_field("One-time code", scope), totp)

    def create_entry(self, title, username="", password="", website="", notes="", totp=""):
        frame = self.main_frame()
        self.click_found("button", "New entry", scope=frame)
        wait("the new entry form", lambda: self.find("label", "New entry", scope=frame) is not None, 8.0)
        self.assert_quick_hidden("when the new entry form opened")
        self.set_editor(title=title, username=username, password=password, website=website, notes=notes, totp=totp)
        self.click_found("button", "Save", scope=frame)
        wait("the entry to be saved", lambda: self.find("label", "Save", scope=frame) is None and self.find("label", title, scope=frame) is not None, 12.0)
        self.assert_alive()
        self.assert_quick_hidden("after saving a new entry")

    def select_entry(self, title):
        frame = self.main_frame()
        search = wait("the main search field", lambda: self.find("text", "Search", scope=frame), 5.0)
        self.set_text(search, title)
        wait("the entry row", lambda: self.find("label", title, scope=frame), 8.0)
        rows = [n for n in self.find_all("label", title, scope=frame) if (self.extents(n).x if self.extents(n) else 999) < 600]
        if not rows:
            raise Failure(f"no entry row for {title!r}")
        self.click(rows[0])
        wait("the entry details", lambda: self.find("button", "Edit", scope=frame) is not None, 8.0)
        self.set_text(search, "")

    def details_copy(self, row_label, scope=None):
        self.click_found("button", f"Copy {row_label}", scope=scope or self.main_frame())

    def clipboard(self):
        xclip = os.environ.get("TESSERA_XCLIP", "xclip")
        result = subprocess.run([xclip, "-selection", "clipboard", "-o"], env=self.env, capture_output=True, timeout=5)
        if result.returncode != 0:
            raise Failure(f"cannot read the clipboard: {result.stderr.decode(errors='replace')}")
        return result.stdout.decode()

    def labels(self, scope=None):
        return [n.name for n in self.nodes(scope or self.main_frame()) if self.showing(n) and n.getRoleName() == "label" and n.name]

    def click_dialog(self, name):
        node = wait(f"the {name} dialog button", lambda: self.find("button", name), 8.0)
        self.click(node)
        time.sleep(0.2)

    def dbus_show(self):
        self.call("dev.panzer.tessera.Desktop", "/Desktop", "dev.panzer.tessera.Desktop", "show")

    def dbus_open_file(self, path):
        self.call("dev.panzer.tessera.Desktop", "/Desktop", "dev.panzer.tessera.Desktop", "openFile", "(s)", (str(path),))


class X11:
    def __init__(self, display):
        libx11 = os.environ.get("TESSERA_LIBX11", "/run/current-system/sw/lib/libX11.so.6")
        libxtst = os.environ.get("TESSERA_LIBXTST", "/run/current-system/sw/lib/libXtst.so.6")
        self.x11 = ctypes.CDLL(libx11)
        self.xtst = ctypes.CDLL(libxtst)
        self.x11.XOpenDisplay.restype = ctypes.c_void_p
        self.x11.XOpenDisplay.argtypes = [ctypes.c_char_p]
        self.x11.XDefaultRootWindow.restype = ctypes.c_ulong
        self.x11.XDefaultRootWindow.argtypes = [ctypes.c_void_p]
        self.x11.XKeysymToKeycode.restype = ctypes.c_ubyte
        self.x11.XKeysymToKeycode.argtypes = [ctypes.c_void_p, ctypes.c_ulong]
        self.x11.XQueryTree.argtypes = [ctypes.c_void_p, ctypes.c_ulong, ctypes.c_void_p, ctypes.c_void_p, ctypes.c_void_p, ctypes.c_void_p]
        self.x11.XFetchName.argtypes = [ctypes.c_void_p, ctypes.c_ulong, ctypes.c_void_p]
        self.x11.XSetInputFocus.argtypes = [ctypes.c_void_p, ctypes.c_ulong, ctypes.c_int, ctypes.c_ulong]
        self.x11.XGetGeometry.argtypes = [
            ctypes.c_void_p,
            ctypes.c_ulong,
            ctypes.c_void_p,
            ctypes.c_void_p,
            ctypes.c_void_p,
            ctypes.c_void_p,
            ctypes.c_void_p,
            ctypes.c_void_p,
            ctypes.c_void_p,
        ]
        self.x11.XSync.argtypes = [ctypes.c_void_p, ctypes.c_int]
        self.x11.XInternAtom.restype = ctypes.c_ulong
        self.x11.XInternAtom.argtypes = [ctypes.c_void_p, ctypes.c_char_p, ctypes.c_int]
        self.x11.XGetWindowProperty.argtypes = [
            ctypes.c_void_p,
            ctypes.c_ulong,
            ctypes.c_ulong,
            ctypes.c_long,
            ctypes.c_long,
            ctypes.c_int,
            ctypes.c_ulong,
            ctypes.POINTER(ctypes.c_ulong),
            ctypes.POINTER(ctypes.c_int),
            ctypes.POINTER(ctypes.c_ulong),
            ctypes.POINTER(ctypes.c_ulong),
            ctypes.POINTER(ctypes.c_void_p),
        ]
        self.x11.XFree.argtypes = [ctypes.c_void_p]

        class XWindowAttributes(ctypes.Structure):
            _fields_ = [
                ("x", ctypes.c_int),
                ("y", ctypes.c_int),
                ("width", ctypes.c_int),
                ("height", ctypes.c_int),
                ("border_width", ctypes.c_int),
                ("depth", ctypes.c_int),
                ("visual", ctypes.c_void_p),
                ("root", ctypes.c_ulong),
                ("class_", ctypes.c_int),
                ("bit_gravity", ctypes.c_int),
                ("win_gravity", ctypes.c_int),
                ("backing_store", ctypes.c_int),
                ("backing_planes", ctypes.c_ulong),
                ("backing_pixel", ctypes.c_ulong),
                ("save_under", ctypes.c_int),
                ("colormap", ctypes.c_ulong),
                ("map_installed", ctypes.c_int),
                ("map_state", ctypes.c_int),
                ("all_event_masks", ctypes.c_long),
                ("your_event_mask", ctypes.c_long),
                ("do_not_propagate_mask", ctypes.c_long),
                ("override_redirect", ctypes.c_int),
                ("screen", ctypes.c_void_p),
            ]

        self.XWindowAttributes = XWindowAttributes
        self.x11.XGetWindowAttributes.argtypes = [ctypes.c_void_p, ctypes.c_ulong, ctypes.POINTER(XWindowAttributes)]
        self.xtst.XTestFakeKeyEvent.argtypes = [ctypes.c_void_p, ctypes.c_uint, ctypes.c_int, ctypes.c_ulong]
        self.xtst.XTestFakeKeyEvent.restype = ctypes.c_int
        self.xtst.XTestFakeMotionEvent.argtypes = [ctypes.c_void_p, ctypes.c_int, ctypes.c_int, ctypes.c_int, ctypes.c_ulong]
        self.xtst.XTestFakeMotionEvent.restype = ctypes.c_int
        self.xtst.XTestFakeButtonEvent.argtypes = [ctypes.c_void_p, ctypes.c_uint, ctypes.c_int, ctypes.c_ulong]
        self.xtst.XTestFakeButtonEvent.restype = ctypes.c_int
        self.dpy = self.x11.XOpenDisplay(display.encode())
        if not self.dpy:
            raise Failure(f"cannot open X display {display}")

    def click(self, x, y):
        self.xtst.XTestFakeMotionEvent(self.dpy, -1, x, y, 0)
        self.x11.XSync(self.dpy, 0)
        time.sleep(0.05)
        self.xtst.XTestFakeButtonEvent(self.dpy, 1, 1, 0)
        self.x11.XSync(self.dpy, 0)
        time.sleep(0.05)
        self.xtst.XTestFakeButtonEvent(self.dpy, 1, 0, 0)
        self.x11.XSync(self.dpy, 0)

    def move(self, x, y):
        self.xtst.XTestFakeMotionEvent(self.dpy, -1, x, y, 0)
        self.x11.XSync(self.dpy, 0)

    def button(self, button, pressed):
        self.xtst.XTestFakeButtonEvent(self.dpy, button, 1 if pressed else 0, 0)
        self.x11.XSync(self.dpy, 0)

    def key(self, symbol):
        keycode = self.x11.XKeysymToKeycode(self.dpy, symbol)
        self.xtst.XTestFakeKeyEvent(self.dpy, keycode, 1, 0)
        self.xtst.XTestFakeKeyEvent(self.dpy, keycode, 0, 0)
        self.x11.XSync(self.dpy, 0)

    def focus_none(self):
        root = self.x11.XDefaultRootWindow(self.dpy)
        self.x11.XSetInputFocus(self.dpy, ctypes.c_ulong(root), 1, 0)
        self.x11.XSync(self.dpy, 0)

    def click_elsewhere(self, x, y):
        self.move(x, y)
        time.sleep(0.05)
        self.button(1, True)
        time.sleep(0.05)
        self.focus_none()
        time.sleep(0.05)
        self.button(1, False)

    def focus(self, width_min=None, width_max=None):
        root = self.x11.XDefaultRootWindow(self.dpy)
        root_ret = ctypes.c_ulong()
        parent = ctypes.c_ulong()
        children = ctypes.POINTER(ctypes.c_ulong)()
        count = ctypes.c_uint()
        self.x11.XQueryTree(self.dpy, ctypes.c_ulong(root), ctypes.byref(root_ret), ctypes.byref(parent), ctypes.byref(children), ctypes.byref(count))
        for index in range(count.value):
            window = children[index]
            name = ctypes.c_char_p()
            self.x11.XFetchName(self.dpy, ctypes.c_ulong(window), ctypes.byref(name))
            title = name.value.decode() if name.value else ""
            if title != "Tessera":
                continue
            root_return = ctypes.c_ulong()
            x = ctypes.c_int()
            y = ctypes.c_int()
            width = ctypes.c_uint()
            height = ctypes.c_uint()
            border = ctypes.c_uint()
            depth = ctypes.c_uint()
            self.x11.XGetGeometry(
                self.dpy,
                ctypes.c_ulong(window),
                ctypes.byref(root_return),
                ctypes.byref(x),
                ctypes.byref(y),
                ctypes.byref(width),
                ctypes.byref(height),
                ctypes.byref(border),
                ctypes.byref(depth),
            )
            if width_min is not None and width.value < width_min:
                continue
            if width_max is not None and width.value > width_max:
                continue
            attributes = self.XWindowAttributes()
            self.x11.XGetWindowAttributes(self.dpy, ctypes.c_ulong(window), ctypes.byref(attributes))
            if attributes.map_state != 2:
                continue
            self.x11.XSetInputFocus(self.dpy, ctypes.c_ulong(window), 2, 0)
            self.x11.XSync(self.dpy, 0)
            return window
        raise Failure("no matching Tessera window to focus")

    def tessera_windows(self):
        root = self.x11.XDefaultRootWindow(self.dpy)
        root_ret = ctypes.c_ulong()
        parent = ctypes.c_ulong()
        children = ctypes.POINTER(ctypes.c_ulong)()
        count = ctypes.c_uint()
        self.x11.XQueryTree(self.dpy, ctypes.c_ulong(root), ctypes.byref(root_ret), ctypes.byref(parent), ctypes.byref(children), ctypes.byref(count))
        found = []
        for index in range(count.value):
            window = children[index]
            name = ctypes.c_char_p()
            self.x11.XFetchName(self.dpy, ctypes.c_ulong(window), ctypes.byref(name))
            if not name.value or name.value.decode() != "Tessera":
                continue
            attributes = self.XWindowAttributes()
            self.x11.XGetWindowAttributes(self.dpy, ctypes.c_ulong(window), ctypes.byref(attributes))
            if attributes.map_state == 2:
                found.append(window)
        return found

    def atom(self, name):
        return self.x11.XInternAtom(self.dpy, name.encode(), 0)

    def window_property(self, title, name):
        atom = self.atom(name)
        for window in self.tessera_windows():
            actual_type = ctypes.c_ulong()
            actual_format = ctypes.c_int()
            items = ctypes.c_ulong()
            remaining = ctypes.c_ulong()
            data = ctypes.c_void_p()
            status = self.x11.XGetWindowProperty(
                self.dpy,
                ctypes.c_ulong(window),
                ctypes.c_ulong(atom),
                0,
                64,
                0,
                ctypes.c_ulong(0),
                ctypes.byref(actual_type),
                ctypes.byref(actual_format),
                ctypes.byref(items),
                ctypes.byref(remaining),
                ctypes.byref(data),
            )
            if status == 0 and data.value:
                try:
                    if actual_format.value == 32:
                        values = (ctypes.c_long * items.value).from_address(data.value)
                        return [int(value) for value in values]
                    return list(ctypes.string_at(data.value, items.value))
                finally:
                    self.x11.XFree(data)
        return None

    def border_width(self):
        for window in self.tessera_windows():
            root_return = ctypes.c_ulong()
            x = ctypes.c_int()
            y = ctypes.c_int()
            width = ctypes.c_uint()
            height = ctypes.c_uint()
            border = ctypes.c_uint()
            depth = ctypes.c_uint()
            self.x11.XGetGeometry(
                self.dpy,
                ctypes.c_ulong(window),
                ctypes.byref(root_return),
                ctypes.byref(x),
                ctypes.byref(y),
                ctypes.byref(width),
                ctypes.byref(height),
                ctypes.byref(border),
                ctypes.byref(depth),
            )
            return int(border.value)
        return None

    def screenshot_png(self, width=1280, height=800):
        import struct
        import zlib

        class XImage(ctypes.Structure):
            _fields_ = [
                ("width", ctypes.c_int),
                ("height", ctypes.c_int),
                ("xoffset", ctypes.c_int),
                ("format", ctypes.c_int),
                ("data", ctypes.c_void_p),
                ("byte_order", ctypes.c_int),
                ("bitmap_unit", ctypes.c_int),
                ("bitmap_bit_order", ctypes.c_int),
                ("bitmap_pad", ctypes.c_int),
                ("depth", ctypes.c_int),
                ("bytes_per_line", ctypes.c_int),
                ("bits_per_pixel", ctypes.c_int),
                ("red_mask", ctypes.c_ulong),
                ("green_mask", ctypes.c_ulong),
                ("blue_mask", ctypes.c_ulong),
                ("obdata", ctypes.c_void_p),
                ("funcs", ctypes.c_void_p * 6),
            ]

        self.x11.XGetImage.restype = ctypes.POINTER(XImage)
        self.x11.XGetImage.argtypes = [ctypes.c_void_p, ctypes.c_ulong, ctypes.c_int, ctypes.c_int, ctypes.c_uint, ctypes.c_uint, ctypes.c_ulong, ctypes.c_int]
        self.x11.XDestroyImage.argtypes = [ctypes.POINTER(XImage)]
        root = self.x11.XDefaultRootWindow(self.dpy)
        image = self.x11.XGetImage(self.dpy, root, 0, 0, width, height, ctypes.c_ulong(-1).value, 2)
        if not image:
            raise Failure("cannot grab the X root window")
        info = image.contents
        raw = ctypes.string_at(info.data, info.bytes_per_line * height)
        self.x11.XDestroyImage(image)
        rows = bytearray()
        for y in range(height):
            line = raw[y * info.bytes_per_line : y * info.bytes_per_line + width * 4]
            rgb = bytearray(width * 3)
            rgb[0::3] = line[2::4]
            rgb[1::3] = line[1::4]
            rgb[2::3] = line[0::4]
            rows.append(0)
            rows.extend(rgb)

        def chunk(kind, data):
            return struct.pack(">I", len(data)) + kind + data + struct.pack(">I", zlib.crc32(kind + data) & 0xFFFFFFFF)

        header = struct.pack(">IIBBBBB", width, height, 8, 2, 0, 0, 0)
        return b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", header) + chunk(b"IDAT", zlib.compress(bytes(rows), 6)) + chunk(b"IEND", b"")

    def combo(self, modifier_symbols, key_symbol):
        keycode = self.x11.XKeysymToKeycode(self.dpy, key_symbol)
        modifiers = [self.x11.XKeysymToKeycode(self.dpy, symbol) for symbol in modifier_symbols]
        for modifier in modifiers:
            self.xtst.XTestFakeKeyEvent(self.dpy, modifier, 1, 0)
        self.x11.XSync(self.dpy, 0)
        time.sleep(0.05)
        self.xtst.XTestFakeKeyEvent(self.dpy, keycode, 1, 0)
        self.xtst.XTestFakeKeyEvent(self.dpy, keycode, 0, 0)
        self.x11.XSync(self.dpy, 0)
        time.sleep(0.05)
        for modifier in reversed(modifiers):
            self.xtst.XTestFakeKeyEvent(self.dpy, modifier, 0, 0)
        self.x11.XSync(self.dpy, 0)


MASTER = "correct horse battery"
QUICK_ID = "quickWindow"
CONTROL_L = 0xFFE3
SHIFT_L = 0xFFE1
SUPER_L = 0xFFEB


def run(binary, daemon, fixture):
    app = Desktop(binary, daemon, fixture)
    try:
        app.start_services()
        app.start_app()
        print("started the real binary and loaded the main window")

        app.unlock_main()
        app.wait_section("Passwords", "label", "No passwords yet")
        print("the main unlock form unlocks the vault")

        sections = [
            ("Passwords", "label", "No passwords yet", None),
            ("Journal", "label", "Nothing here yet", None),
            ("Devices", "button", "Add a device", None),
            ("Password check", None, None, [("label", "No passwords to check yet"), ("label", "All your passwords look good"), ("label", "Reused passwords"), ("label", "Weak passwords")]),
            ("Import and export", "button", "Import from a file…", None),
            ("Trash", "label", "The trash is empty", None),
            ("Settings", "label", "General", None),
        ]
        for tab, role, marker, any_of in sections:
            app.wait_section(tab, role, marker, any_of=any_of)
            app.assert_alive()
        print("every sidebar section opens")

        app.select_section("Passwords")
        app.click_found("button", "Hide", scope=app.main_frame())
        wait("the next steps to leave", lambda: app.find("label", "Next steps", scope=app.main_frame()) is None, 5.0)
        uri_one = "otpauth://totp/GitHub:octocat?secret=JBSWY3DPEHPK3PXP&issuer=GitHub"
        uri_two = "otpauth://totp/GitLab:other%40example.com?secret=KRSXG5CTMVRXEZLU&issuer=GitLab"
        app.create_entry("GitHub", username="octocat", password="S3cret!@#", website="github.com", notes="notes v1", totp=uri_one)
        frame = app.main_frame()
        wait("the entry details with a one-time code", lambda: app.find("label", "One-time code", scope=frame) is not None, 8.0)
        wait("the save outcome message to clear", lambda: not any("Saved to Tessera" in label for label in app.labels(frame)), 10.0)
        if "The entry no longer exists" in app.labels(frame):
            raise Failure("opening a new entry shows 'The entry no longer exists'")
        app.assert_quick_hidden("after saving a new entry")

        app.details_copy("Username")
        wait("the copied username", lambda: "Username copied" in " ".join(app.labels(frame)), 8.0)
        compare_clipboard = app.clipboard()
        if compare_clipboard != "octocat":
            raise Failure(f"copying the username put {compare_clipboard!r} on the clipboard")
        app.assert_quick_hidden("after copying from the main window")

        app.click_found("button", "Edit", scope=frame)
        wait("the edit form", lambda: app.find("label", "Edit login", scope=frame) is not None, 8.0)
        app.set_editor(password="newpass2", notes="notes v2")
        app.click_found("button", "Save", scope=frame)
        wait("the edited notes", lambda: app.find("label", "notes v2", scope=frame) is not None, 10.0)
        app.assert_quick_hidden("after saving an edit in the main window")

        app.click_found("button", "History", scope=frame)
        app.click(wait("a history version", lambda: app.find("label", "Different from now", scope=frame, substring=True), 10.0))
        app.scroll_down(wait("the opened version", lambda: app.find("label", "notes v1", scope=frame), 10.0))
        app.click_found("button", "Restore this version", scope=frame)
        app.click_dialog("Restore")
        wait("the restored notes", lambda: app.find("label", "notes v1", scope=frame) is not None, 10.0)
        app.assert_quick_hidden("after restoring a history version")
        app.click_found("button", "Show Password", scope=frame)
        wait("the restored password", lambda: app.find("label", "S3cret!@#", scope=frame) is not None, 5.0)
        print("entries create, edit, show passwords and History restore work in the real main window")

        app.click_found("button", "Edit", scope=frame)
        wait("the edit form for the code", lambda: app.find("label", "Edit login", scope=frame) is not None, 8.0)
        app.set_editor(totp=uri_two)
        app.click_found("button", "Save", scope=frame)
        wait(
            "the replace-code question",
            lambda: any("Replace the code for other@example.com at GitHub?" in text for text in app.labels())
            and any("The saved code is for octocat." in text for text in app.labels())
            and app.find("button", "Replace") is not None
            and app.find("button", "Keep the old one") is not None,
            8.0,
        )
        question = app.find("dialog", "Replace the code for other@example.com at GitHub?", scope=frame)
        if question is None or app.find("button", "OK", scope=question) is not None or app.find("button", "Cancel", scope=question) is not None:
            raise Failure("the replace-code confirmation still uses the generic OK/Cancel buttons")
        title_node = wait("the replace-code title", lambda: app.find("label", "Replace the code for other@example.com at GitHub?"), 5.0)
        title_area = app.extents(title_node)
        frame_area = app.extents(frame)
        if title_area is None or frame_area is None or abs((title_area.x + title_area.width / 2) - (frame_area.x + frame_area.width / 2)) > 2:
            raise Failure(f"the replace-code confirmation is not centered over the window: title={title_area} frame={frame_area}")
        app.click_dialog("Keep the old one")
        if app.find("label", "Edit login", scope=frame) is None:
            raise Failure("cancelling the replace-code question closed the editor")
        app.click_found("button", "Save", scope=frame)
        wait(
            "the replace-code question again",
            lambda: any("Replace the code for other@example.com at GitHub?" in text for text in app.labels()) and app.find("button", "Replace") is not None,
            8.0,
        )
        app.click_dialog("Replace")
        wait("the saved new code", lambda: app.find("label", "One-time code", scope=frame) is not None, 10.0)
        app.assert_quick_hidden("after replacing a saved code")
        print("replacing a saved TOTP asks first with both account names")

        app.click_found("button", "Edit", scope=frame)
        wait("the editor before moving to the trash", lambda: app.find("label", "Edit login", scope=frame) is not None, 8.0)
        app.click_found("button", "Move to trash", scope=frame)
        wait("the entry to leave the list", lambda: app.find("label", "GitHub", scope=frame) is None, 10.0)
        app.assert_quick_hidden("after moving an entry to the trash")
        app.select_section("Trash")
        wait("the entry in the trash", lambda: app.find("label", "GitHub", scope=app.main_frame()) is not None, 10.0)
        app.click_found("button", "Restore", scope=app.main_frame())
        wait("the empty trash after restore", lambda: app.find("label", "GitHub", scope=app.main_frame()) is None, 10.0)
        app.assert_quick_hidden("after restoring from the trash")
        app.select_section("Passwords")
        wait("the restored entry in the list", lambda: app.find("label", "GitHub", scope=app.main_frame()) is not None, 10.0)
        print("trash, restore and the trash list refresh work")

        app.create_entry("GitLab", username="developer", password="oldlab", website="gitlab.com", notes="lab notes")
        app.select_entry("GitHub")
        frame = app.main_frame()
        app.click_found("button", "Edit", scope=frame)
        wait("the main editor", lambda: app.find("label", "Edit login", scope=frame) is not None, 8.0)
        app.set_editor(notes="main edited")
        app.dbus_show()
        wait("the quick window beside the main editor", app.quick_visible, 8.0)
        qframe = app.quick_frame()
        search = wait("the quick search field", lambda: next(iter(app.editable_nodes(qframe)), None), 5.0)
        app.set_text(search, "GitLab")
        wait("the quick result for the other entry", lambda: app.find("label", "GitLab", scope=qframe) is not None, 8.0)
        app.click(app.find("label", "GitLab", scope=qframe))
        wait("the quick details of the other entry", lambda: app.find("button", "Edit", scope=qframe) is not None, 8.0)
        app.click_found("button", "Edit", scope=qframe)
        wait("the quick editor", lambda: app.find("label", "Edit login", scope=qframe) is not None, 8.0)
        app.set_editor(notes="quick edited", scope=qframe)
        app.click_found("button", "Save", scope=qframe)
        wait("the quick editor to finish", lambda: app.find("label", "Edit login", scope=qframe) is None, 10.0)
        if app.find("label", "Edit login", scope=frame) is None:
            raise Failure("saving in the quick window closed the main editor")
        app.dbus_show()
        wait("the quick window to hide after saving", lambda: not app.quick_visible(), 8.0)
        app.click_found("button", "Save", scope=frame)
        wait("the main editor to finish", lambda: app.find("label", "main edited", scope=frame) is not None, 10.0)
        app.assert_quick_hidden("after saving the main editor beside the quick editor")
        app.select_entry("GitLab")
        wait("the quick window edit in the other entry", lambda: app.find("label", "quick edited", scope=frame) is not None, 10.0)
        app.select_entry("GitHub")
        wait("the main window edit in the first entry", lambda: app.find("label", "main edited", scope=frame) is not None, 10.0)
        print("both windows keep their own editor and save the right entry")

        app.select_entry("GitLab")
        wait("the other entry in the main window", lambda: app.find("label", "quick edited", scope=frame) is not None, 10.0)
        app.click_found("button", "Edit", scope=frame)
        wait("the editor before renaming", lambda: app.find("label", "Edit login", scope=frame) is not None, 8.0)
        app.set_editor(title="GitLab Team")
        trigger = wait("the new group trigger", lambda: app.find("button", "New group", scope=frame), 5.0)
        trigger_area = app.extents(trigger)
        app.click(trigger)
        trigger_y = trigger_area.y + trigger_area.height / 2

        def nearest(nodes):
            return min(nodes, key=lambda n: abs((app.extents(n).y + app.extents(n).height / 2) - trigger_y))

        new_group = wait("the new group field", lambda: nearest([n for n in app.editable_nodes(frame) if app.extents(n) is not None]), 5.0)
        app.set_text(new_group, "Work")
        add_button = wait("the new group Add button", lambda: nearest([b for b in app.find_all("button", "Add", scope=frame) if app.extents(b) is not None]), 5.0)
        app.click(add_button)
        wait("the new group chip", lambda: app.find("label", "Work · new", scope=frame) is not None, 5.0)
        app.click_found("button", "Save", scope=frame)
        wait("the renamed entry with its group", lambda: app.find("label", "GitLab Team", scope=frame) is not None and any("Work" in text for text in app.labels(frame)), 10.0)
        app.click_found("button", "History", scope=frame)
        wait("the history of the renamed entry", lambda: app.find("label", "Different from now", scope=frame, substring=True) is not None and any("GitLab" in label for label in app.labels(frame)), 8.0)
        app.click_found("button", "Back", scope=frame)
        wait("the renamed entry still shows", lambda: app.find("label", "GitLab Team", scope=frame) is not None, 8.0)
        print("an entry can be renamed and moved to a new group")
        app.dbus_show()
        wait("the quick window for the quick checks", app.quick_visible, 8.0)
        qframe = app.quick_frame()
        search = wait("the quick search field", lambda: next(iter(app.editable_nodes(qframe)), None), 5.0)
        app.set_text(search, "GitHub")
        wait("the quick search result", lambda: app.find("label", "GitHub", scope=qframe) is not None, 8.0)
        app.click(app.find("label", "GitHub", scope=qframe))
        wait("the quick entry details", lambda: app.find("label", "One-time code", scope=qframe) is not None, 8.0)
        app.details_copy("Username", scope=qframe)
        wait("the quick username copy", lambda: "Username copied" in " ".join(app.labels(qframe)), 8.0)
        if app.clipboard() != "octocat":
            raise Failure("the quick window copied the wrong username")
        app.details_copy("Password", scope=qframe)
        wait("the quick password copy", lambda: "Password copied" in " ".join(app.labels(qframe)), 8.0)
        if app.clipboard() != "S3cret!@#":
            raise Failure("the quick window copied the wrong password")
        code_labels = [text for text in app.labels(qframe) if len(text) == 7 and text[3] == " " and text.replace(" ", "").isdigit()]
        if not code_labels:
            raise Failure(f"no one-time code is shown in the quick details: {app.labels(qframe)}")
        shown_code = code_labels[0].replace(" ", "")
        copy_code = wait("the quick code copy button", lambda: app.find("button", "Copy One-time code", scope=qframe), 8.0)
        app.dismiss_messages(qframe)
        area = app.extents(copy_code)
        time.sleep(30 - time.time() % 30 + 0.05)
        app.x11.click(area.x + area.width // 2, area.y + area.height // 2)
        wait("the quick code copy", lambda: "Code copied" in " ".join(app.labels(qframe)), 8.0)
        copied_code = app.clipboard()
        if copied_code not in {totp_code("KRSXG5CTMVRXEZLU"), totp_code("KRSXG5CTMVRXEZLU", period=30)}:
            raise Failure(f"the quick window copied {copied_code!r} instead of the one-time code {shown_code!r}")
        app.click_found("button", "Open in window", scope=qframe)
        wait("the quick window to close from Open in window", lambda: not app.quick_visible(), 8.0)
        wait("the main window to show the chosen entry", lambda: app.find("label", "main edited", scope=app.main_frame()) is not None, 10.0)
        print("the quick window searches, opens entry details, copies username, password and code, and opens the entry in the main window")

        app.select_section("Settings")
        wait("the settings section", lambda: app.find("label", "General", scope=app.main_frame()) is not None, 10.0)

        def autostart_switch():
            boxes = [node for node in app.find_all(role="check box") if app.extents(node) is not None]
            if not boxes:
                raise Failure("no start-at-login switch")
            return min(boxes, key=lambda node: app.extents(node).y)

        autostart = app.home / ".config" / "autostart" / "dev.panzer.tessera.Desktop.desktop"
        app.click(autostart_switch())
        wait("the autostart entry", autostart.exists, 8.0)
        time.sleep(0.3)
        app.click(autostart_switch())
        wait("the autostart entry to go away", lambda: not autostart.exists(), 8.0)
        time.sleep(0.2)
        app.click(autostart_switch())
        wait("the autostart entry to come back", autostart.exists, 8.0)
        print("settings changes are saved")

        app.select_section("Import and export")
        app.dbus_open_file(app.fixture)
        wait("the file-open import path", lambda: app.main_visible() and app.find("page tab", "Settings") is not None, 10.0)
        wait("the import password field", lambda: app.find("password text", "", scope=app.main_frame()), 10.0)
        if app.quick_visible():
            raise Failure("the D-Bus file-open path left the quick window open over the main window")
        field = app.find("password text", "", scope=app.main_frame())
        app.set_text(field, MASTER)
        app.click_found("button", "Preview", scope=app.main_frame())
        wait("the import preview", lambda: app.find("label", "Check what will be imported") is not None, 12.0)
        app.click_found("button", "Continue", scope=app.main_frame())
        wait("the placement step", lambda: app.find("button", "Import") is not None, 8.0)
        app.click_found("button", "Import", scope=app.main_frame())
        wait("the import summary", lambda: app.find("label", "imported", substring=True) is not None, 15.0)
        app.click_found("button", "Done", scope=app.main_frame())
        app.assert_quick_hidden("after finishing the import")
        app.select_section("Passwords")
        wait("the imported entries", lambda: app.find("label", "Backup login", substring=True) is not None, 12.0)
        print("a fixture file imports through the D-Bus file-open path")

        # D-Bus show path and left-click activation both open and hide the quick window.
        if app.quick_visible():
            app.dbus_show()
            wait("the quick window to hide", lambda: not app.quick_visible(), 8.0)
        app.dbus_show()
        wait("the quick window from the D-Bus show path", app.quick_visible, 8.0)
        app.dbus_show()
        wait("the quick window to hide again", lambda: not app.quick_visible(), 8.0)
        service, _, _ = app.sni()
        app.call(service, "/StatusNotifierItem", "org.kde.StatusNotifierItem", "Activate", "(ii)", (0, 0))
        wait("the quick window from a tray left click", app.quick_visible, 8.0)
        app.call(service, "/StatusNotifierItem", "org.kde.StatusNotifierItem", "Activate", "(ii)", (0, 0))
        wait("the quick window to hide after a second click", lambda: not app.quick_visible(), 8.0)
        print("the D-Bus show path and a tray left click toggle the quick window")

        # The global shortcut opens the quick window (X11 bind under Xvfb).
        app.focus_main()
        app.send_combo([SUPER_L, SHIFT_L], ord("p"))
        wait("the quick window from the shortcut", app.quick_visible, 8.0)
        app.dbus_show()
        wait("the quick window to hide after the shortcut", lambda: not app.quick_visible(), 8.0)
        print("the global shortcut opens the quick window")

        # The quick window is a small frameless panel: moving the pointer off it must not
        # hide it, only activating another app does.
        if app.main_visible():
            app.focus_main()
            app.send_combo([CONTROL_L], ord("w"))
            wait("the main window to close for the pointer checks", lambda: not app.main_visible(), 8.0)
        app.dbus_show()
        wait("the quick window for the pointer checks", app.quick_visible, 8.0)
        time.sleep(0.3)
        qframe = app.quick_frame()
        area = app.extents(qframe)
        if area is None:
            raise Failure("the quick window has no screen area")
        if app.x11.border_width() != 0:
            raise Failure("the quick window has an X11 border")
        hints = app.x11.window_property("Tessera", "_MOTIF_WM_HINTS")
        if hints is None or len(hints) < 3 or (hints[0] & 2 and hints[2] != 0):
            raise Failure(f"the quick window asks the window manager for decorations: {hints}")
        kinds = app.x11.window_property("Tessera", "_NET_WM_WINDOW_TYPE") or []
        if app.x11.atom("_NET_WM_WINDOW_TYPE_DIALOG") in kinds:
            raise Failure("the quick window is a dialog window the window manager frames")
        print("the quick window is frameless and has no border")
        search = wait("the quick search field for the pointer checks", lambda: next(iter(app.editable_nodes(qframe)), None), 5.0)
        search_area = app.extents(search)
        if search_area is None:
            raise Failure("the quick search field has no screen area")
        app.x11.move(search_area.x + search_area.width // 2, search_area.y + search_area.height // 2)
        time.sleep(0.15)
        app.x11.move(5, 5)
        time.sleep(0.5)
        if not app.quick_visible():
            raise Failure("the quick window closed when the pointer left its panel")
        app.x11.focus_none()
        wait("the quick window to close when another app is activated", lambda: not app.quick_visible(), 8.0)
        print("the quick window stays when the pointer leaves the panel, and closes when another app is activated")

        app.dbus_show()
        wait("the quick window before the escape check", app.quick_visible, 8.0)
        time.sleep(0.3)
        qframe = app.quick_frame()
        area = app.extents(qframe)
        search = wait("the quick search field before Escape", lambda: next(iter(app.editable_nodes(qframe)), None), 5.0)
        try:
            search.queryComponent().grabFocus()
        except Exception:
            pass
        app.set_text(search, "")
        time.sleep(0.2)
        app.x11.focus(width_min=area.width, width_max=area.width)
        time.sleep(0.4)
        app.x11.key(0xFF1B)
        wait("the quick window to close on Escape", lambda: not app.quick_visible(), 8.0)
        print("Escape closes the quick window")

        app.tray_click("Open Tessera")
        wait("the main window back after the quick window checks", app.main_visible, 10.0)

        # Hide the main window, then every tray item must still work.
        app.focus_main()
        app.send_combo([CONTROL_L], ord("w"))
        wait("the main window to close", lambda: not app.main_visible(), 8.0)
        app.tray_click("Open Tessera")
        wait("the main window from the tray", lambda: app.main_visible() and app.find("label", "Backup login", substring=True) is not None, 10.0)

        app.tray_click("Generate password")
        wait("the quick generator from the tray", lambda: app.quick_visible() and app.find("button", "Generate") is not None, 10.0)
        app.dbus_show()
        wait("the quick window to hide after Generate", lambda: not app.quick_visible(), 8.0)
        print("tray Open and Generate work from a closed window")

        app.tray_click("Devices…")
        wait("the devices section from the tray", lambda: app.main_visible() and app.find("button", "Add a device") is not None, 10.0)
        app.assert_quick_hidden("after the tray Devices item")
        app.click_found("button", "Add a device", scope=app.main_frame())
        wait("the add-device dialog", lambda: app.find("label", "Add a device", scope=app.main_frame()) is not None and app.find("button", "Cancel", scope=app.main_frame()) is not None, 8.0)
        app.click_found("button", "Cancel", scope=app.main_frame())
        wait("the add-device dialog to close", lambda: app.find("label", "Let other devices connect", scope=app.main_frame()) is None, 8.0)
        app.tray_click("Settings…")
        wait("the settings section from the tray", lambda: app.main_visible() and app.find("label", "General") is not None, 10.0)
        app.assert_quick_hidden("after the tray Settings item")
        print("tray Devices and Settings open their sections")

        before_sync = app.tray_status()
        app.tray_click("Sync now")
        time.sleep(1.5)
        app.assert_alive()
        app.assert_quick_hidden("after the tray Sync now item")
        print(f"tray Sync now ran ({before_sync!r} -> {app.tray_status()!r})")

        app.tray_click("Lock")
        wait("the tray lock state", lambda: app.tray_status() == "Tessera is locked" and app.find("label", "Unlock Tessera") is not None, 10.0)
        app.tray_click("Unlock…")
        wait("the quick unlock window from the tray", app.quick_visible, 10.0)
        app.unlock_quick()
        wait("the unlocked tray state", lambda: app.tray_status() != "Tessera is locked", 10.0)
        if app.quick_visible():
            app.dbus_show()
            wait("the quick window to hide after unlocking", lambda: not app.quick_visible(), 8.0)
        print("tray Lock and Unlock work")

        # Single-instance hand-over: a second launch asks the first one to show its main
        # window, and a second launch with --quick asks it for the quick window.
        if app.main_visible():
            app.focus_main()
            app.send_combo([CONTROL_L], ord("w"))
            wait("the main window to close before the hand-over", lambda: not app.main_visible(), 8.0)
        second = subprocess.run([str(app.binary)], env=app.env, timeout=15)
        if second.returncode != 0:
            raise Failure(f"the second instance exited with {second.returncode}")
        wait("the main window from the single-instance hand-over", app.main_visible, 8.0)
        app.assert_quick_hidden("after the single-instance hand-over")
        second = subprocess.run([str(app.binary), "--quick"], env=app.env, timeout=15)
        if second.returncode != 0:
            raise Failure(f"the second --quick instance exited with {second.returncode}")
        wait("the quick window from the --quick hand-over", app.quick_visible, 8.0)
        app.dbus_show()
        wait("the quick window to hide after the hand-over", lambda: not app.quick_visible(), 8.0)
        app.assert_alive()
        print("single-instance hand-over works")

        app.tray_click("Quit Tessera")
        wait("the application to quit", lambda: app.app.poll() is not None, 10.0)
        code = app.app.returncode
        if code != 0:
            raise Failure(f"Quit Tessera exited with {code}:\n{app.app_log.read_text()[-4000:]}")
        app.check_logs()
        print("tray Quit exits cleanly and the log has no QML warnings")

        autostart = app.home / ".config" / "autostart" / "dev.panzer.tessera.Desktop.desktop"
        if autostart.exists():
            autostart.unlink()
        app.start_app()
        wait("the autostart entry after the restart", autostart.exists, 10.0)
        app.unlock_main()
        wait("the saved entries after the restart", lambda: app.find("label", "GitHub", scope=app.main_frame()) is not None and app.find("label", "Backup login", scope=app.main_frame()) is not None, 12.0)
        app.assert_quick_hidden("after the restart")
        app.select_entry("GitHub")
        wait("the saved code after the restart", lambda: app.find("label", "One-time code", scope=app.main_frame()) is not None, 8.0)
        print("the app restarts with the same vault, entries and settings")
        app.tray_click("Quit Tessera")
        wait("the restarted application to quit", lambda: app.app.poll() is not None, 10.0)
        if app.app.returncode != 0:
            raise Failure(f"Quit Tessera after the restart exited with {app.app.returncode}:\n{app.app_log.read_text()[-4000:]}")
        app.check_logs()

        settings = app.home / ".config" / "tessera-desktop" / "settings.ini"
        text = settings.read_text() if settings.exists() else "[general]\n"
        if re.search(r"(?m)^language=", text):
            text = re.sub(r"(?m)^language=.*$", "language=ru", text)
        elif "[general]" in text:
            text = text.replace("[general]", "[general]\nlanguage=ru", 1)
        else:
            text = "[general]\nlanguage=ru\n" + text
        settings.write_text(text)
        app.start_app()
        frame = wait("the main frame for the language check", lambda: app.main_frame(), 15.0)
        field = wait("the unlock field for the language check", lambda: app.find("password text", "", scope=frame), 10.0)
        app.set_text(field, MASTER)
        app.click_found("button", "Разблокировать", scope=frame)
        wait("the Russian interface", lambda: app.find("label", "Пароли") is not None and app.find("password text", "", scope=frame) is None, 12.0)
        app.assert_alive()
        app.check_logs()
        app.stop_app()
        print("the language setting applies the embedded Russian interface")
        return app
    except Exception:
        if app.app_log.exists():
            print("--- application log ---", file=sys.stderr)
            print(app.app_log.read_text()[-4000:], file=sys.stderr)
        raise
    finally:
        app.close()


if __name__ == "__main__":
    if len(sys.argv) != 4:
        raise SystemExit("usage: e2e.py <tessera-desktop> <tesserad> <fixture>")
    run(sys.argv[1], sys.argv[2], sys.argv[3])
