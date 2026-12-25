# Building and testing

## Layout

```
core/      vault, entries, sync protocol, backups, cryptography, import
icons/     website icon fetching, quality and tile rendering
net/       TLS transport, identities, pairing invites
api/       socket protocol between the daemon and its clients
daemon/    tesserad: sync server, mDNS, push
cli/       tessera command line and terminal UI
ffi/       UniFFI bindings for the Android app
android/   the Android app (Kotlin, Jetpack Compose)
desktop/   Tessera Desktop for Linux (Rust, Qt Quick through CXX-Qt)
nix/       packages, NixOS and Home Manager modules, VM test
docs/      documentation pages
site/      the landing page
fastlane/  Google Play listing texts and images
```

The vault, the sync protocol, the cryptography and the form judgement for autofill live in `core/`. Clients present what the core decides.

## Development shells

Everything is declarative and built with Nix.

- Rust workspace and tools: `nix develop` at the repository root.
- Android: `cd android && nix develop` brings the Android SDK, the NDK and the Rust toolchain.
- Desktop: `nix build .#tessera-desktop` builds it and runs its checks.
- Fuzzing: `nix develop .#fuzz`.

## Android

```sh
cd android
nix develop
make build                    # full APK in app/build/outputs/apk/full/release, Play bundle in app/build/outputs/bundle/playRelease
make install PHONE=<address>  # installs the full APK, or plug the phone in over USB
make test                     # unit tests for both flavors
```

Signing material is never committed: `android/signing` (release and upload keystores and their passwords) and `android/google-services.json` are symlinked into a worktree, or provided through the Gradle properties `tessera.keystore`, `tessera.keystorePassword`, `tessera.uploadKeystore`, `tessera.uploadKeystorePassword` and `tessera.firebase`.

## Device tests

Device tests run on an emulator on the machine.

```sh
make -C android emulator                     # an Android 17 emulator for this worktree on a free port
make -C android emulator EMULATOR_API=33     # Android 13, the oldest supported version
make -C android check                        # the whole device suite
make -C android check TEST=VaultFlowTest     # one class
make -C android check SHARDS=2               # split over two emulators
```

`make emulator` starts a headless emulator (`-no-window`) from a shared read-only AVD, on a free console port, and records it in `android/.cache/emulator`, so several worktrees can run at the same time. `make emulator SHARDS=2` starts one per shard in `android/.cache/emulator-0` and `-1`; `make check SHARDS=2` runs the first-start flows on shard 0 and the rest on both in parallel. `make check TEST=Name` runs one class or one method in about a minute and a half. Every device test sets up its own state.

`make check` starts a local test hub on a free port, installs the debug builds on a freshly cleared emulator for the first-start flows, and then drives every screen: real autofill in a WebView and in apps, Credential Manager, passkeys, Wi-Fi saving from Settings, the hidden space, import review and the system file picker for backups.

## Desktop checks

Tessera Desktop runs on a real desktop session, so its checks are isolated from the live session:

```sh
make -C desktop test    # Rust unit and scenario tests
make -C desktop qml     # Qt Quick tests
make -C desktop margins # the margins of every screen, dialog and menu in four languages
make -C desktop e2e     # the real binary against the real daemon and a fixture vault
make -C desktop walk    # a longer exploratory UI walk
```

Every target goes through `desktop/isolated.sh`: its own `dbus-run-session`, private `HOME`, `XDG_CONFIG_HOME`, `XDG_DATA_HOME`, `XDG_CACHE_HOME` and `XDG_RUNTIME_DIR`, the live session variables unset, and Xvfb or `QT_QPA_PLATFORM=offscreen`. In test and debug builds the binary refuses to register portals, shortcuts, the tray watcher or the window script outside that isolation. Never run those tests against your live desktop session.

## Test suites

| Suite | Command |
| --- | --- |
| Rust workspace: core, net, api, daemon, cli, ffi, icons | `cargo test --workspace` |
| Browser extension: random chains, needs Node and npm | `nix develop -c make -C extension check`, `nix build .#checks.x86_64-linux.extension-scenario` |
| Tessera Desktop: Rust, translations, smoke, Qt Quick | `nix build .#tessera-desktop` |
| Tessera Desktop: the real binary end to end over AT-SPI | `nix build .#checks.x86_64-linux.desktop-e2e` |
| Tessera Desktop: the margins of every screen in four languages | `nix build .#checks.x86_64-linux.desktop-margins` |
| Android unit tests, both `full` and `play` | `make -C android test` |
| Android device tests on an emulator | `make -C android check` |
| NixOS VM with two computers syncing | `nix flake check` |

The core also carries scenario and fuzz suites: `core/tests/scenario.rs` walks random chains of vault actions and checks the model rules after every step, and `core/fuzz` holds the fuzz targets for untrusted input (import parsers, HTML and manifest icon parsing, TOTP links, sync). Soak runs are started with `make soak` (`SOAK_SECONDS`, `FUZZ_SECONDS`, `UI_WALK_SECONDS`, `STOP=<epoch>`), which runs the fuzz soak and then the random chains of the core, the browser extension and the desktop.

`make -C extension scenario` does the same for the browser extension: the real content script, worker, menu and popup run in jsdom on a clock of their own, against the real helper and daemon with a throwaway vault, and a plain model judges every step. A broken rule prints the shortest chain in plain words with its seed; `SCENARIO_SEED=<seed> SCENARIO_CHAINS=1` replays it, `SCENARIO_TRACE=1` adds every message. Chains that once found a bug stay in `extension/tests/scenario/saved.json`.

`make -C extension browsers BROWSER=firefox` (or `chromium`) walks such chains in the real browser, payment frames included, a few in a minute. It writes the helper's manifest into the home folder, so run it in a virtual machine or as a user of its own.

## Continuous integration

- `ci.yml` runs `nix flake check`, the Android unit tests in a Nix shell, and gitleaks over the history on every push to `master` and every pull request.
- `pages.yml` publishes `site/` together with the screenshots from `docs/images/` to GitHub Pages.

Before pushing any branch, run gitleaks yourself:

```sh
nix run nixpkgs#gitleaks -- git --exit-code 1 --log-opts=origin/master..HEAD
```

Never commit keys, tokens, keystores, recorded pages with third-party scripts, or signed-in API dumps. Recorded web pages in test fixtures are stripped to the `<head>` links and manifest the test needs.
