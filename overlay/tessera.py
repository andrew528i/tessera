import base64
import binascii
import json
import os
import socket
import threading
import time
from urllib.parse import parse_qs, parse_qsl, quote, unquote, urlencode, urlsplit


def totp_configuration(value):
    configuration = {"period": 30, "digits": 6, "algorithm": "SHA1"}
    try:
        query = parse_qs(urlsplit(value).query)
        period = int(query.get("period", ["30"])[0])
        digits = int(query.get("digits", ["6"])[0])
        algorithm = query.get("algorithm", ["SHA1"])[0].upper()
        if 1 <= period <= 300:
            configuration["period"] = period
        if digits in (6, 7, 8):
            configuration["digits"] = digits
        if algorithm in ("SHA1", "SHA256", "SHA512"):
            configuration["algorithm"] = algorithm
    except (AttributeError, TypeError, ValueError):
        pass
    return configuration


def totp_period(value):
    return totp_configuration(value)["period"]


def normalize_totp(value, title, period=30, digits=6, algorithm="SHA1"):
    value = value.strip()
    if not value:
        return ""
    try:
        period = int(period)
        digits = int(digits)
    except (TypeError, ValueError) as exc:
        raise TesseraError("TOTP period and digits must be numbers") from exc
    algorithm = str(algorithm).upper()
    if not 1 <= period <= 300:
        raise TesseraError("TOTP period must be between 1 and 300 seconds")
    if digits not in (6, 7, 8):
        raise TesseraError("TOTP digits must be 6, 7 or 8")
    if algorithm not in ("SHA1", "SHA256", "SHA512"):
        raise TesseraError("TOTP algorithm must be SHA1, SHA256 or SHA512")

    if value.lower().startswith("otpauth:"):
        parsed = urlsplit(value)
        if parsed.scheme.lower() != "otpauth" or parsed.netloc.lower() != "totp":
            raise TesseraError("Only otpauth://totp URIs are supported")
        parameters = parse_qsl(parsed.query, keep_blank_values=True)
        secrets_found = [secret for key, secret in parameters if key.lower() == "secret"]
        if len(secrets_found) != 1 or not secrets_found[0].strip():
            raise TesseraError("The otpauth URI must contain exactly one secret")
        secret = secrets_found[0]
        label = unquote(parsed.path).lstrip("/") or title
        retained = [
            (key, item) for key, item in parameters
            if key.lower() not in ("secret", "period", "digits", "algorithm")
        ]
    else:
        secret = value
        label = title
        retained = []

    secret = "".join(secret.split()).upper()
    try:
        padded = secret + "=" * (-len(secret) % 8)
        base64.b32decode(padded, casefold=True)
    except (binascii.Error, ValueError) as exc:
        if retained or value.lower().startswith("otpauth:"):
            raise TesseraError("The TOTP secret must be valid Base32") from exc
        return value
    if not secret:
        raise TesseraError("The TOTP secret is required")
    query = [("secret", secret)]
    query.extend(retained)
    if period != 30:
        query.append(("period", str(period)))
    if digits != 6:
        query.append(("digits", str(digits)))
    if algorithm != "SHA1":
        query.append(("algorithm", algorithm))
    return "otpauth://totp/" + quote(label, safe="") + "?" + urlencode(query)


class TesseraError(Exception):
    pass


class UnlockRequired(TesseraError):
    pass


class EditConflict(TesseraError):
    pass


SOCKET = os.environ.get("TESSERA_SOCKET", "/run/tessera/tessera.sock")
UNLOCK_TIMEOUT = 300
REQUEST_TIMEOUT = 120
RECENT_SECONDS = 30 * 24 * 60 * 60


def touched(entry, now):
    last = max(entry.get("used") or 0, entry.get("modified") or 0) / 1000
    return last if now - last < RECENT_SECONDS else 0


