import json
import math
import os
import secrets
import string
import sys
import threading
import time
from pathlib import Path

from PyQt6.QtCore import QEvent, QMimeData, QObject, QTimer, QUrl, pyqtClassInfo, pyqtSignal, pyqtSlot
from PyQt6.QtDBus import QDBusConnection, QDBusInterface
from PyQt6.QtGui import QDesktopServices, QRegion
from PyQt6.QtQml import QQmlApplicationEngine
from PyQt6.QtWidgets import QApplication

from icons import IconStore, site
from qr_import import read_totp_uri
from tessera import TesseraClient, UnlockRequired, normalize_totp, totp_configuration
from typer import RemoteTyper


OVERLAY_IDLE_TIMEOUT = 24 * 60 * 60
SMS_POLL_MILLIS = 3000
UPDATE_CHECK_MILLIS = 30000
TOTP_MARGIN = 4
SERVICE_FILE = Path("dbus-1/services/dev.panzer.tessera.Overlay.service")
OWN_SHARE = Path(__file__).resolve().parents[1]
OWN_COMMAND = str(OWN_SHARE.parent / "bin" / "tessera-overlay")


def installed_command():
    for directory in os.environ.get("XDG_DATA_DIRS", "/usr/local/share:/usr/share").split(":"):
        if Path(directory).resolve() == OWN_SHARE:
            continue
        try:
            text = (Path(directory) / SERVICE_FILE).read_text()
        except OSError:
            continue
        for line in text.splitlines():
            key, _, value = line.partition("=")
            if key.strip() == "Exec":
                return value.strip()
        return None
    return None


class RecentStore:
    def __init__(self):
        state = Path(os.environ.get("XDG_STATE_HOME", Path.home() / ".local" / "state"))
        self.path = state / "tessera-overlay" / "recents.json"
        self.values = {}
        try:
            loaded = json.loads(self.path.read_text(encoding="utf-8"))
            if isinstance(loaded, dict):
                self.values = {
                    key: float(value) for key, value in loaded.items()
                    if isinstance(key, str) and isinstance(value, (int, float))
                }
        except (OSError, ValueError, TypeError):
            pass

    def touch(self, entry_path):
        self.values[entry_path] = time.time()
        self.values = dict(sorted(self.values.items(), key=lambda item: item[1], reverse=True)[:100])
        try:
            self.path.parent.mkdir(parents=True, exist_ok=True, mode=0o700)
            temporary = self.path.with_suffix(".tmp")
            temporary.write_text(json.dumps(self.values, ensure_ascii=False), encoding="utf-8")
            os.chmod(temporary, 0o600)
            temporary.replace(self.path)
        except OSError as exc:
            print(f"Cannot save recent entries: {exc}", file=sys.stderr)

    def annotate(self, entries):
        for entry in entries:
            entry["recent"] = self.values.get(entry["path"], 0.0)
        return entries


