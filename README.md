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
  <img src="docs/images/hero.png" width="100%" alt="Tessera on three phones: a bank card with its billing address, the vault with website icons, and a GitHub login offered under the username field in Chrome">
</p>

## On the phone

<table>
  <tr>
    <td align="center" width="25%"><img src="docs/images/every-day.png" alt="The vault list with website icons, tags and groups"><br><sub>Every login in one place</sub></td>
    <td align="center" width="25%"><img src="docs/images/autofill.png" alt="A GitHub login offered under the username field in Chrome"><br><sub>Fills logins in apps and browsers</sub></td>
    <td align="center" width="25%"><img src="docs/images/card.png" alt="A Visa card with its billing address"><br><sub>Cards fill checkout forms</sub></td>
    <td align="center" width="25%"><img src="docs/images/codes.png" alt="A GitHub login with a live one-time code"><br><sub>Two-factor codes built in</sub></td>
  </tr>
  <tr>
    <td align="center" width="25%"><img src="docs/images/note.png" alt="A Markdown note with a ticked checklist and a table"><br><sub>Markdown notes with checklists</sub></td>
    <td align="center" width="25%"><img src="docs/images/wifi.png" alt="Tessera saying it saved the password of a Wi-Fi network typed in Android Settings"><br><sub>Saves Wi-Fi passwords</sub></td>
    <td align="center" width="25%"><img src="docs/images/devices.png" alt="The devices of the vault with their version and last sync"><br><sub>Your devices, synced directly</sub></td>
    <td align="center" width="25%"><img src="docs/images/welcome.png" alt="The welcome screen: create a vault, move from another password manager or join another device"><br><sub>No account to create</sub></td>
  </tr>
</table>

## On the computer

<table>
  <tr>
    <td align="center" width="56%"><img src="docs/images/desktop-main.png" alt="Tessera Desktop: the vault with website icons and a GitHub login with its live one-time code"><br><sub>The same vault on Linux</sub></td>
    <td align="center" width="44%"><img src="docs/images/desktop-quick.png" alt="The quick window over the desktop, searching the vault"><br><sub>One shortcut finds and types a login</sub></td>
  </tr>
</table>

<table>
  <tr>
    <td align="center" width="36%"><img src="docs/images/desktop-card.png" alt="A Visa card and its billing address in Tessera Desktop"><br><sub>Cards with their billing address</sub></td>
    <td align="center" width="64%"><img src="docs/images/desktop-devices.png" alt="The devices of the vault with their version"><br><sub>Every device and its version</sub></td>
  </tr>
</table>

## In the browser

<p align="center">
  <img src="docs/images/extension-menu.png" width="70%" alt="Tessera's menu under the username field of the GitHub sign-in page, offering the saved login">
</p>

## Install

- **Android 13 and newer:** join the closed test on Google Play (the `play` build), or install the `full` APK from the [releases](https://github.com/andrew528i/tessera/releases). The two builds differ only in SMS and mail codes, which are `full` only: see [Android](docs/android.md).
- **Windows 10 and 11, macOS 13 and newer:** take the installer from the [releases](https://github.com/andrew528i/tessera/releases): see [Windows](docs/windows.md) and [Mac](docs/macos.md).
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

- Autofill in apps and browsers, only in real login, password, code and card fields; a strong password on every sign-up and save prompts for logins and Wi-Fi passwords
- Cards fill checkout forms with their billing address: first and last name, phone and country, and one tap to fill again when the form changes
- Logins, cards, Wi-Fi networks, notes in Markdown with checklists you tick, TOTP codes and passkeys through Credential Manager
- Groups, multi-select, History, Trash, a password check and a generator; search reads note text and forgives typos
- Sync directly between your devices with post-quantum cryptography; the device list shows each device's version and last sync
- Tessera Desktop on KDE Plasma, GNOME and X11 desktops such as Cinnamon: one shortcut opens a quick window that types your login into the app you were in, under any keyboard layout
- A browser extension for Firefox and Brave on Linux, paired with Tessera Desktop: logins and cards from a menu in the field, two-step sign-ins
- Any number of hidden spaces, each with its own password, on the phone and the computer; long-press the Settings title to manage them
- Encrypted backups and import from other password managers with a review first; light and dark themes, nine languages

## Documentation

- [Features](docs/features.md)
- [Security and threat model](docs/security.md)
- [Sync and devices](docs/sync.md)
- [Import and backups](docs/import.md)
- [Android](docs/android.md)
- [Computer: daemon, command line and Tessera Desktop](docs/desktop.md)
- [Tessera Desktop on a Mac](docs/macos.md)
- [Tessera Desktop on Windows](docs/windows.md)
- [Browser extension for Firefox and Brave](docs/browser.md)
- [Hidden space](docs/hidden-space.md)
- [Building and testing](docs/building.md)
- [Contributing](docs/contributing.md)
- [Privacy policy](PRIVACY.md) and [security reports](SECURITY.md)

## License

The core, the daemon, the command line and the Android app are released under the [MIT license](LICENSE). Tessera Desktop is released under the [GNU GPL 3.0 or later](desktop/LICENSE).

Passphrases are made from the [EFF large wordlist](https://www.eff.org/dice) by the Electronic Frontier Foundation, used under [CC BY 3.0](https://creativecommons.org/licenses/by/3.0/us/).
