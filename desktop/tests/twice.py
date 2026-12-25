import os
import pathlib
import subprocess
import sys
import tempfile
import time

ROUNDS = 5
START = 15.0
LEAVE = 1.0
LATE = "Another Tessera took the name first, its window is shown instead"


def alive(copies):
    return [copy for copy in copies if copy.poll() is None]


def run_round(binary, orders, env, folder):
    logs = [folder / f"{index}.log" for index in range(len(orders))]
    copies = [subprocess.Popen([binary, *order], env=env, stdout=log.open("w"), stderr=subprocess.STDOUT) for order, log in zip(orders, logs)]
    try:
        started = time.time()
        while len(alive(copies)) > 1:
            if time.time() - started > START:
                raise SystemExit(f"{orders}: {len(alive(copies))} copies still run after {START:.0f} s")
            time.sleep(0.02)
        time.sleep(LEAVE)
        left = alive(copies)
        if len(left) != 1:
            raise SystemExit(f"{orders}: {len(left)} copies are left instead of one")
        for order, copy, log in zip(orders, copies, logs):
            if copy is left[0]:
                continue
            if copy.returncode != 0:
                raise SystemExit(f"{order}: the late copy ended with {copy.returncode}:\n{log.read_text()}")
            if not order and "Cannot register" in log.read_text() and LATE not in log.read_text():
                raise SystemExit(f"the late copy a person started did not show the window of the first:\n{log.read_text()}")
    finally:
        for copy in alive(copies):
            copy.terminate()
        for copy in copies:
            copy.wait(timeout=10)


def main():
    if len(sys.argv) != 2:
        raise SystemExit("usage: twice.py <tessera-desktop binary>")
    if os.environ.get("TESSERA_ISOLATED") != "1" or not os.environ.get("DBUS_SESSION_BUS_ADDRESS"):
        raise SystemExit("run it through desktop/isolated.sh")
    binary = str(pathlib.Path(sys.argv[1]).resolve())
    with tempfile.TemporaryDirectory(prefix="tessera-twice-") as root:
        folder = pathlib.Path(root)
        env = {**os.environ, "TESSERA_SOCKET": str(folder / "missing.sock")}
        for _ in range(ROUNDS):
            for orders in ([[], ["--service"]], [["--service"], []], [[], []]):
                run_round(binary, orders, env, folder)
    print("two copies started together always leave one")


if __name__ == "__main__":
    main()
