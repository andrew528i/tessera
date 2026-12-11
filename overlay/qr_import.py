import subprocess
import sys
import tempfile
from pathlib import Path

from PyQt6.QtCore import QCoreApplication
from PyQt6.QtDBus import QDBusConnection, QDBusInterface, QDBusMessage


class QrImportError(Exception):
    pass


def read_totp_uri(region=True):
    with tempfile.TemporaryDirectory(prefix="tessera-overlay-qr-") as directory:
        image = Path(directory) / "qr.png"
        captured = subprocess.run(
            [
                "spectacle", "--region" if region else "--fullscreen", "--background",
                "--nonotify", "--output", str(image),
            ],
            check=False,
        )
        if captured.returncode:
            raise QrImportError("Could not capture the QR code.")
        if not image.is_file() or image.stat().st_size == 0:
            if region:
                return None
            raise QrImportError("The screen capture is empty.")
        try:
            decoded = subprocess.run(
                ["zbarimg", "--quiet", "--oneshot", "--raw", str(image)],
                capture_output=True,
                text=True,
                check=False,
                timeout=30,
            )
        except subprocess.TimeoutExpired as exc:
            raise QrImportError("QR decoding timed out.") from exc
        if decoded.returncode:
            location = "in the selected area" if region else "on the screen"
            raise QrImportError("No QR code was found " + location + ".")
        uri = decoded.stdout.strip()
        if not uri.lower().startswith("otpauth://totp/"):
            raise QrImportError("The QR code does not contain a TOTP configuration.")
        return uri


def notify(message):
    subprocess.run(["notify-send", "Tessera", message], check=False)


def main():
    QCoreApplication(sys.argv)
    try:
        uri = read_totp_uri()
    except QrImportError as exc:
        notify(str(exc))
        return 1
    if uri is None:
        return 0

    overlay = QDBusInterface(
        "dev.panzer.tessera.Overlay", "/Overlay", "dev.panzer.tessera.Overlay",
        QDBusConnection.sessionBus(),
    )
    if not overlay.isValid():
        notify("Could not connect to the Tessera overlay.")
        return 1
    reply = overlay.call("importTotp", uri)
    if reply.type() == QDBusMessage.MessageType.ErrorMessage:
        notify("Could not import TOTP: " + reply.errorMessage())
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())