KIND_FIELDS = {
    "login": ("username", "password", "urls"),
    "note": (),
    "card": ("card.holder", "card.number", "card.expiry", "card.cvv", "card.pin"),
    "ssh": ("ssh.public", "ssh.private", "ssh.passphrase"),
}
COMMON_FIELDS = ("notes", "totp")
SECRET_FIELDS = {"password", "totp", "card.number", "card.cvv", "card.pin", "ssh.private", "ssh.passphrase"}
MULTILINE_FIELDS = {"notes", "urls", "ssh.public", "ssh.private"}
HIDDEN_FIELDS = {"title", "totp", "group", "trashed", "passkey.rp", "passkey.id", "passkey.user", "passkey.name", "passkey.key"}
CUSTOM_PREFIX = "custom."
LABELS = {
    "username": "Username",
    "password": "Password",
    "urls": "URL",
    "notes": "Notes",
    "card.holder": "Card holder",
    "card.number": "Card number",
    "card.expiry": "Expiry",
    "card.cvv": "CVV",
    "card.pin": "PIN",
    "ssh.public": "Public key",
    "ssh.private": "Private key",
    "ssh.passphrase": "Passphrase",
}
DETAIL_ORDER = ("username", "password", "urls", "card.holder", "card.number", "card.expiry", "card.cvv", "card.pin",
                "ssh.public", "ssh.private", "ssh.passphrase", "notes")


def normalize_urls(text):
    websites = []
    for line in str(text or "").splitlines():
        website = line.strip()
        if not website:
            continue
        if "://" not in website and not website.lower().startswith("androidapp:") and not any(character.isspace() for character in website):
            website = "https://" + website
        if website.split("://", 1)[-1].strip("/") and website.lower() not in (known.lower() for known in websites):
            websites.append(website)
    return "\n".join(websites)


def size_text(size):
    if size < 1024:
        return f"{size} B"
    if size < 1024 * 1024:
        return f"{size / 1024:.1f} KiB"
    return f"{size / (1024 * 1024):.1f} MiB"


