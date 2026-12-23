#!/usr/bin/env python3
import pathlib
import re
import sys

root = pathlib.Path(__file__).resolve().parents[2]
palette = set(re.findall(r"#[0-9a-f]{6}\b", (root / "desktop/qml/TesseraPalette.qml").read_text().lower()))
foreign = []
for name in ("extension/browser/tessera.css", "extension/browser/content.js", "extension/browser/ui.js"):
    for colour in sorted(set(re.findall(r"#[0-9a-fA-F]{6}\b", (root / name).read_text()))):
        if colour.lower() not in palette:
            foreign.append(f"{name}: {colour} is not a Tessera Desktop palette colour")
print("\n".join(foreign) or "every colour comes from the app's palette")
sys.exit(1 if foreign else 0)
