import os
import re
import time
import urllib.request
from pathlib import Path

from PyQt6.QtCore import QRectF, QUrl, Qt
from PyQt6.QtGui import QImage, QPainter, QPainterPath

MAX_BYTES = 512 * 1024
MIN_SIZE = 32
STORED_SIZE = 128
CORNER = 0.28
RETRY_SECONDS = 7 * 24 * 60 * 60
TIMEOUT = 5
HOST = re.compile(r"^[a-z0-9-]+(\.[a-z0-9-]+)+$")


def site(url):
    address = (url or "").strip().lower()
    if address.startswith("androidapp://"):
        return ""
    host = address.split("://", 1)[-1]
    host = re.split(r"[/?#:]", host, maxsplit=1)[0].removeprefix("www.")
    return host if HOST.match(host) else ""


class IconStore:
    def __init__(self, directory=None):
        cache = Path(os.environ.get("XDG_CACHE_HOME", Path.home() / ".cache"))
        self.directory = Path(directory) if directory else cache / "tessera-overlay" / "website-icons"

    def _file(self, host, suffix):
        return self.directory / f"{host}.{suffix}"

    def cached(self, host):
        path = self._file(host, "png")
        return QUrl.fromLocalFile(str(path)).toString() if host and path.exists() else ""

    def wanted(self, host):
        if not host or self._file(host, "png").exists():
            return False
        missing = self._file(host, "none")
        return not missing.exists() or time.time() - missing.stat().st_mtime >= RETRY_SECONDS

    def fetch(self, host):
        base = ".".join(host.split(".")[-2:])
        candidates = [
            f"https://{name}/{icon}"
            for name in dict.fromkeys((host, base))
            for icon in ("apple-touch-icon.png", "apple-touch-icon-precomposed.png", "favicon.ico")
        ]
        try:
            self.directory.mkdir(parents=True, exist_ok=True, mode=0o700)
            for address in candidates:
                image = self._download(address)
                if image is None:
                    continue
                temporary = self._file(host, "tmp")
                if rounded(image).save(str(temporary), "PNG"):
                    temporary.replace(self._file(host, "png"))
                    self._file(host, "none").unlink(missing_ok=True)
                    return self.cached(host)
            self._file(host, "none").write_text("")
        except OSError:
            pass
        return ""

    @staticmethod
    def _download(address):
        request = urllib.request.Request(address, headers={"User-Agent": "Mozilla/5.0 (X11; Linux x86_64) Tessera"})
        try:
            with urllib.request.urlopen(request, timeout=TIMEOUT) as response:
                if response.status != 200:
                    return None
                data = response.read(MAX_BYTES + 1)
        except (OSError, ValueError):
            return None
        if len(data) > MAX_BYTES:
            return None
        image = QImage.fromData(data)
        if image.isNull() or image.width() < MIN_SIZE or image.height() < MIN_SIZE:
            return None
        return image


def rounded(image):
    scaled = image.scaled(
        STORED_SIZE, STORED_SIZE, Qt.AspectRatioMode.KeepAspectRatio, Qt.TransformationMode.SmoothTransformation,
    )
    result = QImage(STORED_SIZE, STORED_SIZE, QImage.Format.Format_ARGB32_Premultiplied)
    result.fill(Qt.GlobalColor.transparent)
    outline = QPainterPath()
    outline.addRoundedRect(QRectF(0, 0, STORED_SIZE, STORED_SIZE), STORED_SIZE * CORNER, STORED_SIZE * CORNER)
    painter = QPainter(result)
    painter.setRenderHint(QPainter.RenderHint.Antialiasing)
    painter.setRenderHint(QPainter.RenderHint.SmoothPixmapTransform)
    painter.fillPath(outline, Qt.GlobalColor.white)
    painter.setCompositionMode(QPainter.CompositionMode.CompositionMode_SourceAtop)
    painter.drawImage((STORED_SIZE - scaled.width()) // 2, (STORED_SIZE - scaled.height()) // 2, scaled)
    painter.end()
    return result
