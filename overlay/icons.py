import json
import os
import re
import time
import urllib.parse
import urllib.request
from pathlib import Path

from PyQt6.QtCore import QBuffer, QByteArray, QIODevice, QRectF, QUrl, Qt
from PyQt6.QtGui import QImage, QImageReader, QPainter, QPainterPath
from PyQt6.QtSvg import QSvgRenderer

MAX_BYTES = 512 * 1024
SMALLEST = 16
SHARP = 64
SMALL_SHARE = 0.6
DRAWN_SIZE = 256
STORED_SIZE = 128
CORNER = 0.28
RETRY_SECONDS = 7 * 24 * 60 * 60
TIMEOUT = 5
RULES = "3"
AGENT = {"User-Agent": "Mozilla/5.0 (X11; Linux x86_64) Tessera"}
HOST = re.compile(r"^[a-z0-9-]+(\.[a-z0-9-]+)+$")
LINK = re.compile(r"<link\b[^>]*>", re.IGNORECASE)
META = re.compile(r"<meta\b[^>]*>", re.IGNORECASE)
PICTURES = ["msapplication-tileimage", "image", "og:image"]


def attribute(tag, name):
    found = re.search(rf"\b{name}\s*=\s*(?:\"([^\"]*)\"|'([^']*)'|([^\s>]+))", tag, re.IGNORECASE)
    return next((value for value in found.groups() if value), None) if found else None


def resolve(href, base):
    href = (href or "").strip()
    if not href or href.lower().startswith("data:"):
        return None
    address = urllib.parse.urljoin(base, href)
    return address if address.startswith("https://") else None


def largest_size(sizes):
    return max((int(size.split("x", 1)[0]) for size in (sizes or "").lower().split() if size.split("x", 1)[0].isdigit()), default=0)


def declared_icons(html, page):
    declared = []
    for tag in LINK.findall(html):
        rel = (attribute(tag, "rel") or "").lower().split()
        apple = any(word.startswith("apple-touch-icon") for word in rel)
        address = resolve(attribute(tag, "href"), page)
        if (apple or "icon" in rel) and address:
            declared.append((not apple, -largest_size(attribute(tag, "sizes")), address))
    shown = []
    for tag in META.findall(html):
        kind = (attribute(tag, "name") or attribute(tag, "itemprop") or attribute(tag, "property") or "").lower()
        address = resolve(attribute(tag, "content"), page)
        if kind in PICTURES and address:
            shown.append((PICTURES.index(kind), address))
    ordered = [address for _, _, address in sorted(declared, key=lambda item: item[:2])] + [address for _, address in sorted(shown, key=lambda item: item[0])]
    return list(dict.fromkeys(ordered))


def manifest_url(html, page):
    for tag in LINK.findall(html):
        if "manifest" in (attribute(tag, "rel") or "").lower().split():
            return resolve(attribute(tag, "href"), page)
    return None


def manifest_icons(text, manifest):
    try:
        icons = json.loads(text).get("icons") or []
    except (ValueError, AttributeError):
        return []
    found = []
    for icon in icons:
        if not isinstance(icon, dict) or "monochrome" in str(icon.get("purpose", "")).lower():
            continue
        address = resolve(str(icon.get("src", "")), manifest)
        if address:
            found.append((-largest_size(str(icon.get("sizes", ""))), address))
    return list(dict.fromkeys(address for _, address in sorted(found, key=lambda item: item[0])))


