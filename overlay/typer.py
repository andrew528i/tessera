import secrets

from PyQt6.QtCore import QMetaType, QObject, QTimer, QVariant, pyqtSignal, pyqtSlot
from PyQt6.QtDBus import QDBusConnection, QDBusInterface, QDBusMessage, QDBusObjectPath


SHIFTED = {
    "~": "`", "!": "1", "@": "2", "#": "3", "$": "4", "%": "5", "^": "6",
    "&": "7", "*": "8", "(": "9", ")": "0", "_": "-", "+": "=", "{": "[",
    "}": "]", "|": "\\", ":": ";", "\"": "'", "<": ",", ">": ".", "?": "/",
}


def keysym_for(character):
    if character == "\n":
        return 0xFF0D, False
    if character == "\t":
        return 0xFF09, False
    if "A" <= character <= "Z":
        return ord(character.lower()), True
    if character in SHIFTED:
        return ord(SHIFTED[character]), True
    codepoint = ord(character)
    return (codepoint if codepoint < 0x80 else 0x01000000 + codepoint), False


def uint_value(value):
    variant = QVariant(value)
    variant.convert(QMetaType(QMetaType.Type.UInt.value))
    return variant


class ResponseHandler(QObject):
    def __init__(self, callback):
        super().__init__()
        self.callback = callback

    @pyqtSlot("uint", "QVariantMap")
    def response(self, code, results):
        self.callback(code, results)


