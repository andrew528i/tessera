<p align="center">
  <img src="docs/logo.svg" width="88" alt="Tessera">
</p>

<h1 align="center">Tessera</h1>

<p align="center">
  A password manager that keeps your vault on your own devices and syncs them directly.<br>
  Post-quantum cryptography end to end. No account or cloud needed.
</p>

<p align="center">
  <img src="https://img.shields.io/badge/Android-13%2B-3D8BFD" alt="Android 13 and newer">
  <img src="https://img.shields.io/badge/Linux-NixOS%20%C2%B7%20Wayland%20%C2%B7%20X11-3D8BFD" alt="Linux">
  <img src="https://img.shields.io/badge/crypto-ML--KEM--1024%20%C2%B7%20ML--DSA--87-6FC28B" alt="Post-quantum">
  <img src="https://img.shields.io/badge/license-MIT%20%C2%B7%20GPL--3.0-8C919A" alt="License">
</p>

<p align="center">
  <img src="docs/images/hero.png" width="100%" alt="Tessera: saving a login, autofill in Chrome, a live 2FA code, the vault, a bank card, a strong password for a new account and the devices list">
</p>

<p align="center">
  <img src="docs/images/every-day.png" width="24%" alt="The vault list with real website icons and groups">
  <img src="docs/images/autofill.png" width="24%" alt="Logins offered under the username field in Chrome">
  <img src="docs/images/save.png" width="24%" alt="Tessera's save sheet offering to update a saved login with a new password">
  <img src="docs/images/select.png" width="24%" alt="Several entries selected with actions to move them to a group or the trash">
</p>

<p align="center">
  <img src="docs/images/import.png" width="24%" alt="Import preview comparing an entry in Tessera and in the file, with its earlier versions">
  <img src="docs/images/light.png" width="24%" alt="The vault in the light theme">
  <img src="docs/images/settings.png" width="24%" alt="Settings with the lock, appearance and import and export rows">
</p>

## Install

- **Android 13 and newer:** join the closed test on Google Play (the `play` build), or install the `full` APK built from this repository. The two builds differ only in SMS and mail codes, which are `full` only: see [Android](docs/android.md).
- **Linux Desktop:** add the flake to NixOS and enable the daemon; Tessera Desktop comes as a Home Manager module:

```nix
inputs.tessera.url = "github:andrew528i/tessera";
services.tessera.enable = true;
services.tessera.owner = "alex";
programs.tessera-desktop.enable = true;
```

- **Command line and terminal UI:**

```sh
tessera init
tessera add --title GitHub --username alex --url github.com --generate
tessera tui
```

- **Firefox and Brave:** a first version of the browser extension fills saved logins and cards on websites, paired with Tessera Desktop: see [Browser extension](docs/browser.md).

Full instructions for each platform are in [Computer](docs/desktop.md) and [Android](docs/android.md).

## Features

- Autofill in apps and browsers, a strong password on every sign-up, save prompts for logins and Wi-Fi passwords, passkeys through Credential Manager
- Logins, notes (Markdown with headings, lists, checklists, tables and links), cards, TOTP codes, groups, multi-select, History, Trash, password check and a password generator
- Search goes through note bodies on the phone and the computer and forgives typos and skipped letters in a title; protected notes are never searched
- Encrypted backups, import from other password managers with a review before anything changes and source logos on every list
- Sync directly between your devices, with post-quantum cryptography end to end; a locked device still relays encrypted changes
- Tessera Desktop on KDE Plasma, GNOME and X11 desktops such as Cinnamon: one shortcut opens a quick window that types the username, password or code into the app you were in, under any of your keyboard layouts
- Light and dark themes, one lock setting for every surface, nine interface languages
- Any number of hidden spaces: each has its own password and opens a separate set of entries inside the same vault; long-press the Settings title (press and hold on Desktop) to create or delete one
- A browser extension for Firefox and Brave on Linux: logins and cards from a menu in the field or the toolbar, two-step sign-ins, paired with Tessera Desktop

## Documentation

- [Features](docs/features.md)
- [Security and threat model](docs/security.md)
- [Sync and devices](docs/sync.md)
- [Import and backups](docs/import.md)
- [Android](docs/android.md)
- [Computer: daemon, command line and Tessera Desktop](docs/desktop.md)
- [Browser extension for Firefox and Brave](docs/browser.md)
- [Hidden space](docs/hidden-space.md)
- [Building and testing](docs/building.md)
- [Contributing](docs/contributing.md)
- [Privacy policy](PRIVACY.md) and [security reports](SECURITY.md)

## License

The core, the daemon, the command line and the Android app are released under the [MIT license](LICENSE). Tessera Desktop is released under the [GNU GPL 3.0 or later](desktop/LICENSE).

Passphrases are made from the [EFF large wordlist](https://www.eff.org/dice) by the Electronic Frontier Foundation, used under [CC BY 3.0](https://creativecommons.org/licenses/by/3.0/us/).