class TesseraClient:
    def __init__(self, socket_path=SOCKET):
        self.lock = threading.Lock()
        self.socket_path = socket_path
        self.connection = None
        self.reader = None
        self.groups = set()
        self._group_ids = {}
        self._cancel_event = threading.Event()

    @property
    def unlocked(self):
        return self.connection is not None

    def cancel(self):
        self._cancel_event.set()

    def _check_cancelled(self):
        if self._cancel_event.is_set():
            raise UnlockRequired("Unlock the vault")

    def close(self):
        connection = self.connection
        self.connection = None
        self.reader = None
        self.groups = set()
        self._group_ids = {}
        if connection is not None:
            try:
                connection.close()
            except OSError:
                pass

    def lock_session(self):
        self.cancel()
        with self.lock:
            self.close()

    def _call(self, request, timeout=REQUEST_TIMEOUT):
        self._check_cancelled()
        if self.connection is None:
            raise UnlockRequired("Unlock the vault")
        try:
            self.connection.settimeout(timeout)
            self.connection.sendall(json.dumps(request).encode() + b"\n")
            line = self.reader.readline()
        except OSError as exc:
            self.close()
            raise UnlockRequired("The Tessera daemon closed the session; unlock again") from exc
        if not line:
            self.close()
            raise UnlockRequired("The Tessera daemon closed the session; unlock again")
        self._check_cancelled()
        try:
            response = json.loads(line)
        except ValueError as exc:
            self.close()
            raise TesseraError("The Tessera daemon sent an unreadable reply") from exc
        if "error" in response:
            error = response["error"]
            if error.get("code") in ("locked", "rekeyed"):
                self.close()
                raise UnlockRequired(error.get("message") or "Unlock the vault")
            raise TesseraError(error.get("message") or "Tessera request failed")
        return response.get("ok")

    def unlock(self, password):
        with self.lock:
            self._cancel_event.clear()
            self.close()
            connection = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
            try:
                connection.connect(self.socket_path)
            except OSError as exc:
                connection.close()
                raise TesseraError("The Tessera daemon is not running") from exc
            self.connection = connection
            self.reader = connection.makefile("rb")
            try:
                self._call({"op": "unlock", "password": password}, timeout=UNLOCK_TIMEOUT)
            except UnlockRequired:
                raise
            except Exception:
                self.close()
                raise

    def _refresh_groups(self):
        groups = self._call({"op": "groups"})
        self._group_ids = {group["name"]: group["id"] for group in groups}
        self.groups = set(self._group_ids)

    def _group_id(self, name, create):
        name = name.strip()
        if not name:
            return None
        if name not in self._group_ids:
            self._refresh_groups()
        if name not in self._group_ids:
            if not create:
                raise TesseraError("The group no longer exists")
            self._call({"op": "create-group", "name": name})
            self._refresh_groups()
        return self._group_ids[name]

    @staticmethod
    def _entry(entry):
        return {
            "path": entry["id"],
            "kind": entry["kind"],
            "title": entry["title"],
            "url": entry["urls"][0] if entry["urls"] else "",
            "urls": "\n".join(entry["urls"]),
            "username": entry["username"] or "",
            "group": entry["group"]["name"] if entry["group"] else "",
            "hasPassword": entry["password"],
            "hasTotp": entry["totp"],
            "totpPeriod": entry.get("totp_period") or 30,
            "totpDigits": 6,
            "totpAlgorithm": "SHA1",
            "recent": touched(entry, time.time()),
            "tags": ",".join(entry.get("tags", [])),
        }

    def entries(self):
        with self.lock:
            listed = self._call({"op": "list"})
            self._refresh_groups()
            entries = [self._entry(entry) for entry in listed if entry["kind"] in KIND_FIELDS]
            return sorted(entries, key=lambda entry: entry["title"].casefold())

    def mark_used(self, path):
        with self.lock:
            self._call({"op": "used", "id": path})

    def _reveal(self, path, field):
        try:
            return self._call({"op": "reveal", "id": path, "field": field})["value"]
        except TesseraError as exc:
            if str(exc) == "no such item":
                return ""
            raise

    def _item(self, path):
        try:
            return self._call({"op": "item", "id": path})
        except UnlockRequired:
            raise
        except TesseraError as exc:
            raise TesseraError("The entry no longer exists") from exc

    def value(self, path, field):
        with self.lock:
            if field not in ("username", "password", "totp", "totpUri") + KIND_FIELDS["card"]:
                raise TesseraError("Unsupported entry field")
            if field == "totp":
                value = self._call({"op": "totp", "id": path})["code"]
            elif field == "totpUri":
                value = self._reveal(path, "totp")
            else:
                value = self._reveal(path, field)
            if not value and field != "totpUri":
                raise TesseraError(f"The entry has no {LABELS.get(field, field).lower()}")
            return value

    def _values(self, path):
        item = self._item(path)
        values = {}
        for field in item["fields"]:
            value = field.get("value")
            if value is None and field.get("protected"):
                value = self._reveal(path, field["name"])
            values[field["name"]] = value or ""
        return item, values

    @staticmethod
    def _snapshot(item, values):
        group = item["entry"]["group"]["name"] if item["entry"]["group"] else ""
        return json.dumps({"group": group, "fields": values}, sort_keys=True, ensure_ascii=False)

    def details(self, path):
        with self.lock:
            item, values = self._values(path)
        protected = {field["name"] for field in item["fields"] if field.get("protected")}
        labels = dict(LABELS, username="Network") if "wifi" in item["entry"].get("tags", []) else LABELS
        custom = sorted(name for name in values if name.startswith(CUSTOM_PREFIX))
        known = [name for name in DETAIL_ORDER if name in values]
        rest = sorted(name for name in values if name not in HIDDEN_FIELDS and name not in known and name not in custom)
        fields = []
        for name in known + rest + custom:
            value = values[name]
            if not value:
                continue
            fields.append({
                "name": name,
                "label": labels.get(name) or name.removeprefix(CUSTOM_PREFIX),
                "value": value,
                "secret": name in SECRET_FIELDS or name in protected,
                "multiline": name in MULTILINE_FIELDS or "\n" in value,
            })
        if values.get("passkey.rp"):
            fields.append({
                "name": "passkey",
                "label": "Passkey",
                "value": "  ·  ".join(part for part in (values["passkey.rp"], values.get("passkey.name")) if part),
                "secret": False,
                "multiline": False,
            })
        attachments = [
            {"name": attachment["name"], "size": size_text(attachment["size"])} for attachment in item["attachments"]
        ]
        return fields, attachments

    def editable(self, path):
        with self.lock:
            item, values = self._values(path)
        kind = item["entry"]["kind"]
        if kind not in KIND_FIELDS:
            raise TesseraError("This entry cannot be edited here")
        editor = {name: values.get(name, "") for name in KIND_FIELDS[kind] + COMMON_FIELDS}
        return {"kind": kind, "values": editor, "snapshot": self._snapshot(item, values)}

    def import_totp(self, path, value):
        configuration = totp_configuration(value)
        normalized = normalize_totp(
            value, "Imported TOTP", configuration["period"],
            configuration["digits"], configuration["algorithm"],
        )
        with self.lock:
            self._item(path)
            self._call({"op": "update", "id": path, "fields": [{"name": "totp", "value": normalized, "protected": True}]})
            return normalized

    def save_entry(self, request):
        kind = request.get("kind") or "login"
        if kind not in KIND_FIELDS:
            raise TesseraError("Unknown entry type")
        original_path = request.get("originalPath") or ""
        group = (request.get("group") or "").strip().strip("/")
        title = (request.get("title") or "").strip()
        given = request.get("values") or {}
        values = {name: str(given.get(name) or "") for name in KIND_FIELDS[kind] + COMMON_FIELDS}
        if not title:
            raise TesseraError("Title is required")
        if "/" in group:
            raise TesseraError("Group names cannot contain /")
        single_line = [title, group] + [value for name, value in values.items() if name not in MULTILINE_FIELDS]
        if any("\n" in value or "\r" in value for value in single_line):
            raise TesseraError("Only notes and keys can span several lines")
        if "urls" in values:
            values["urls"] = normalize_urls(values["urls"])
        values["totp"] = normalize_totp(
            values["totp"], title, request.get("period", 30), request.get("digits", 6), request.get("algorithm", "SHA1"),
        )
        fields = [{"name": "title", "value": title, "protected": False}]
        fields.extend({"name": name, "value": value or None, "protected": name in SECRET_FIELDS} for name, value in values.items())
        with self.lock:
            group_id = self._group_id(group, create=True)
            if original_path:
                item, current = self._values(original_path)
                if item["entry"]["kind"] != kind:
                    raise TesseraError("The entry type cannot change")
                if not request.get("snapshot"):
                    raise TesseraError("The entry was not loaded completely. Reload it and try again.")
                if request["snapshot"] != self._snapshot(item, current):
                    raise EditConflict("Entry changed while it was being edited. Reload it and try again.")
                self._call({"op": "update", "id": original_path, "fields": fields})
                self._call({"op": "move", "id": original_path, "group": group_id})
                return original_path
            created = self._call({"op": "create", "kind": kind, "fields": fields, "group": group_id})
            return created["id"]

    def codes(self):
        with self.lock:
            return [
                {"code": code["code"], "sender": code["sender"], "received": code["received"], "device": code["device"]}
                for code in self._call({"op": "codes"})
            ]

    def strong_password(self):
        with self.lock:
            return self._call({"op": "generate", "style": {"kind": "strong"}})["password"]

    def generated(self):
        with self.lock:
            return [
                {
                    "id": kept["id"],
                    "password": kept["password"],
                    "place": kept.get("place") or "",
                    "username": kept.get("username") or "",
                    "created": kept["created"],
                }
                for kept in self._call({"op": "generated"})
            ]

    def keep_generated(self, password, place):
        with self.lock:
            place = "".join(character for character in place if character.isprintable()).strip()[:256]
            return self._call({"op": "keep-generated", "password": password, "place": place or None})["id"]

    def forget_generated(self, kept_id):
        with self.lock:
            self._call({"op": "forget-generated", "id": kept_id})

    def create_group(self, group):
        name = group.strip().strip("/")
        if not name or "/" in name:
            raise TesseraError("Choose a group name without /")
        with self.lock:
            self._refresh_groups()
            if name in self._group_ids:
                raise TesseraError("This group already exists")
            self._call({"op": "create-group", "name": name})
            self._refresh_groups()

    def delete_entry(self, path):
        with self.lock:
            if self._item(path)["entry"]["trashed"] is not None:
                raise TesseraError("The entry no longer exists")
            self._call({"op": "trash", "id": path})

    def delete_group(self, group):
        with self.lock:
            self._call({"op": "delete-group", "id": self._group_id(group, create=False)})
            self._refresh_groups()

    def rename_group(self, old_group, new_group):
        new_group = new_group.strip().strip("/")
        if not new_group or "/" in new_group:
            raise TesseraError("Choose a group name without /")
        if old_group.strip() == new_group:
            return
        with self.lock:
            group_id = self._group_id(old_group, create=False)
            self._call({"op": "rename-group", "id": group_id, "name": new_group})
            self._refresh_groups()
