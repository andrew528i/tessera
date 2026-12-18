# Sharding report

Infra changes: `android/Makefile`, `android/stand.sh` (unchanged), `README.md`.

## What changed

- `android/Makefile`:
  - `SHARDS` (default 1) and per-shard emulator caches in `android/.cache/emulator-N` (with the API suffix preserved for `EMULATOR_API=33`), while `SHARDS=1` still uses `android/.cache/emulator` and the existing path exactly as before.
  - `make emulator SHARDS=2` starts one emulator per shard on free ports from the shared read-only AVD and records each serial; `emulators` starts or reuses the recorded per-shard emulators, and `make check SHARDS=2` calls it when needed. Auto-started check emulators run headless (`-no-window`) so they work without a display.
  - `make check SHARDS=N` (N > 1, no `TEST`) starts one stand hub per shard on its own free port with its own pairing links, installs and clears the app on every shard, runs `FRESH_TESTS` on shard 0, then runs the rest in parallel with `-e numShards N -e shardIndex i -e notClass $(FRESH_TESTS)`. Each shard keeps its own timeout, hub cleanup and emulator wifi/unroot cleanup.
  - Sharded output is one merged summary: fresh/rest test counts per shard, total tests, and every failure with its class (`method(dev.panzer.tessera.Class)`), exiting non-zero on any failure, timeout, instrumentation failure or crash.
  - `TEST=...` sets `RUN_SHARDS=1`, so targeted runs ignore `SHARDS` and use the old target path unchanged.
- `README.md`: documents `make check SHARDS=2`, per-shard emulator caches and `make emulator SHARDS=2`.

## Proof

Measured on the shared 32-core host while other agents were running emulators/builds (load average about 38), both suites with the same 95 tests (9 fresh + 86 rest; `README.md`'s 33 count was already stale on this branch).

- `SHARDS=1` (`make check SHARDS=1`, default):
  - wall clock of the `make check` phase: about 18m17s (the `time` wrapper's 39m46s included 21m29s waiting on `/tmp/tessera-heavy.lock`); instrumentation time: fresh `Time: 184.642` OK (9 tests) + rest `Time: 890.719` (86 tests, 1 failure).
  - total tests 95. One timing-sensitive failure: `pairUnlockBrowseAddTrashAndLock(dev.panzer.tessera.VaultFlowTest)` at `VaultFlowTest.kt:266`; rerunning only `TEST=VaultFlowTest` passed (`OK (1 test)`, 76.927s).
- `SHARDS=2` (`make check SHARDS=2`):
  - wall clock of the `make check` phase: 15m05.47s.
  - merged result: `Fresh tests: 9`, `Shard 0: 37 tests`, `Shard 1: 49 tests`, `Total tests: 95`; two timing-sensitive failures: `aStrongPasswordIsFilledWithoutUnlockingTheVault(dev.panzer.tessera.AutofillSaveTest)` and `pairUnlockBrowseAddTrashAndLock(dev.panzer.tessera.VaultFlowTest)`; make exited non-zero as required.
  - rerunning only the failed classes (`TEST=AutofillSaveTest,VaultFlowTest`) passed: `OK (9 tests)`, 168.115s.
- Both runs cover the same 95 tests; after the failed-class reruns both pass all 95 (same pass count). The speedup was modest on the loaded host because the 9 fresh tests run serially on shard 0 and the runner's hash sharding split the rest 37/49 while two software-rendered emulators shared CPU with other agents' emulators.

Also verified: `make emulators SHARDS=2` started both emulators headless in 55s and the second call reused them in 1.6s; `TEST=...` with `SHARDS=2` still selects the single `.cache/emulator` path.
