#!/usr/bin/env python3
import base64
import json
import os
import shutil
import sys
from pathlib import Path

REPO = Path(__file__).resolve().parents[2]
FIXTURES = REPO / "core" / "tests" / "fixtures"


def fuzz_dir() -> Path:
    return Path(os.environ.get("TESSERA_FUZZ_DIR", os.path.expanduser("~/.local/share/tessera-fuzz")))


def write_seed(directory: Path, name: str, data: bytes) -> None:
    directory.mkdir(parents=True, exist_ok=True)
    path = directory / name
    if not path.exists():
        path.write_bytes(data)


def copy_fixture(target: Path, name: str, prefix: bytes = b"") -> None:
    source = FIXTURES / name
    if source.is_file():
        write_seed(target, name, prefix + source.read_bytes())


def item(millis: int, value: int, extra: dict | None = None) -> dict:
    device = "11" * 16
    stamp = {"m": millis, "c": 0, "d": device}
    item = {
        "format": 1,
        "id": f"{value:032x}",
        "kind": "login",
        "created": stamp,
        "fields": {
            "title": {"v": f"Entry {value}", "s": stamp},
            "username": {"v": "user@example.com", "s": stamp},
            "password": {"v": "secret", "p": True, "s": stamp},
            "urls": {"v": "https://example.com/login", "s": stamp},
        },
    }
    if extra:
        item.update(extra)
    return item


