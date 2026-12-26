#!/usr/bin/env python3
import argparse
import concurrent.futures
import datetime
import fcntl
import json
import os
import shutil
import subprocess
import sys
import time
from pathlib import Path

REPO = Path(__file__).resolve().parents[2]
FUZZ = REPO / "core" / "fuzz"
TARGETS = [
    "sync", "merge", "header", "item", "backup",
    "import_keepass", "import_bitwarden", "import_onepassword", "import_browsers",
    "totp", "site", "form", "icons",
]
LIMITS = {
    "sync": {"max_len": 131072, "timeout": 10, "rss": 1024},
    "merge": {"max_len": 65536, "timeout": 5, "rss": 1024},
    "header": {"max_len": 8192, "timeout": 5, "rss": 512},
    "item": {"max_len": 65536, "timeout": 10, "rss": 1024},
    "backup": {"max_len": 65536, "timeout": 10, "rss": 1024},
    "import_keepass": {"max_len": 1048576, "timeout": 10, "rss": 1024, "sanitizer": "none"},
    "import_bitwarden": {"max_len": 1048576, "timeout": 10, "rss": 1024},
    "import_onepassword": {"max_len": 1048576, "timeout": 10, "rss": 1024},
    "import_browsers": {"max_len": 1048576, "timeout": 30, "rss": 1024},
    "totp": {"max_len": 8192, "timeout": 5, "rss": 512},
    "site": {"max_len": 4096, "timeout": 5, "rss": 512},
    "form": {"max_len": 16384, "timeout": 5, "rss": 512},
    "icons": {"max_len": 131072, "timeout": 5, "rss": 1024},
}


def nightly_ready() -> bool:
    probe = subprocess.run(
        ["bash", "-lc", "cargo fuzz --version >/dev/null 2>&1 && rustc --version | grep -q nightly"],
        cwd=REPO,
        stdout=subprocess.DEVNULL,
        stderr=subprocess.DEVNULL,
    )
    return probe.returncode == 0


def stop_deadline(value: str | None) -> float | None:
    if not value:
        return None
    now = datetime.datetime.now()
    hour, minute = [int(part) for part in value.split(":", 1)]
    target = now.replace(hour=hour, minute=minute, second=0, microsecond=0)
    if target <= now:
        target += datetime.timedelta(days=1)
    return target.timestamp()


def run_target(target: str, budget: int, deadline: float | None, root: Path, run_dir: Path, env: dict, prefix: list[str]) -> dict:
    limit = LIMITS[target]
    target_corpus = root / "corpus" / target
    target_artifacts = root / "artifacts" / target
    target_corpus.mkdir(parents=True, exist_ok=True)
    target_artifacts.mkdir(parents=True, exist_ok=True)
    dictionary = FUZZ / "dictionaries" / f"{target}.dict"
    log_path = run_dir / f"{target}.log"
    began = time.monotonic()
    starts = 0
    runs = []
    with log_path.open("w") as log:
        while budget > 0:
            remaining = budget
            if deadline is not None:
                remaining = min(remaining, int(deadline - time.time()))
            if remaining <= 0:
                break
            command = [
                *prefix, "cargo", "fuzz", "run", *(["-s", limit["sanitizer"]] if "sanitizer" in limit else []), target, str(target_corpus), "--",
                f"-dict={dictionary}",
                f"-max_total_time={remaining}",
                f"-timeout={limit['timeout']}",
                f"-rss_limit_mb={limit['rss']}",
                f"-max_len={limit['max_len']}",
                f"-artifact_prefix={target_artifacts}/",
                "-print_final_stats=1",
            ]
            started = time.monotonic()
            result = subprocess.run(command, cwd=FUZZ, env=env, stdout=log, stderr=subprocess.STDOUT)
            elapsed = time.monotonic() - started
            starts += 1
            runs.append({"returncode": result.returncode, "seconds": round(elapsed, 1)})
            log.write(f"\n=== {target} exited with {result.returncode} after {elapsed:.1f}s ===\n")
            log.flush()
            budget -= max(1, int(round(elapsed)))
            if result.returncode == 0:
                break
            if elapsed < 2 and starts >= 3:
                break
    return {
        "target": target,
        "seconds": round(time.monotonic() - began, 1),
        "starts": starts,
        "runs": runs,
        "artifacts": sorted(path.name for path in target_artifacts.iterdir()),
        "log": str(log_path),
    }


