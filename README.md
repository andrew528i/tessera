<p align="center">
  <img src="docs/logo.svg" width="88" alt="Tessera">
</p>

<h1 align="center">Tessera</h1>

<p align="center">
  A password manager that keeps your vault on your own devices and syncs them directly.<br>
  No account, no cloud, post-quantum cryptography end to end.
</p>

<p align="center">
  <img src="https://img.shields.io/badge/Android-17-3D8BFD" alt="Android 17">
  <img src="https://img.shields.io/badge/Linux-NixOS%20%C2%B7%20KDE%20Plasma-3D8BFD" alt="Linux">
  <img src="https://img.shields.io/badge/crypto-ML--KEM--1024%20%C2%B7%20ML--DSA--87-6FC28B" alt="Post-quantum">
  <img src="https://img.shields.io/badge/license-MIT%20%C2%B7%20GPL--3.0-8C919A" alt="License">
</p>

<p align="center">
  <img src="docs/screenshots/vault.png" width="200" alt="Vault">
  <img src="docs/screenshots/autofill.png" width="200" alt="Autofill in Chrome">
  <img src="docs/screenshots/strong-password.png" width="200" alt="Strong password for a sign-up form">
  <img src="docs/screenshots/save-wifi.png" width="200" alt="Saving a Wi-Fi password">
</p>

## Why Tessera

- **Your devices are the vault.** Every phone and computer keeps a full encrypted copy and syncs with the others over your own network. There is no server to trust, breach or pay for, and any device can bring in a new one, even if all the others are gone.
- **Post-quantum by design.** Devices talk over TLS 1.3 with ML-KEM-1024 key exchange and ML-DSA-87 identities, and the list of devices is signed with ML-DSA-87. No RSA or elliptic curves anywhere in the protocol.
- **It fills things in for you.** Inline suggestions above the keyboard in apps and browsers, a strong password on every sign-up form, one tap to save new logins and Wi-Fi passwords, one-time codes from SMS, passkeys, and a desktop picker one shortcut away.
- **Nothing is lost.** Edits made on different devices at the same time merge field by field, older versions stay in each entry's history, deleted entries wait 30 days in the trash, and an encrypted backup brings everything back on a new phone.

## Features

**Phone (Android)**

- Autofill service with inline suggestions over the keyboard, for apps and for websites in Chrome, Vanadium and other browsers
- Strong password suggestion on sign-up and password-change forms, kept in a history until a login takes it, so a password is never lost halfway through a sign-up
- Save prompts for new and changed logins, and for Wi-Fi passwords typed in Settings, named after the network
- Passkeys and passwords for apps through Credential Manager
- One-time codes from SMS suggested above the keyboard for five minutes, never stored
- TOTP codes with a live countdown, attachments, cards, SSH keys and secure notes
- Tags computed on the fly (2FA, Passkey, Wi-Fi, App, Files, Note, Card, SSH key) with a filter that appears only while you search
- Sharp website icons fetched from the sites themselves, never through a third party
- Fingerprint unlock, lock on leaving the app, auto-lock, blurred recent-apps preview
- Quick Settings tile and home-screen widget for search without opening the app
- Battery friendly: no polling, a background fetch every few hours on Wi-Fi, optional push wake-ups

**Computer (Linux)**

- `tesserad`, a small daemon packaged as a NixOS module, with a hardened systemd sandbox
- `tessera`, a command line and a terminal UI for everything the phone can do
- An ssh-agent that offers the vault's SSH keys while a session is unlocked
- A compact overlay for KDE Plasma on Wayland: one shortcut opens it, it guesses the entry from the focused window, types the username, password or TOTP for you and shows all fields of any entry

**Sync and devices**

- A full mesh: every device syncs with every other one it can reach, found by its key over mDNS, without fixed host names
- Pairing by QR code or link, valid for five minutes and for one device
- Encrypted backups to a single file, restore on a fresh device, merge into a vault in use, and a reset that removes the device from the vault before erasing it

## Screenshots

**Getting started**

