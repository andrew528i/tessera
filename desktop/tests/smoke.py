import os
import pathlib
import subprocess
import sys
import tempfile
import time

MARKERS = [
    "Cannot load the interface",
    "Cannot assign",
    "QQmlApplicationEngine failed",
    "TypeError",
    "ReferenceError",
    "is not a type",
]


def main():
    if len(sys.argv) != 2:
        raise SystemExit("usage: smoke.py <tessera-desktop binary>")
    binary = pathlib.Path(sys.argv[1]).resolve()
    if not binary.is_file():
        raise SystemExit(f"tessera-desktop binary not found: {binary}")
    with tempfile.TemporaryDirectory(prefix="tessera-smoke-") as root:
        base = pathlib.Path(root)
        home = base / "home"
        runtime = base / "run"
        for directory in [
            home / ".config",
            home / ".local" / "share",
            home / ".local" / "state",
            home / ".cache",
            runtime,
        ]:
            directory.mkdir(parents=True, exist_ok=True)
        os.chmod(runtime, 0o700)
        env = {
            "PATH": "/usr/bin:/bin",
            "HOME": str(home),
            "XDG_RUNTIME_DIR": str(runtime),
            "XDG_CONFIG_HOME": str(home / ".config"),
            "XDG_DATA_HOME": str(home / ".local" / "share"),
            "XDG_STATE_HOME": str(home / ".local" / "state"),
            "XDG_CACHE_HOME": str(home / ".cache"),
            "TESSERA_SOCKET": str(base / "missing.sock"),
            "QT_QPA_PLATFORM": "offscreen",
            "LANG": "C.UTF-8",
        }
        process = subprocess.Popen(
            [str(binary)],
            env=env,
            stdout=subprocess.PIPE,
            stderr=subprocess.PIPE,
            text=True,
        )
        deadline = time.time() + 3.0
        while time.time() < deadline:
            code = process.poll()
            if code is not None:
                _, error = process.communicate()
                raise SystemExit(f"tessera-desktop exited while loading Main.qml ({code}):\n{error}")
            time.sleep(0.05)
        process.terminate()
        try:
            _, error = process.communicate(timeout=3)
        except subprocess.TimeoutExpired:
            process.kill()
            _, error = process.communicate()
        for marker in MARKERS:
            if marker in error:
                raise SystemExit(f"Main.qml did not load cleanly ({marker}):\n{error}")
        print("tessera-desktop loaded Main.qml offscreen without a session bus")


if __name__ == "__main__":
    main()
