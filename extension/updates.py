#!/usr/bin/env python3
import hashlib
import json
import pathlib
import shutil
import sys
import urllib.parse
import zipfile

SIGNED = pathlib.Path(__file__).resolve().parent / "signed" / "tessera-firefox.xpi"


def main():
    if len(sys.argv) != 2:
        raise SystemExit("usage: updates.py FOLDER, writes the signed Firefox extension and the list Firefox reads its updates from")
    folder = pathlib.Path(sys.argv[1])
    with zipfile.ZipFile(SIGNED) as archive:
        manifest = json.loads(archive.read("manifest.json"))
    gecko = manifest["browser_specific_settings"]["gecko"]
    if "update_url" not in gecko:
        print(f"the signed extension {manifest['version']} names no update address, nothing is written")
        return
    name = f"tessera-firefox-{manifest['version']}.xpi"
    update = {
        "version": manifest["version"],
        "update_link": urllib.parse.urljoin(gecko["update_url"], name),
        "update_hash": f"sha256:{hashlib.sha256(SIGNED.read_bytes()).hexdigest()}",
        "browser_specific_settings": {"gecko": {"strict_min_version": gecko["strict_min_version"]}},
    }
    shutil.copyfile(SIGNED, folder / name)
    listed = pathlib.PurePosixPath(urllib.parse.urlsplit(gecko["update_url"]).path).name
    (folder / listed).write_text(json.dumps({"addons": {gecko["id"]: {"updates": [update]}}}, indent=2) + "\n")
    print(f"{listed} offers {name}")


if __name__ == "__main__":
    main()
