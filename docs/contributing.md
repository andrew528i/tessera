# Contributing

Tessera guards passwords, so correctness and calm screens matter more than the number of features. Contributions are welcome through GitHub issues and pull requests.

## Before you change code

- Read the surrounding code and match its style. No formatting sweeps, no drive-by renames.
- Shared logic belongs in the Rust core (`core/`). Android, Desktop and the command line only present what the core decides.
- Every user-facing string goes into all nine languages: English, Russian, German, Spanish, French, Italian, Japanese, Polish and Brazilian Portuguese. "Tessera" is never translated. Android strings live in `android/app/src/main/res/values*/`, Desktop translations in `desktop/translations/` with `python3 desktop/translations/check.py` to verify coverage.
- Keep screens calm and minimal: only what the task needs, nothing repeated, no technical details the user does not need. Every action that changes data tells the user what happened.

## Tests

- Add or update a test with every behaviour change. The layers and their commands are in [building.md](building.md).
- While working, run the classes you touch; run the affected full suite before opening a pull request. Desktop checks must go through `make -C desktop`, never against a live desktop session.
- The Nix packages run only deterministic tests (Rust unit and controller tests, QML tests), so installing or rebuilding never fails on a busy machine. The Desktop end-to-end test drives the real window over AT-SPI and lives in its own check: run `nix build .#checks.x86_64-linux.desktop-e2e` before you send Desktop changes and before every release.
- Qt 6.11 can crash in `QQuickDeliveryAgentPrivate::removeGrabber` when a window is destroyed together with a dialog that has been opened (seen in the QML tests after the change-password dialog; no matching Qt issue found, the closest is QTBUG-131370). The change-password dialog is therefore created when it opens and released once it has closed; build new dialogs with form fields the same way.
- Cover edge cases and long strings (German and Russian are the longest) on every screen you change.
- Recorded web pages in fixtures stay stripped to what the test needs. Never commit third-party scripts, tokens, keys or real personal data.

## Commits and pull requests

- One-line Conventional Commits (`feat(core): ...`, `fix(android): ...`, `docs: ...`), no body, no trailers.
- Keep a pull request focused: what changed and why, in a few plain sentences. Link the issue it closes.
- Run gitleaks over your branch before pushing: `nix run nixpkgs#gitleaks -- git --exit-code 1 --log-opts=origin/master..HEAD`.

## Documentation and translations

- Update the page under `docs/` that describes a feature when you change it. Text is accurate to the code, short, and keeps the phrase "no account or cloud needed".
- The product version lives in one place, `version` under `[workspace.package]` in the root `Cargo.toml`: the core, daemon, CLI, the Nix packages and the Android `versionName` read it, and Desktop shows it (`tessera-desktop --version`). `desktop/Cargo.toml` is a separate Cargo workspace, so it repeats the number; a Desktop test fails until both match. and every device publishes it in its signed profile. Bump it once per release; the Android `versionCode` in `android/app/build.gradle.kts` still goes up by one per Play upload. The protocol version (`APP_VERSION` in `core/src/members.rs`) is separate and changes only when devices need to understand something new.
- A release on GitHub: write `docs/releases/<version>.md` and push the commit to `build/release`. When Windows (x64 and ARM64) and macOS are built and tested, their files become a draft. Then run `.github/release-apk.sh APK COMMIT` with the signed `full` APK of the same commit and push what it prints: a job checks the sum, the certificate and the version, and adds the APK. Nothing is published by itself, and a new push to `build/release` starts the draft over.
- The Google Play texts in `fastlane/metadata/android/` describe the `play` build: never promise codes from SMS or notifications there. `changelogs/<versionCode>.txt` holds the release notes, at most 500 characters per language.
- The landing page in `site/` uses the screenshots in `docs/images/`.

## Security

Do not open a public issue for a vulnerability. Report it privately as [SECURITY.md](../SECURITY.md) describes.