| | | | |
|:-:|:-:|:-:|:-:|
| <img src="docs/screenshots/welcome.png" width="190"> | <img src="docs/screenshots/create.png" width="190"> | <img src="docs/screenshots/join.png" width="190"> | <img src="docs/screenshots/restore.png" width="190"> |
| Start fresh, join or restore | A new vault on the phone | Join with a QR code or link | Bring back a backup |

**Every day**

| | | | |
|:-:|:-:|:-:|:-:|
| <img src="docs/screenshots/vault.png" width="190"> | <img src="docs/screenshots/tag-filter.png" width="190"> | <img src="docs/screenshots/entry.png" width="190"> | <img src="docs/screenshots/wifi-entry.png" width="190"> |
| Icons, tags and groups | Tag filter while searching | Entry with a live TOTP | A saved Wi-Fi network |

**Autofill**

| | | | |
|:-:|:-:|:-:|:-:|
| <img src="docs/screenshots/autofill.png" width="190"> | <img src="docs/screenshots/strong-password.png" width="190"> | <img src="docs/screenshots/save-login.png" width="190"> | <img src="docs/screenshots/save-wifi.png" width="190"> |
| Suggestion above the keyboard | Strong password on sign-up | Save a new login | Save a Wi-Fi password |

**Settings and devices**

| | | | |
|:-:|:-:|:-:|:-:|
| <img src="docs/screenshots/setup.png" width="190"> | <img src="docs/screenshots/settings.png" width="190"> | <img src="docs/screenshots/devices.png" width="190"> | <img src="docs/screenshots/reset.png" width="190"> |
| One-screen setup | Backup and reset | Devices of the vault | Leave and erase this phone |

**Desktop overlay**

<p>
  <img src="docs/screenshots/overlay-list.png" width="32%" alt="Overlay list">
  <img src="docs/screenshots/overlay-tags.png" width="32%" alt="Overlay search with tags">
  <img src="docs/screenshots/overlay-entry.png" width="32%" alt="Overlay entry">
</p>

## How it works

```mermaid
flowchart LR
    subgraph Phone
        A[Android app] --> F[Rust core via UniFFI]
    end
    subgraph Computer
        O[Overlay] --> D[tesserad]
        C[tessera CLI and TUI] --> D
        D --> R[Rust core]
    end
    F <-- "TLS 1.3, ML-KEM-1024, ML-DSA-87" --> D
    F <-- "same protocol" --> P[Other phones]
    D <-- "same protocol" --> L[Other computers]
```

- **One core everywhere.** The vault, the sync protocol and the cryptography live in one Rust workspace. The phone links it through UniFFI, the computer runs it as `tesserad`, and the CLI, TUI and overlay talk to the daemon over a Unix socket that only its owner can open.
- **Entries merge, they do not overwrite.** Each field carries a hybrid logical clock stamp, so concurrent edits on two devices merge field by field and settle without ping-pong. Version vectors decide what each side still lacks.
- **The device list is signed.** Adding, renaming and removing devices are statements signed with the vault's ML-DSA-87 key. Even a locked device can check them, and only someone who knows the master password can change who belongs to the vault.
- **A locked device still relays.** Phones fetch encrypted changes in the background without the master password and decrypt them on the next unlock.

## Security

| What | How |
| --- | --- |
| Master password | Argon2id, 256 MiB, 3 passes, 4 lanes, unwraps the vault keys |
| Entries and files | AES-256-GCM with keys derived through HKDF-SHA512, one key per purpose and key epoch |
| Device identity | ML-DSA-87 key pair per device, its fingerprint is the device's name on the network |
| Transport | TLS 1.3 only, ML-KEM-1024 key exchange, raw ML-DSA-87 public keys, AES-256-GCM |
| Device list | Statements signed with the vault's ML-DSA-87 key, a new key epoch on every password change |
| Backups | One file, Argon2id from the master password, AES-256-GCM over the whole content with the header as associated data |

What Tessera does not do:

