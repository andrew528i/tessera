#!/usr/bin/env python3
import argparse
import glob
import json
import os
import shutil
import subprocess
import sys
from pathlib import Path

REPO = Path(__file__).resolve().parents[2]
FUZZ = REPO / "core" / "fuzz"
PROJECT = ("/core/src/", "/net/src/")


def find_llvm(value: str | None) -> Path:
    if value:
        return Path(value)
    env = os.environ.get("LLVM_PATH")
    if env:
        return Path(env)
    tool = shutil.which("llvm-profdata")
    if tool:
        return Path(tool).resolve().parent
    raise SystemExit("pass --llvm-path with llvm-profdata and llvm-cov")


def main() -> None:
    parser = argparse.ArgumentParser(description="Coverage over the fuzz corpora with llvm-cov.")
    parser.add_argument("targets", nargs="*", default=["backup", "form", "header", "import_bitwarden", "import_browsers", "import_keepass", "import_onepassword", "item", "merge", "site", "sync", "totp"])
    parser.add_argument("--llvm-path", default=None)
    parser.add_argument("--known", default=os.environ.get("SOAK_KNOWN", ""))
    args = parser.parse_args()
    llvm = find_llvm(args.llvm_path)
    root = Path(os.environ.get("TESSERA_FUZZ_DIR", os.path.expanduser("~/.local/share/tessera-fuzz")))
    out = root / "coverage"
    out.mkdir(parents=True, exist_ok=True)
    env = dict(os.environ)
    env["TESSERA_FUZZ_KNOWN"] = args.known
    results = {}
    for target in args.targets:
        curated = root / "corpus-coverage" / target
        corpus = curated if curated.exists() else root / "corpus" / target
        if not corpus.exists():
            print(f"skip {target}: no corpus at {corpus}", file=sys.stderr)
            continue
        log = out / f"{target}.log"
        with log.open("w") as handle:
            result = subprocess.run(
                ["cargo", "fuzz", "coverage", "-s", "none", "--llvm-path", str(llvm), target, str(corpus)],
                cwd=FUZZ, env=env, stdout=handle, stderr=subprocess.STDOUT,
            )
        if result.returncode != 0:
            print(f"failed {target}; see {log}", file=sys.stderr)
            continue
        profile = FUZZ / "coverage" / target / "coverage.profdata"
        binaries = glob.glob(str(FUZZ / "target" / "*" / "coverage" / "*" / "release" / target))
        if not profile.exists() or not binaries:
            print(f"missing coverage output for {target}", file=sys.stderr)
            continue
        exported = subprocess.run(
            [str(llvm / "llvm-cov"), "export", "-summary-only", "-instr-profile", str(profile), binaries[0]],
            capture_output=True, text=True,
        )
        if exported.returncode != 0:
            print(f"llvm-cov failed for {target}: {exported.stderr}", file=sys.stderr)
            continue
        files = json.loads(exported.stdout)["data"][0]["files"]
        project = [entry for entry in files if any(marker in entry["filename"] for marker in PROJECT)]
        lines = sum(entry["summary"]["lines"]["count"] for entry in project)
        covered = sum(entry["summary"]["lines"]["covered"] for entry in project)
        functions = sum(entry["summary"]["functions"]["count"] for entry in project)
        covered_functions = sum(entry["summary"]["functions"]["covered"] for entry in project)
        record = {
            "target": target,
            "corpus": str(corpus),
            "lines": lines,
            "covered_lines": covered,
            "functions": functions,
            "covered_functions": covered_functions,
            "files": {
                entry["filename"].split("/tessera-w5z/")[-1]: entry["summary"]["lines"]
                for entry in project
            },
        }
        results[target] = record
        (out / f"{target}.json").write_text(json.dumps(record, indent=2))
        percent = 100 * covered / lines if lines else 0
        function_percent = 100 * covered_functions / functions if functions else 0
        print(f"{target:20s} lines {covered}/{lines} ({percent:.1f}%) functions {covered_functions}/{functions} ({function_percent:.1f}%)")
    (out / "summary.json").write_text(json.dumps(results, indent=2))


if __name__ == "__main__":
    main()