def main() -> None:
    if not nightly_ready():
        command = ["nix", "develop", str(REPO) + "#fuzz", "-c", sys.executable, str(Path(__file__).resolve()), *sys.argv[1:]]
        os.execvp(command[0], command)

    parser = argparse.ArgumentParser(description="Run the Tessera fuzz targets under the lock, with a stop time.")
    parser.add_argument("--seconds", type=int, default=int(os.environ.get("SOAK_SECONDS", "1800")), help="budget per target")
    parser.add_argument("--stop", default=os.environ.get("SOAK_UNTIL"), help="wall clock stop time, HH:MM")
    parser.add_argument("--jobs", type=int, default=int(os.environ.get("SOAK_JOBS", "1")))
    parser.add_argument("--cpus", default=os.environ.get("FUZZ_CPUS", "0-3"))
    parser.add_argument("--targets", default=",".join(TARGETS))
    parser.add_argument("--known", default=os.environ.get("SOAK_KNOWN", ""))
    parser.add_argument("--no-build", action="store_true")
    args = parser.parse_args()

    root = Path(os.environ.get("TESSERA_FUZZ_DIR", os.path.expanduser("~/.local/share/tessera-fuzz")))
    corpus = root / "corpus"
    artifacts = root / "artifacts"
    reports = root / "reports"
    run_dir = reports / datetime.datetime.now().strftime("%Y%m%d-%H%M%S")
    for path in (corpus, artifacts, run_dir):
        path.mkdir(parents=True, exist_ok=True)

    deadline = stop_deadline(args.stop)
    selected = [target for target in args.targets.split(",") if target]
    unknown = [target for target in selected if target not in LIMITS]
    if unknown:
        raise SystemExit(f"unknown targets: {unknown}")

    os.nice(19)
    cpus = set()
    for part in args.cpus.split(","):
        if "-" in part:
            start, end = [int(value) for value in part.split("-", 1)]
            cpus.update(range(start, end + 1))
        else:
            cpus.add(int(part))
    try:
        os.sched_setaffinity(0, cpus)
    except (AttributeError, OSError):
        pass

    lock = open("/tmp/tessera-heavy.lock", "a")
    fcntl.flock(lock, fcntl.LOCK_EX)
    ionice = shutil.which("ionice")
    prefix = [ionice, "-c3"] if ionice else []
    env = dict(os.environ)
    env["CARGO_BUILD_JOBS"] = "4"
    env["TESSERA_FUZZ_DIR"] = str(root)
    env["TESSERA_FUZZ_KNOWN"] = args.known
    asan = [part for part in env.get("ASAN_OPTIONS", "").split(":") if part and not part.startswith("quarantine_size_mb=")]
    asan.append("quarantine_size_mb=64")
    env["ASAN_OPTIONS"] = ":".join(asan)

    subprocess.run([sys.executable, str(FUZZ / "seed.py")], cwd=REPO, env=env, check=True)
    build_log = run_dir / "build.log"
    unbuilt = []
    if not args.no_build:
        with build_log.open("w") as log:
            for target in selected:
                sanitizer = LIMITS[target].get("sanitizer")
                result = subprocess.run(
                    [*prefix, "cargo", "fuzz", "build", *(["-s", sanitizer] if sanitizer else []), target],
                    cwd=FUZZ, env=env, stdout=log, stderr=subprocess.STDOUT,
                )
                if result.returncode != 0:
                    sys.stderr.write(f"build failed for {target}; see {build_log}\n")
                    unbuilt.append(target)
        selected = [target for target in selected if target not in unbuilt]

    summary = []
    with concurrent.futures.ThreadPoolExecutor(max_workers=max(1, args.jobs)) as pool:
        futures = {}
        for target in selected:
            budget = args.seconds
            if deadline is not None:
                budget = min(budget, max(0, int(deadline - time.time())))
            futures[pool.submit(run_target, target, budget, deadline, root, run_dir, env, prefix)] = target
        for future in concurrent.futures.as_completed(futures):
            result = future.result()
            summary.append(result)
            print(json.dumps(result), flush=True)
    summary.sort(key=lambda entry: TARGETS.index(entry["target"]))
    (run_dir / "summary.json").write_text(json.dumps(summary, indent=2))
    print(json.dumps({"run_dir": str(run_dir), "unbuilt": unbuilt, "summary": summary}, indent=2))
    idle = [entry["target"] for entry in summary if not entry["runs"]]
    if unbuilt or idle or not summary or any(run["returncode"] for entry in summary for run in entry["runs"]):
        sys.stderr.write(f"the fuzz soak failed: not built {unbuilt}, never ran {idle}, see {run_dir}\n")
        raise SystemExit(1)


if __name__ == "__main__":
    main()