class RemoteTyper(QObject):
    failed = pyqtSignal(str)
    started = pyqtSignal()
    finished = pyqtSignal()

    def __init__(self):
        super().__init__()
        self.bus = QDBusConnection.sessionBus()
        self.text = ""
        self.session_path = ""
        self.restore_token = ""
        self.handlers = {}
        self._generation = 0
        self._index = 0
        self._typing_guard = None

    def _close_session(self):
        if self.session_path:
            interface = QDBusInterface(
                "org.freedesktop.portal.Desktop", self.session_path,
                "org.freedesktop.portal.Session", self.bus,
            )
            interface.call("Close")

    def _invalidate(self):
        self._generation += 1
        for path, (_, receiver, _) in list(self.handlers.items()):
            self.bus.disconnect(
                "org.freedesktop.portal.Desktop", path, "org.freedesktop.portal.Request",
                "Response", receiver.response,
            )
        self.handlers.clear()
        self._close_session()
        self.text = ""
        self.session_path = ""
        self._index = 0
        self._typing_guard = None

    def cancel(self):
        active = bool(self.text or self.session_path or self.handlers)
        self._invalidate()
        if active:
            self.finished.emit()

    def type_text(self, text, typing_guard=None):
        self._invalidate()
        if not text:
            self.failed.emit("The selected value is empty")
            return
        self.text = text
        self._typing_guard = typing_guard
        sender = self.bus.baseService()[1:].replace(".", "_")
        token = "tessera_" + secrets.token_hex(8)
        self.session_path = f"/org/freedesktop/portal/desktop/session/{sender}/{token}"
        options = {"session_handle_token": token, "handle_token": secrets.token_hex(8)}
        self._call("RemoteDesktop", "", "CreateSession", self._created, options)

    def _request_path(self, token):
        sender = self.bus.baseService()[1:].replace(".", "_")
        return f"/org/freedesktop/portal/desktop/request/{sender}/{token}"

    def _remove_handler(self, path):
        pair = self.handlers.pop(path, None)
        if pair is not None:
            _, receiver, _ = pair
            self.bus.disconnect(
                "org.freedesktop.portal.Desktop", path, "org.freedesktop.portal.Request",
                "Response", receiver.response,
            )
        return pair

    def _request_timeout(self, path, generation):
        if generation != self._generation or path not in self.handlers:
            return
        self._remove_handler(path)
        self._fail("Remote input request timed out", generation)

    def _call(self, interface_name, path_suffix, method, handler, *args):
        generation = getattr(self, "_generation", 0)
        options = args[-1]
        token = options.get("handle_token") if isinstance(options, dict) else None
        path = self._request_path(token) if token else ""
        if path:
            receiver = ResponseHandler(lambda code, results: self._response(path, code, results))
            self.handlers[path] = (handler, receiver, generation)
            self.bus.connect(
                "org.freedesktop.portal.Desktop", path, "org.freedesktop.portal.Request",
                "Response", receiver.response,
            )
            QTimer.singleShot(15000, lambda: self._request_timeout(path, generation))
        interface = QDBusInterface(
            "org.freedesktop.portal.Desktop", "/org/freedesktop/portal/desktop" + path_suffix,
            "org.freedesktop.portal." + interface_name, self.bus,
        )
        reply = interface.call(method, *args)
        if reply.type() == QDBusMessage.MessageType.ErrorMessage:
            if path:
                self._remove_handler(path)
            self._fail(reply.errorMessage(), generation)

    def _response(self, path, code, results):
        pair = self._remove_handler(path)
        if pair is None:
            return
        handler, _, generation = pair
        if generation != getattr(self, "_generation", 0):
            return
        if code != 0:
            self._fail("Remote input was not allowed", generation)
            return
        handler(results)

    def _created(self, results):
        handle = results.get("session_handle", "")
        if handle != self.session_path:
            self._fail("Unexpected remote input session")
            return
        options = {"handle_token": secrets.token_hex(8), "types": uint_value(1), "persist_mode": uint_value(1)}
        if self.restore_token:
            options["restore_token"] = self.restore_token
        self._call(
            "RemoteDesktop", "", "SelectDevices", self._selected,
            QDBusObjectPath(self.session_path), options,
        )

    def _selected(self, _results):
        self._call(
            "RemoteDesktop", "", "Start", self._started, QDBusObjectPath(self.session_path), "",
            {"handle_token": secrets.token_hex(8)},
        )

    def _started(self, results):
        self.restore_token = results.get("restore_token", "")
        self.started.emit()
        generation = self._generation
        QTimer.singleShot(100, lambda: self._type_next(generation))

    def _send_keysym(self, keysym, state):
        interface = QDBusInterface(
            "org.freedesktop.portal.Desktop", "/org/freedesktop/portal/desktop",
            "org.freedesktop.portal.RemoteDesktop", self.bus,
        )
        reply = interface.call(
            "NotifyKeyboardKeysym", QDBusObjectPath(self.session_path), {}, keysym, uint_value(state)
        )
        if reply.type() == QDBusMessage.MessageType.ErrorMessage:
            raise RuntimeError(reply.errorMessage())

    def _type_next(self, generation):
        if generation != self._generation:
            return
        if self._typing_guard is not None and not self._typing_guard():
            self._fail("Window changed during Auto-Type. Typing stopped.", generation)
            return
        if self._index >= len(self.text):
            QTimer.singleShot(500, lambda: self._finish(generation))
            return
        character = self.text[self._index]
        self._index += 1
        try:
            keysym, shifted = keysym_for(character)
            if shifted:
                self._send_keysym(0xFFE1, 1)
            self._send_keysym(keysym, 1)
            self._send_keysym(keysym, 0)
            if shifted:
                self._send_keysym(0xFFE1, 0)
        except RuntimeError as exc:
            self._fail(str(exc), generation)
            return
        QTimer.singleShot(25, lambda: self._type_next(generation))

    def _finish(self, generation=None):
        generation = self._generation if generation is None else generation
        if generation != self._generation:
            return
        self._close_session()
        self.text = ""
        self.session_path = ""
        self._index = 0
        self._typing_guard = None
        self.finished.emit()

    def _fail(self, message, generation=None):
        generation = self._generation if generation is None else generation
        if generation != self._generation:
            return
        self._finish(generation)
        self.failed.emit(message)