@pyqtClassInfo("D-Bus Interface", "dev.panzer.tessera.Overlay")
class Overlay(QObject):
    entriesLoaded = pyqtSignal(int, list)
    valueFetched = pyqtSignal(int, str, str, str, str, float)
    valueFailed = pyqtSignal(int, str)
    editLoaded = pyqtSignal(int, str, dict)
    editorTotpCaptured = pyqtSignal(int, str, str)
    detailsLoaded = pyqtSignal(int, str, list, list, str, bool, float)
    detailsFailed = pyqtSignal(int, str, str)
    entrySaved = pyqtSignal(int, str)
    mutationFinished = pyqtSignal(int, str)
    mutationFailed = pyqtSignal(int, str)
    sessionLockFinished = pyqtSignal(int)
    passwordGenerated = pyqtSignal(str)
    controlChanged = pyqtSignal(bool)
    unlockRequired = pyqtSignal()
    progress = pyqtSignal(str)
    failed = pyqtSignal(str)
    iconReady = pyqtSignal(str, str)
    codesLoaded = pyqtSignal(int, list)
    generatedLoaded = pyqtSignal(int, list)
    freshPasswordReady = pyqtSignal(int, str)
    generatedKept = pyqtSignal(int, str, str)

    def __init__(self, root):
        super().__init__()
        self.root = root
        self.client = TesseraClient()
        self.typer = RemoteTyper()
        self.recents = RecentStore()
        self.icons = IconStore()
        self.fetching_icons = False
        self.fetching_codes = False
        self.last_search = ""
        self.last_search_time = 0.0
        self.last_activity = time.monotonic()
        self.current_target = ""
        self.loading_entries = False
        self.refreshing = False
        self.refresh_again = False
        self.entries_shown = False
        self.reading_value = False
        self.pending_value = False
        self.value_generation = 0
        self.typing_active = False
        self.typing_started = False
        self.session_generation = 0
        self.details_generation = 0
        self.editor_qr_generation = 0
        self.editor_qr_active = False
        self.details_path = ""
        self.details_has_totp = False
        self.details_period = 30
        self.details_refresh_pending = False
        self.locking = False
        self._reload_error = ""
        self._clipboard_value = None
        self._clipboard_generation = 0
        self.entriesLoaded.connect(self._entries_loaded)
        self.valueFetched.connect(self._value_fetched)
        self.valueFailed.connect(self._value_failed)
        self.editLoaded.connect(self._edit_loaded)
        self.editorTotpCaptured.connect(self._editor_totp_captured)
        self.detailsLoaded.connect(self._details_loaded)
        self.detailsFailed.connect(self._details_failed)
        self.entrySaved.connect(self._entry_saved)
        self.mutationFinished.connect(self._mutation_finished)
        self.mutationFailed.connect(self._mutation_failed)
        self.sessionLockFinished.connect(self._session_lock_finished)
        self.passwordGenerated.connect(root.generatedPassword)
        self.unlockRequired.connect(self._on_unlock_required)
        self.progress.connect(self._progress)
        self.failed.connect(self._failed)
        self.typer.failed.connect(self._failed)
        self.typer.failed.connect(self._typing_finished)
        self.typer.finished.connect(self._typing_finished)
        self.iconReady.connect(root.setWebsiteIcon)
        root.panelHeightChanged.connect(self._fit_input)
        root.widthChanged.connect(self._fit_input)
        self.codesLoaded.connect(self._codes_loaded)
        self.generatedLoaded.connect(self._generated_loaded)
        self.freshPasswordReady.connect(self._fresh_password_ready)
        self.generatedKept.connect(self._generated_kept)
        root.generatedRequested.connect(self.load_generated)
        root.freshPasswordRequested.connect(self.fresh_password)
        root.generatedUseRequested.connect(self.use_generated)
        root.generatedForgetRequested.connect(self.forget_generated)
        root.smsCodeSelected.connect(self.select_sms)
        root.valueSelected.connect(self.select_value)
        root.copyValueRequested.connect(self.copy_with_message)
        root.urlOpenRequested.connect(self.open_url)
        root.detailsRequested.connect(self.load_details)
        root.editRequested.connect(self.edit_entry)
        root.editorTotpCaptureRequested.connect(self.capture_editor_totp)
        root.totpImportRequested.connect(self.import_totp_into_entry)
        root.entryDeleteRequested.connect(self.delete_entry)
        root.groupCreateRequested.connect(self.create_group)
        root.groupRenameRequested.connect(self.rename_group)
        root.groupDeleteRequested.connect(self.delete_group)
        root.saveEntryRequested.connect(self.save_entry)
        root.generateRequested.connect(self.generate_password)
        root.searchAccepted.connect(self.remember_search)
        root.searchEdited.connect(self.remember_search)
        root.unlockRequested.connect(self.unlock)
        root.lockRequested.connect(self.lock_session)
        root.closeRequested.connect(self.close)
        self.controlChanged.connect(root.controlHelp)
        app = QApplication.instance()
        app.installEventFilter(self)
        app.aboutToQuit.connect(self.clear_clipboard)
        session_bus = QDBusConnection.sessionBus()
        for service, path, interface in (
            ("org.freedesktop.ScreenSaver", "/org/freedesktop/ScreenSaver", "org.freedesktop.ScreenSaver"),
            ("org.kde.screensaver", "/org/kde/screensaver", "org.kde.screensaver"),
        ):
            session_bus.connect(service, path, interface, "ActiveChanged", self._screen_lock_changed)
        QDBusConnection.systemBus().connect(
            "org.freedesktop.login1", "/org/freedesktop/login1", "org.freedesktop.login1.Manager",
            "PrepareForSleep", self._prepare_for_sleep,
        )
        self.inactivity_timer = QTimer(self)
        self.inactivity_timer.setInterval(60000)
        self.inactivity_timer.timeout.connect(self._check_inactivity)
        self.inactivity_timer.start()
        self.codes_timer = QTimer(self)
        self.codes_timer.setInterval(SMS_POLL_MILLIS)
        self.codes_timer.timeout.connect(self.load_codes)
        self.update_timer = QTimer(self)
        self.update_timer.setInterval(UPDATE_CHECK_MILLIS)
        self.update_timer.timeout.connect(self._restart_if_updated)
        self.update_timer.start()

    def _busy(self):
        return (
            self.root.property("visible") or self.typing_active or self.pending_value
            or self.reading_value or self._clipboard_value is not None
        )

    def _restart_if_updated(self):
        command = installed_command()
        if command is None or command == OWN_COMMAND or self._busy():
            return
        bus = QDBusInterface("org.freedesktop.DBus", "/org/freedesktop/DBus", "org.freedesktop.DBus", QDBusConnection.sessionBus())
        bus.call("ReloadConfig")
        print("A newer overlay is installed, handing over to " + command, file=sys.stderr)
        QApplication.instance().quit()

    def _check_inactivity(self):
        if self.locking or (not self.client.unlocked and not self.loading_entries):
            return
        if time.monotonic() - self.last_activity >= OVERLAY_IDLE_TIMEOUT:
            self._lock_session(False)

    def eventFilter(self, _watched, event):
        if self.root.property("visible"):
            if event.type() == QEvent.Type.KeyPress and event.key() == 0x01000020:
                self.controlChanged.emit(True)
            elif event.type() == QEvent.Type.KeyRelease and event.key() == 0x01000020:
                self.controlChanged.emit(False)
        return super().eventFilter(_watched, event)

    @pyqtSlot(name="show")
    def show(self):
        self.last_activity = time.monotonic()
        QTimer.singleShot(0, self._show)

    def _show(self):
        self.cancel_pending_value()
        if self.root.property("visible"):
            self.root.hide()
            return
        if time.monotonic() - self.last_search_time > 300:
            self.last_search = ""
        self.root.openOverlay(self.last_search)
        if self.typing_active:
            self.root.setProperty("loading", True)
            self.root.setProperty("status", "Typing in progress…")
            return
        if self.locking or not self.client.unlocked:
            self.unlockRequired.emit()
        elif not self.reading_value:
            self.load_entries(quiet=self.entries_shown)
        self.load_codes()
        self.codes_timer.start()

    def cancel_pending_value(self):
        self.value_generation += 1
        if self.typing_active:
            self.typer.cancel()
            self.typing_active = False
            self.typing_started = False
        if self.pending_value:
            self.pending_value = False
            self.reading_value = False
            self.root.setProperty("loading", False)

    @pyqtSlot(str, str, str, str)
    def targetChanged(self, target, caption, resource_class, desktop_file_name):
        if target != self.current_target:
            self.last_search = ""
        self.current_target = target
        self.root.setTargetContext(caption, resource_class, desktop_file_name)

    @pyqtSlot()
    def close(self):
        self.cancel_pending_value()
        self.root.hide()

    def _on_unlock_required(self):
        self.clear_clipboard()
        self.root.showUnlock()

    def _lock_session(self, show_unlock):
        token = self.session_generation + 1
        self.session_generation = token
        self.details_generation += 1
        self.editor_qr_generation += 1
        self.editor_qr_active = False
        self.details_path = ""
        self.details_refresh_pending = False
        self.cancel_pending_value()
        self.loading_entries = False
        self.refreshing = False
        self.refresh_again = False
        self.entries_shown = False
        self.reading_value = False
        self.locking = True
        self._reload_error = ""
        self.client.cancel()
        self.clear_clipboard()
        self.root.clearSecrets()
        if show_unlock:
            self.root.showUnlock()
        else:
            self.root.hide()

        def work():
            try:
                self.client.lock_session()
            except Exception as exc:
                print(f"Tessera lock failed: {exc}", file=sys.stderr)
            finally:
                self.sessionLockFinished.emit(token)

        threading.Thread(target=work, daemon=True).start()

    def _session_lock_finished(self, token):
        if token == self.session_generation:
            self.locking = False

    @pyqtSlot()
    def lock_session(self):
        self._lock_session(True)

    @pyqtSlot(bool)
    def _screen_lock_changed(self, active):
        if active:
            self._lock_session(False)

    @pyqtSlot(bool)
    def _prepare_for_sleep(self, sleeping):
        if sleeping:
            self._lock_session(False)

    @pyqtSlot(str)
    def remember_search(self, text):
        self.last_search = text
        self.last_search_time = time.monotonic()

    @pyqtSlot(str)
    def unlock(self, password):
        if self.locking or self.loading_entries or not password:
            return
        token = self.session_generation
        self.loading_entries = True
        self.root.setProperty("loading", True)
        self.root.setProperty("statusError", False)
        self.root.setProperty("status", "Unlocking the vault…")

        def work():
            try:
                self.client.unlock(password)
                if token != self.session_generation:
                    self.client.lock_session()
                    return
            except Exception as exc:
                if token == self.session_generation:
                    self.client.close()
                    self.failed.emit(str(exc))
                return
            self.progress.emit("Vault unlocked. Loading entries…")
            try:
                entries = self.client.entries()
                if token == self.session_generation:
                    self.entriesLoaded.emit(token, entries)
            except UnlockRequired:
                if token == self.session_generation:
                    self.loading_entries = False
                    self.unlockRequired.emit()
            except Exception as exc:
                if token == self.session_generation:
                    self.client.close()
                    self.failed.emit(str(exc))

        threading.Thread(target=work, daemon=True).start()

    @pyqtSlot(str)
    def _progress(self, message):
        print(message, file=sys.stderr)
        self.root.setProperty("status", message)

    def load_entries(self, quiet=False):
        if self.locking:
            return
        if self.loading_entries or self.refreshing:
            self.refresh_again = True
            return
        token = self.session_generation
        if quiet:
            self.refreshing = True
        else:
            self.loading_entries = True
            self.root.setProperty("loading", True)
            if not self._reload_error:
                self.root.setProperty("statusError", False)
                self.root.setProperty("status", "Loading entries…")

        def work():
            try:
                entries = self.client.entries()
                if token == self.session_generation:
                    self.entriesLoaded.emit(token, entries)
            except UnlockRequired:
                if token == self.session_generation:
                    self.loading_entries = False
                    self.refreshing = False
                    self.unlockRequired.emit()
            except Exception as exc:
                if token == self.session_generation:
                    self.client.close()
                    self.failed.emit(str(exc))

        threading.Thread(target=work, daemon=True).start()

    @pyqtSlot(str, str, str, int)
    def select_value(self, path, field, action, totp_period):
        if self.locking or self.reading_value or self.loading_entries or self.typing_active or action not in ("type", "copy"):
            return
        self.value_generation += 1
        token = self.value_generation
        self.pending_value = True
        self.reading_value = True
        self.root.setProperty("loading", True)
        self.root.setProperty("statusError", False)
        self.root.setProperty("status", "Reading the selected value…")

        def work():
            try:
                period = max(1, min(300, totp_period))
                if field == "totp" and action == "type":
                    left = period - time.time() % period
                    if left < TOTP_MARGIN:
                        time.sleep(left + 0.25)
                totp_started = time.time()
                value = self.client.value(path, field)
                valid_until = 0.0
                if field == "totp":
                    valid_until = (totp_started // period + 1) * period
                self.valueFetched.emit(token, path, field, value, action, valid_until)
            except UnlockRequired:
                self.valueFailed.emit(token, "")
            except Exception as exc:
                self.valueFailed.emit(token, str(exc))

        threading.Thread(target=work, daemon=True).start()

    def _entries_loaded(self, token, entries):
        if token != self.session_generation or not self.client.unlocked:
            return
        self.loading_entries = False
        self.refreshing = False
        self.entries_shown = True
        self.root.setProperty("unlockVisible", False)
        print(f"Tessera returned {len(entries)} entries", file=sys.stderr)
        for entry in entries:
            entry["site"] = site(entry["url"])
            entry["icon"] = self.icons.cached(entry["site"])
        self.root.setEntries(self.recents.annotate(entries), sorted(self.client.groups))
        self.fetch_icons({entry["site"] for entry in entries})
        if self._reload_error:
            message = self._reload_error
            self._reload_error = ""
            self.root.showError(message)
        if self.refresh_again:
            self.refresh_again = False
            self.load_entries(quiet=True)

    def _fit_input(self, *_arguments):
        height = math.ceil(self.root.property("panelHeight"))
        self.root.setMask(QRegion(0, 0, self.root.width(), height))

    def load_codes(self):
        if not self.root.property("visible"):
            self.codes_timer.stop()
            return
        if self.fetching_codes or self.locking or not self.client.unlocked:
            return
        self.fetching_codes = True
        token = self.session_generation

        def work():
            try:
                self.codesLoaded.emit(token, self.client.codes())
            except Exception as exc:
                print(f"SMS codes are not available: {exc}", file=sys.stderr)
            finally:
                self.fetching_codes = False

        threading.Thread(target=work, daemon=True).start()

    def _codes_loaded(self, token, codes):
        if token == self.session_generation and self.client.unlocked and not self.locking:
            self.root.setSmsCodes(codes)

    def _generated_work(self, work):
        token = self.session_generation

        def run():
            try:
                work(token)
            except UnlockRequired:
                self.unlockRequired.emit()
            except Exception as exc:
                self.failed.emit(str(exc))

        threading.Thread(target=run, daemon=True).start()

    def _current_session(self, token):
        return token == self.session_generation and self.client.unlocked and not self.locking

    @pyqtSlot()
    def load_generated(self):
        self._generated_work(lambda token: self.generatedLoaded.emit(token, self.client.generated()))

    def _generated_loaded(self, token, items):
        if self._current_session(token):
            self.root.setGeneratedPasswords(items)

    @pyqtSlot()
    def fresh_password(self):
        self._generated_work(lambda token: self.freshPasswordReady.emit(token, self.client.strong_password()))

    def _fresh_password_ready(self, token, password):
        if self._current_session(token):
            self.root.setFreshPassword(password)

    @pyqtSlot(str)
    def forget_generated(self, kept_id):
        def work(token):
            self.client.forget_generated(kept_id)
            self.generatedLoaded.emit(token, self.client.generated())

        self._generated_work(work)

    @pyqtSlot(str, str, str, str)
    def use_generated(self, kept_id, password, place, action):
        if self.locking or self.reading_value or self.loading_entries or self.typing_active or action not in ("type", "copy"):
            return
        self.value_generation += 1
        token = self.value_generation
        self.pending_value = True
        self.reading_value = True
        self.root.setProperty("loading", True)
        if kept_id:
            self._value_fetched(token, "", "password", password, action, 0.0)
            return

        def work():
            try:
                self.client.keep_generated(password, place)
                self.generatedKept.emit(token, password, action)
            except UnlockRequired:
                self.valueFailed.emit(token, "")
            except Exception as exc:
                self.valueFailed.emit(token, str(exc))

        threading.Thread(target=work, daemon=True).start()

    def _generated_kept(self, token, password, action):
        self._value_fetched(token, "", "password", password, action, 0.0)

    @pyqtSlot(str, str)
    def select_sms(self, code, action):
        if self.locking or self.reading_value or self.loading_entries or self.typing_active or action not in ("type", "copy"):
            return
        self.value_generation += 1
        self.pending_value = True
        self._value_fetched(self.value_generation, "", "sms", code, action, 0.0)

    def fetch_icons(self, hosts):
        missing = sorted(host for host in hosts if self.icons.wanted(host))
        if self.fetching_icons or not missing:
            return
        self.fetching_icons = True

        def work():
            try:
                for host in missing:
                    icon = self.icons.fetch(host)
                    if icon:
                        self.iconReady.emit(host, icon)
            finally:
                self.fetching_icons = False

        threading.Thread(target=work, daemon=True).start()

    def _value_fetched(self, token, path, field, value, action, valid_until):
        if token != self.value_generation or not self.pending_value:
            return
        self.pending_value = False
        self.reading_value = False
        self.root.setProperty("loading", False)
        if action == "type" and field in ("password", "totp") and any(
            character in value for character in ("\t", "\n", "\r")
        ):
            self.failed.emit(
                "Auto-Type is disabled for password or TOTP values containing Tab or line breaks. "
                "Copy the value explicitly."
            )
            return
        if field == "totp" and time.time() >= valid_until:
            self.failed.emit("The TOTP expired before it could be used. Request a new code.")
            return
        self.root.hide()
        if path:
            self.recents.touch(path)
        if action == "copy":
            self.copy_value(value, field in ("password", "totp", "sms"))
            return
        self.typing_active = True
        self.typing_started = False
        expected = self.current_target
        QTimer.singleShot(200, lambda: self._type_or_copy(token, expected, value, valid_until))

    def _value_failed(self, token, message):
        if token != self.value_generation or not self.pending_value:
            return
        self.pending_value = False
        self.reading_value = False
        if message:
            self.failed.emit(message)
        else:
            self.unlockRequired.emit()

    def _type_or_copy(self, token, expected, value, valid_until=0.0):
        if token != self.value_generation:
            self.typing_active = False
            self.typing_started = False
            return
        if valid_until and time.time() >= valid_until:
            self.typing_active = False
            self.typing_started = False
            self.root.showStatus("The TOTP expired. Auto-Type stopped; nothing was copied.")
            return
        if not expected or expected != self.current_target:
            self.typing_active = False
            self.typing_started = False
            message = "Target window is unknown." if not expected else "Window changed."
            print(f"Auto-Type stopped: {message} expected={expected!r} current={self.current_target!r}", file=sys.stderr)
            self.root.showStatus(message + " Auto-Type stopped; nothing was copied.")
            return
        self.typing_started = True
        self.typer.type_text(
            value,
            lambda: self.current_target == expected and (not valid_until or time.time() < valid_until),
        )

    def _typing_finished(self, *_args):
        self.typing_active = False
        self.typing_started = False
        if not self.reading_value and not self.loading_entries:
            self.root.setProperty("loading", False)
        if self.root.property("status") == "Typing in progress…":
            self.root.setProperty("status", "")

    @pyqtSlot(str, str, float, bool)
    def copy_with_message(self, value, message, valid_until, sensitive):
        if not value:
            self.root.showStatus("There is no value to copy.")
            return
        if valid_until and time.time() >= valid_until:
            self.root.showStatus("The TOTP expired. Request a new code; nothing was copied.")
            return
        self.copy_value(value, sensitive)
        if message:
            self.root.showStatus(message)

    def copy_value(self, value, sensitive=False):
        if not value:
            return
        clipboard = QApplication.clipboard()
        data = QMimeData()
        data.setText(value)
        if sensitive:
            data.setData("x-kde-passwordManagerHint", b"secret")
        clipboard.setMimeData(data)
        self._clipboard_value = value
        self._clipboard_generation += 1
        generation = self._clipboard_generation

        def clear():
            if generation == self._clipboard_generation:
                self.clear_clipboard()

        QTimer.singleShot(15000, clear)

    @pyqtSlot()
    def clear_clipboard(self):
        value = self._clipboard_value
        self._clipboard_value = None
        self._clipboard_generation += 1
        if value is not None:
            clipboard = QApplication.clipboard()
            if clipboard.text() == value:
                clipboard.clear()

    @pyqtSlot(str)
    def open_url(self, url):
        if url:
            self.root.hide()
            QDesktopServices.openUrl(QUrl.fromUserInput(url))

    @pyqtSlot(str, name="importTotp")
    def import_totp(self, value):
        try:
            configuration = totp_configuration(value)
            normalized = normalize_totp(
                value, "Imported TOTP", configuration["period"],
                configuration["digits"], configuration["algorithm"],
            )
        except Exception as exc:
            self.root.showError("Cannot import TOTP from QR: " + str(exc))
            return
        self.last_activity = time.monotonic()
        self.cancel_pending_value()
        if self.locking or not self.client.unlocked:
            self.unlockRequired.emit()
        elif not self.loading_entries:
            self.load_entries()
        self.root.beginTotpImport(normalized)

    @pyqtSlot(str, str)
    def import_totp_into_entry(self, path, value):
        self._mutate(lambda: self.client.import_totp(path, value), "TOTP imported from QR")

    @pyqtSlot(str, bool, bool, int)
    def load_details(self, path, has_totp, silent, totp_period):
        if self.loading_entries or self.locking:
            return
        if silent and path != self.details_path:
            return
        if self.reading_value:
            if silent and path == self.details_path:
                self.details_refresh_pending = True
            return
        if not silent:
            self.details_path = path
        self.details_has_totp = has_totp
        self.details_period = max(1, min(300, totp_period))
        self.details_refresh_pending = False
        self.details_generation += 1
        token = self.details_generation
        self.reading_value = True
        if not silent:
            self.root.setProperty("loading", True)

        period = self.details_period

        def work():
            try:
                fields, attachments = ([], []) if silent else self.client.details(path)
                totp_started = time.time()
                totp = self.client.value(path, "totp") if has_totp else ""
                valid_until = (totp_started // period + 1) * period if has_totp else 0.0
                self.detailsLoaded.emit(token, path, fields, attachments, totp, silent, valid_until)
            except UnlockRequired:
                self.detailsFailed.emit(token, path, "")
            except Exception as exc:
                self.detailsFailed.emit(token, path, str(exc))

        threading.Thread(target=work, daemon=True).start()

    def _details_loaded(self, token, path, fields, attachments, totp, silent, valid_until):
        if (
            token != self.details_generation or path != self.details_path
            or not self.client.unlocked or self.locking
        ):
            return
        self.reading_value = False
        if not silent:
            self.root.setProperty("loading", False)
        if silent:
            self.root.setDetailsTotp(path, totp, valid_until)
        else:
            self.root.setDetails(path, fields, attachments, totp, valid_until)
        QTimer.singleShot(0, self._refresh_queued_details)

    def _details_failed(self, token, path, message):
        if token != self.details_generation or path != self.details_path or self.locking:
            return
        self.reading_value = False
        if message:
            self.failed.emit(message)
            QTimer.singleShot(0, self._refresh_queued_details)
        else:
            self.details_refresh_pending = False
            self.unlockRequired.emit()

    def _refresh_queued_details(self):
        if (
            not self.details_refresh_pending or self.reading_value or self.loading_entries
            or self.locking or not self.client.unlocked or not self.details_path
        ):
            return
        self.details_refresh_pending = False
        self.load_details(
            self.details_path, self.details_has_totp, True, self.details_period,
        )

    @pyqtSlot(str)
    def edit_entry(self, path):
        if self.locking or self.reading_value or self.loading_entries:
            return
        token = self.session_generation
        self.reading_value = True
        self.root.setProperty("loading", True)

        def work():
            try:
                editable = self.client.editable(path)
                if token == self.session_generation:
                    self.editLoaded.emit(token, path, editable)
            except UnlockRequired:
                if token == self.session_generation:
                    self.reading_value = False
                    self.unlockRequired.emit()
            except Exception as exc:
                if token == self.session_generation:
                    self.failed.emit(str(exc))

        threading.Thread(target=work, daemon=True).start()

    def _edit_loaded(self, token, path, editable):
        if token != self.session_generation or not self.client.unlocked:
            return
        self.reading_value = False
        self.root.setEditorValues(path, editable["values"], editable["snapshot"])

    @pyqtSlot()
    def capture_editor_totp(self):
        if (
            self.editor_qr_active or self.locking or self.reading_value
            or self.loading_entries or self.root.property("view") != "editor"
        ):
            return
        self.editor_qr_generation += 1
        token = self.editor_qr_generation
        self.editor_qr_active = True
        self.reading_value = True
        self.last_activity = time.monotonic()
        self.root.setProperty("loading", True)
        self.root.hide()

        def work():
            time.sleep(0.2)
            try:
                uri = read_totp_uri(region=False)
                error = ""
            except Exception as exc:
                uri = ""
                error = str(exc)
            self.editorTotpCaptured.emit(token, uri, error)

        threading.Thread(target=work, daemon=True).start()

    def _editor_totp_captured(self, token, uri, error):
        if token != self.editor_qr_generation:
            return
        self.editor_qr_active = False
        self.reading_value = False
        self.last_activity = time.monotonic()
        if self.root.property("view") != "editor":
            return
        if error:
            self.root.showError(error)
            return
        self.root.setEditorTotp(uri)
        self.root.showStatus("TOTP imported from the screen. Review and save the entry.")

    def save_entry(self, request):
        if self.locking or self.reading_value or self.loading_entries:
            return
        request = request.toVariant() if hasattr(request, "toVariant") else dict(request)
        token = self.session_generation
        self.reading_value = True
        self.root.setProperty("loading", True)
        self.root.setProperty("statusError", False)
        self.root.setProperty("status", "Saving the entry…")

        def work():
            try:
                saved = self.client.save_entry(request)
                if token == self.session_generation:
                    self.entrySaved.emit(token, saved)
            except UnlockRequired:
                if token == self.session_generation:
                    self.reading_value = False
                    self.unlockRequired.emit()
            except Exception as exc:
                if token == self.session_generation:
                    self.mutationFailed.emit(token, str(exc))

        threading.Thread(target=work, daemon=True).start()

    def _entry_saved(self, token, path):
        if token != self.session_generation or not self.client.unlocked:
            return
        self.reading_value = False
        self.root.entrySaved(path)
        self.load_entries(quiet=True)

    def _mutate(self, operation, message):
        if self.locking or self.reading_value or self.loading_entries or self.typing_active:
            return
        token = self.session_generation
        self.reading_value = True
        self.root.setProperty("loading", True)
        self.root.setProperty("statusError", False)
        self.root.setProperty("status", message + "…")

        def work():
            try:
                operation()
                if token == self.session_generation:
                    self.mutationFinished.emit(token, message)
            except UnlockRequired:
                if token == self.session_generation:
                    self.reading_value = False
                    self.unlockRequired.emit()
            except Exception as exc:
                if token == self.session_generation:
                    self.mutationFailed.emit(token, str(exc))

        threading.Thread(target=work, daemon=True).start()

    @pyqtSlot(str)
    def delete_entry(self, path):
        self._mutate(lambda: self.client.delete_entry(path), "Entry deleted")

    @pyqtSlot(str)
    def create_group(self, path):
        self._mutate(lambda: self.client.create_group(path), "Group created")

    @pyqtSlot(str, str)
    def rename_group(self, old_path, new_path):
        self._mutate(lambda: self.client.rename_group(old_path, new_path), "Group renamed")

    @pyqtSlot(str)
    def delete_group(self, path):
        self._mutate(lambda: self.client.delete_group(path), "Group deleted")

    def _mutation_finished(self, token, message):
        if token != self.session_generation or not self.client.unlocked:
            return
        self.reading_value = False
        self.root.mutationFinished(message)
        self.load_entries(quiet=True)

    def _mutation_failed(self, token, message):
        if token != self.session_generation or self.locking:
            return
        self.reading_value = False
        self._reload_error = message
        self.root.showError(message)
        if not self.client.unlocked:
            self.unlockRequired.emit()
            return
        self.load_entries()

    @staticmethod
    def generate_value(length, lower, upper, digits, special, exclude_similar):
        groups = []
        if lower:
            groups.append(string.ascii_lowercase)
        if upper:
            groups.append(string.ascii_uppercase)
        if digits:
            groups.append(string.digits)
        if special:
            groups.append(string.punctuation)
        similar = "Il1O0o|`"
        if exclude_similar:
            groups = ["".join(character for character in group if character not in similar) for group in groups]
        groups = [group for group in groups if group]
        if not groups:
            return ""
        length = max(8, min(128, length))
        alphabet = "".join(groups)
        characters = [secrets.choice(group) for group in groups]
        characters.extend(secrets.choice(alphabet) for _ in range(length - len(characters)))
        secrets.SystemRandom().shuffle(characters)
        return "".join(characters)

    @pyqtSlot(int, bool, bool, bool, bool, bool)
    def generate_password(self, length, lower, upper, digits, special, exclude_similar):
        value = self.generate_value(length, lower, upper, digits, special, exclude_similar)
        if value:
            self.passwordGenerated.emit(value)

    def _failed(self, message):
        self.value_generation += 1
        self._reload_error = ""
        self.pending_value = False
        self.loading_entries = False
        self.refreshing = False
        self.reading_value = False
        if not self.client.unlocked:
            self._on_unlock_required()
        print("Overlay error: " + (message or "Tessera request failed"), file=sys.stderr)
        self.root.showError(message or "Tessera request failed")


def main():
    app = QApplication(sys.argv)
    app.setApplicationName("tessera-overlay")
    app.setDesktopFileName("dev.panzer.tessera.Overlay")
    app.setQuitOnLastWindowClosed(False)
    engine = QQmlApplicationEngine()
    engine.warnings.connect(lambda warnings: [print(warning.toString(), file=sys.stderr) for warning in warnings])
    qml = Path(__file__).with_name("Overlay.qml")
    engine.load(str(qml))
    if not engine.rootObjects():
        print("Cannot load the overlay UI", file=sys.stderr)
        return 1
    overlay = Overlay(engine.rootObjects()[0])
    bus = QDBusConnection.sessionBus()
    if not bus.registerService("dev.panzer.tessera.Overlay"):
        print("Cannot register the overlay service: " + bus.lastError().message(), file=sys.stderr)
        return 1
    if not bus.registerObject("/Overlay", overlay, QDBusConnection.RegisterOption.ExportAllSlots):
        print("Cannot register the overlay object: " + bus.lastError().message(), file=sys.stderr)
        return 1
    scripting = QDBusInterface("org.kde.KWin", "/Scripting", "org.kde.kwin.Scripting", bus)
    scripting.call("unloadScript", "tessera-overlay-target")
    scripting.call("loadScript", str(Path(__file__).with_name("kwin-target.js")), "tessera-overlay-target")
    # A script loaded over D-Bus only runs once started; this starts it, and none that already run.
    scripting.call("start")
    return app.exec()


if __name__ == "__main__":
    sys.exit(main())
