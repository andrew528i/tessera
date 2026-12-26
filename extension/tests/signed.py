import hashlib
import json
import pathlib
import sys
import zipfile

SHA256 = "908e83117174eb474e1bff9faf67b3d833ac68190ef38c1cbaa42795eb277a1c"
EXTENSION = pathlib.Path(__file__).resolve().parents[1]
SIGNED = EXTENSION / "signed" / "tessera-firefox.xpi"
SOURCE = EXTENSION / "browser"


def main():
    release = sys.argv[1:] == ["--release"]
    if not SIGNED.is_file():
        raise SystemExit(f"{SIGNED} is missing, a package without it cannot offer the extension")
    if hashlib.sha256(SIGNED.read_bytes()).hexdigest() != SHA256:
        raise SystemExit(f"{SIGNED} is not the file whose hash is written in this test")
    with zipfile.ZipFile(SIGNED) as archive:
        if not {"META-INF/mozilla.rsa", "META-INF/cose.sig"} & set(archive.namelist()):
            raise SystemExit(f"{SIGNED} carries no signature of Mozilla")
        names = [name for name in archive.namelist() if not name.endswith("/") and not name.startswith("META-INF/")]
        signed = {"manifest.firefox.json" if name == "manifest.json" else name: archive.read(name) for name in names}
    source = {path.relative_to(SOURCE).as_posix(): path.read_bytes() for path in SOURCE.rglob("*") if path.is_file() and path.name != "manifest.chromium.json"}
    old, new = (json.loads(files["manifest.firefox.json"])["version"] for files in (signed, source))
    if old != new:
        message = f"the signed extension is {old}, the source is {new}: sign it and replace {SIGNED.name}"
        if release:
            raise SystemExit(message)
        print(message)
        return
    different = sorted(name for name in signed.keys() | source.keys() if signed.get(name, b"").strip() != source.get(name, b"").strip())
    if different:
        raise SystemExit(f"these files differ from the signed extension {old}, raise the version and sign it: {', '.join(different)}")
    print(f"the signed extension {old} is made from this source")


if __name__ == "__main__":
    main()