- It cannot recover a forgotten master password. There is no reset link and no recovery key; keep the password, and a backup, somewhere safe.
- It does not hide that devices are syncing. Someone on your network can see that two devices talk and how much they exchange, never what.
- It cannot protect a device that is already compromised while the vault is unlocked on it.

Please report security issues privately, see [SECURITY.md](SECURITY.md).

## Getting started

### Phone

The app currently targets Android 17. Build and install it with the development shell, which brings the Android SDK, the NDK and the Rust toolchain:

```sh
cd android
nix develop
make build                    # signed release APK in app/build/outputs/apk/release
make install PHONE=<address>  # or plug the phone in over USB
```

On first start, create a new vault, join one from another device, or restore a backup. Then choose Tessera as the preferred service in Settings, Passwords, passkeys and accounts.

### Computer

Add the flake to your NixOS configuration:

```nix
{
  inputs.tessera.url = "github:andrew528i/tessera";

  outputs = { nixpkgs, tessera, ... }: {
    nixosConfigurations.desk = nixpkgs.lib.nixosSystem {
      modules = [
        tessera.nixosModules.default
        {
          services.tessera = {
            enable = true;
            owner = "alex";            # the only user who may talk to the daemon
            listen.enable = true;      # let phones and other computers sync with this one
            sshAgent = true;           # offer the vault's SSH keys while unlocked
          };
        }
      ];
    };
  };
}
```

Then start a vault or join one:

```sh
tessera init                  # a new vault on this computer
tessera pair '<link>'         # or join the vault of another device
tessera device add            # show a QR code for the next device
tessera add --title GitHub --username alex --url github.com --generate
tessera tui                   # browse and copy in the terminal
```

The overlay comes as a Home Manager module. Bind a global shortcut to `qdbus dev.panzer.tessera.Overlay /Overlay dev.panzer.tessera.Overlay.show`:

```nix
{
  imports = [ tessera.homeModules.default ];
  programs.tessera-overlay.enable = true;
}
```

### Backups and moving devices

- **Back up:** Settings, Export an encrypted backup on the phone, or `tessera export backup.tessera` on a computer. The file opens with the master password at the time of export.
- **Restore:** on a fresh phone choose Restore from a backup. The restored vault starts with that phone alone; add your other devices to it as usual.
- **Merge:** Settings, Import a backup, or `tessera import backup.tessera`, adds the entries of a backup to the vault in use. Entries already there are kept, newer edits win and exact copies are skipped.
- **Move a device to another vault:** back it up, reset it in Settings, join the other vault, and import the backup there.

## Development

```
core/      vault, entries, sync protocol, backups, cryptography
net/       TLS transport, identities, pairing invites
api/       socket protocol between the daemon and its clients
daemon/    tesserad: sync server, mDNS, push, ssh-agent
cli/       tessera command line and terminal UI
ffi/       UniFFI bindings for the Android app
android/   the Android app (Kotlin, Jetpack Compose)
overlay/   the KDE Plasma overlay (Python, Qt Quick)
nix/       packages, NixOS and Home Manager modules, VM test
```

Everything is tested, from the core to the screens:

| Suite | Command | Tests |
| --- | --- | --- |
| Rust workspace | `cargo test --workspace` | 138 |
| Overlay | `nix build .#tessera-overlay` | 152 |
| Android unit tests | `make -C android test` | 28 |
| Android device tests on an emulator | `make -C android check` | 27 |
| NixOS VM with several desktops | `nix flake check` | 1 |

`make check` runs a local test hub, starts the app on a freshly cleared emulator for the first-start flows, and then drives every screen, real autofill in a WebView and in apps, Credential Manager, passkeys, Wi-Fi saving from Settings and the system file picker for backups.

## Roadmap

- Android 11 and newer, and a release on Google Play
- An optional relay that keeps encrypted changes for devices that are never on the same network, without ever seeing a password
- Import from other password managers

## License

The core, the daemon, the command line and the Android app are released under the [MIT license](LICENSE). The overlay uses PyQt6 and is released under the [GNU GPL 3.0 or later](overlay/LICENSE).