def main() -> None:
    root = fuzz_dir()
    corpus = root / "corpus"
    recorded = root / "recorded"
    targets = [
        "sync", "merge", "header", "item", "backup",
        "import_keepass", "import_bitwarden", "import_onepassword", "import_browsers",
        "totp", "site", "form", "icons",
    ]
    for target in targets:
        (corpus / target).mkdir(parents=True, exist_ok=True)

    header = json.dumps({
        "format": 2,
        "vault": "22" * 16,
        "epoch": 1,
        "kdf": {"memory_kib": 65536, "iterations": 2, "parallelism": 1, "salt": base64.b64encode(b"0" * 16).decode()},
        "wrapped": base64.b64encode(b"w" * 48).decode(),
        "signer": base64.b64encode(b"s" * 32).decode(),
        "seal": base64.b64encode(b"t" * 32).decode(),
    }).encode()
    legacy_header = json.dumps({
        "format": 1,
        "vault": "22" * 16,
        "epoch": 1,
        "kdf": {"memory_kib": 65536, "iterations": 2, "parallelism": 1, "salt": base64.b64encode(b"0" * 16).decode()},
        "wrapped": base64.b64encode(b"w" * 48).decode(),
    }).encode()
    write_seed(corpus / "header", "face.json", header)
    write_seed(corpus / "header", "legacy.json", legacy_header)
    recorded_header = recorded / "header.json"
    if recorded_header.is_file():
        write_seed(corpus / "header", "recorded.json", recorded_header.read_bytes())

    items = [item(1, 1), item(2, 2, {"kind": "note", "fields": {"title": {"v": "Note", "s": {"m": 2, "c": 0, "d": "11" * 16}}, "notes": {"v": "text", "s": {"m": 2, "c": 0, "d": "11" * 16}}}})]
    for index, entry in enumerate(items):
        write_seed(corpus / "item", f"item-{index}.json", b"\x00" + json.dumps(entry).encode())
        write_seed(corpus / "item", f"blob-{index}.bin", b"\x01" + bytes(range(256)))
    merge_entries = items + [
        item(1, 1, {"fields": {"title": {"v": "Changed", "s": {"m": 9, "c": 0, "d": "33" * 16}}, "notes": {"v": "n", "s": {"m": 9, "c": 0, "d": "33" * 16}}}})
    ]
    for index, (left, right) in enumerate([(merge_entries[0], merge_entries[1]), (merge_entries[0], merge_entries[2])]):
        write_seed(corpus / "merge", f"pair-{index}.json", json.dumps(left).encode() + b"\x00" + json.dumps(right).encode())

    totp_seeds = [
        "otpauth://totp/ACME%20Co:john.doe@email.com?secret=HXDMVJECJJWSRB3HWIZR4IFUGFTMXBOZ&issuer=ACME%20Co&algorithm=SHA256&digits=7&period=60",
        "otpauth://totp/Mail?secret=JBSWY3DPEHPK3PXP",
        "otpauth://hotp/x?secret=JBSWY3DPEHPK3PXP&counter=1",
        "otpauth-migration://offline?data=%%%",
        "steam://JBSWY3DPEHPK3PXP",
        "key=JBSWY3DPEHPK3PXP&step=60&size=8&otpHashMode=Sha256&type=Totp",
        "hxdm vjec jjws rb3h wizr 4ifu gftm xboz",
        "otpauth://totp/Steam:me?secret=JBSWY3DPEHPK3PXP&encoder=steam",
        "3132333435363738393031323334353637383930",
    ]
    for index, seed in enumerate(totp_seeds):
        write_seed(corpus / "totp", f"seed-{index}.txt", seed.encode())

    sync = corpus / "sync"
    if recorded.is_dir():
        for path in sorted(recorded.iterdir()):
            name = path.name
            data = path.read_bytes()
            if "hello-request" in name:
                write_seed(sync, name, b"\x01" + data)
            elif "welcome" in name:
                write_seed(sync, name, b"\x02" + data)
            elif "pull-page" in name or "push-page" in name:
                write_seed(sync, name, b"\x00" + data)
            elif "statements" in name:
                write_seed(sync, name, b"\x03" + data)
            elif name.startswith("statement-"):
                write_seed(sync, name, b"\x04" + data)
            elif name == "header.json":
                write_seed(sync, name, b"\x07" + data)
    invite = "tessera://pair?host=panzer.local&port=7700&peer=" + "a" * 43 + "&token=" + base64.urlsafe_b64encode(b"7" * 32).decode().rstrip("=")
    write_seed(sync, "pairing-link.txt", b"\x06" + invite.encode())
    write_seed(sync, "legacy-devices.json", b'\x06[{"id":"00","name":"Pixel","fingerprint":"abc"}]')
    write_seed(sync, "statement-template.json", b"\x04" + json.dumps({
        "body": base64.b64encode(json.dumps({"format": 1, "claim": "add", "fingerprint": "a" * 43, "name": "Phone", "kind": "mobile", "at": 1, "signer": "vault", "vault": "22" * 16, "epoch": 1}).encode()).decode(),
        "signature": base64.b64encode(b"sig").decode(),
    }).encode())

    backup = corpus / "backup"
    copy_fixture(backup, "backup.tessera")
    write_seed(backup, "backup-structured.json", b"\x00" + json.dumps({"items": [], "files": []}).encode())
    envelope = {
        "tessera": "inbox",
        "format": 1,
        "id": "33" * 16,
        "vault": "22" * 16,
        "signer": base64.b64encode(b"signer").decode(),
        "kem": base64.b64encode(b"k" * 1568).decode(),
        "sealed": base64.b64encode(b"x" * 64).decode(),
        "signature": base64.b64encode(b"s" * 64).decode(),
    }
    write_seed(backup, "inbox-envelope.json", b"\x02" + json.dumps(envelope).encode())
    write_seed(backup, "inbox-structured.bin", b"\x01" + bytes(range(64)))

    keepass = corpus / "import_keepass"
    for name in [
        "keepassxc-3.1-aeskdf-aes256.kdbx", "keepassxc-aeskdf-aes256.kdbx", "keepassxc-argon2d-aes256.kdbx",
        "keepassxc-argon2d-chacha20.kdbx", "keepassxc-argon2id-aes256.kdbx", "keepassxc-argon2id-twofish.kdbx",
        "keepassxc-keyfile-argon2id.kdbx", "keepassxc-keyfile.key", "keepassxc.xml", "keepassxc.csv",
        "keepassxc.html", "keepassxc.passkey",
    ]:
        copy_fixture(keepass, name)
    bitwarden = corpus / "import_bitwarden"
    for name in [
        "bitwarden.json", "bitwarden-large.json", "bitwarden-org.json", "bitwarden-org.csv", "bitwarden.csv",
        "bitwarden-restricted.json", "bitwarden-encrypted-pbkdf2.json", "bitwarden-encrypted-argon2.json",
    ]:
        copy_fixture(bitwarden, name)
    onepassword = corpus / "import_onepassword"
    for name in [
        "onepassword.1pux", "onepassword-large.1pux", "onepassword-1pif.1pif", "onepassword.csv", "onepassword-legacy.csv",
    ]:
        copy_fixture(onepassword, name)
    browsers = corpus / "import_browsers"
    for name in ["chrome.csv", "chrome-large.csv", "firefox.csv", "apple.csv", "apple-legacy.csv", "apple-safari.zip"]:
        copy_fixture(browsers, name)

    site_seeds = [
        "https://bank.com/login",
        "https://www.bank.com",
        "https://evil.com@bank.com",
        "https://bank.com@evil.com",
        "https://bank.com:80.evil.com",
        "https://bank.com:80:90/path",
        "https://bank.com\\@evil.com",
        "https://evil.com\\@bank.com",
        "https://b\u0430nk.com",
        "https://bank\u3002com",
        "https://[::1]:8080/",
        "androidapp://com.slack",
        "http://127.0.0.1:8080",
    ]
    for index, seed in enumerate(site_seeds):
        write_seed(corpus / "site", f"seed-{index}.txt", seed.encode())

    icons = corpus / "icons"
    for path in sorted((REPO / "icons" / "tests" / "fixtures").glob("*/*")):
        if path.is_file() and path.suffix in {".html", ".json"}:
            write_seed(icons, path.parent.name + "-" + path.name, path.read_bytes())
    icons_seeds = [
        "<link rel=icon href=/favicon.ico sizes=32x32><link rel=apple-touch-icon href='/t.png'>",
        "<link rel=manifest href=/manifest.json><meta property=og:image content=https://a.example/x.png>",
        "<LINK REL=\"ICON\" HREF=\"//cdn.example/i.svg\" TYPE=\"image/svg+xml\">",
        "{\"icons\":[{\"src\":\"/i.png\",\"sizes\":\"192x192\"},{\"src\":\"/m.svg\",\"purpose\":\"monochrome\"}]}",
    ]
    for index, seed in enumerate(icons_seeds):
        write_seed(icons, f"seed-{index}.txt", seed.encode())

    form_seeds = [
        "Sign in\nEmail\nPassword",
        "Create account\nEmail\nNew password\nConfirm password",
        "Enter verification code\nCode",
        "Your username is alexmorgan27023",
        "Log in with tigardrew+trello@gmail.com",
        "\u0412\u0430\u0448 \u043b\u043e\u0433\u0438\u043d: alex_org",
        "\u0412\u0430\u0448 \u043a\u043e\u0434 \u043f\u043e\u0434\u0442\u0432\u0435\u0440\u0436\u0434\u0435\u043d\u0438\u044f \u043e\u0442\u043f\u0440\u0430\u0432\u043b\u0435\u043d \u043d\u0430 email: user@example.com",
        "Phone number\nPassword",
    ]
    for index, seed in enumerate(form_seeds):
        write_seed(corpus / "form", f"seed-{index}.txt", seed.encode())
    write_seed(corpus / "form", "structured-0.bin", b"\x00" + bytes(range(256)) + bytes(range(256)))

    print(f"seeded {root / 'corpus'}")


if __name__ == "__main__":
    main()