def square(image):
    return image.width() * 5 >= image.height() * 4 and image.height() * 5 >= image.width() * 4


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

    def sharpness(self, host):
        path = self._file(host, "png")
        if not host or not path.exists():
            return 0
        text = QImage(str(path)).text("Quality")
        return int(text) if text.isdigit() else 0

    def wanted(self, host):
        if not host or self._file(host, "png").exists():
            return False
        self._file(host, "none").unlink(missing_ok=True)
        missing = self._file(host, "missing")
        if not missing.exists() or time.time() - missing.stat().st_mtime >= RETRY_SECONDS:
            return True
        return missing.read_text(errors="replace") != RULES

    def candidates(self, host):
        base = ".".join(host.split(".")[-2:])
        tried = set()
        for name in dict.fromkeys((host, base)):
            html, page, hosts = self._page(f"https://{name}/") or (None, "", [])
            declared = declared_icons(html, page) if html else []
            manifest = manifest_url(html, page) if html else None
            listed = manifest_icons(self._text(manifest), manifest) if manifest else []
            fixed = [
                f"https://{visited}/{icon}"
                for visited in dict.fromkeys([name, *hosts])
                for icon in ("apple-touch-icon.png", "apple-touch-icon-precomposed.png", "favicon.svg", "favicon.ico")
            ]
            for address in declared + listed + fixed:
                if address not in tried:
                    tried.add(address)
                    yield address

    def fetch(self, host):
        try:
            self.directory.mkdir(parents=True, exist_ok=True, mode=0o700)
            best = None
            for address in self.candidates(host):
                image = self._download(address)
                if image is None:
                    continue
                if best is None or quality(image) > quality(best):
                    best = image
                if quality(best) >= STORED_SIZE:
                    break
            if best is not None:
                return self._store(host, best)
            self._file(host, "missing").write_text(RULES)
        except OSError:
            pass
        return ""

    def _store(self, host, image):
        temporary = self._file(host, "tmp")
        stored = rounded(image)
        stored.setText("Quality", str(quality(image)))
        if stored.save(str(temporary), "PNG"):
            temporary.replace(self._file(host, "png"))
            self._file(host, "missing").unlink(missing_ok=True)
            return self.cached(host)
        return ""

    @staticmethod
    def _page(address):
        hops = Hops()
        try:
            with urllib.request.build_opener(hops).open(urllib.request.Request(address, headers=AGENT), timeout=TIMEOUT) as response:
                html = response.read(MAX_BYTES).decode("utf-8", "replace") if response.status == 200 else None
                return html, response.url, hops.hosts
        except (OSError, ValueError):
            return (None, address, hops.hosts) if hops.hosts else None

    @staticmethod
    def _text(address):
        try:
            with urllib.request.urlopen(urllib.request.Request(address, headers=AGENT), timeout=TIMEOUT) as response:
                return response.read(MAX_BYTES).decode("utf-8", "replace") if response.status == 200 else ""
        except (OSError, ValueError):
            return ""

    @staticmethod
    def _download(address):
        request = urllib.request.Request(address, headers=AGENT)
        try:
            with urllib.request.urlopen(request, timeout=TIMEOUT) as response:
                if response.status != 200:
                    return None
                data = response.read(MAX_BYTES + 1)
        except (OSError, ValueError):
            return None
        if len(data) > MAX_BYTES:
            return None
        head = data[:512].decode("utf-8", "replace").lstrip()
        if head.startswith("<svg") or (head.startswith("<?xml") and "<svg" in head):
            return drawn(data)
        image = largest(data)
        if image is None or image.isNull() or image.width() < SMALLEST or image.height() < SMALLEST or not square(image):
            return None
        return image


class Hops(urllib.request.HTTPRedirectHandler):
    def __init__(self):
        super().__init__()
        self.hosts = []

    def redirect_request(self, request, response, code, message, headers, address):
        if not address.startswith("https://"):
            return None
        self.hosts.append(urllib.parse.urlsplit(address).hostname or "")
        return super().redirect_request(request, response, code, message, headers, address)


def largest(data):
    buffer = QBuffer()
    buffer.setData(QByteArray(data))
    buffer.open(QIODevice.OpenModeFlag.ReadOnly)
    reader = QImageReader(buffer)
    best = None
    for index in range(max(reader.imageCount(), 1)):
        if index and not reader.jumpToImage(index):
            break
        image = reader.read()
        if not image.isNull() and (best is None or quality(image) > quality(best)):
            best = image
    return best


def quality(image):
    return min(image.width(), image.height())


def drawn(data):
    renderer = QSvgRenderer(QByteArray(data))
    if not renderer.isValid():
        return None
    image = QImage(DRAWN_SIZE, DRAWN_SIZE, QImage.Format.Format_ARGB32_Premultiplied)
    image.fill(Qt.GlobalColor.transparent)
    painter = QPainter(image)
    renderer.render(painter, QRectF(0, 0, DRAWN_SIZE, DRAWN_SIZE))
    painter.end()
    return image


def rounded(image):
    room = STORED_SIZE if quality(image) >= SHARP else int(STORED_SIZE * SMALL_SHARE)
    scaled = image.scaled(room, room, Qt.AspectRatioMode.KeepAspectRatio, Qt.TransformationMode.SmoothTransformation)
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
