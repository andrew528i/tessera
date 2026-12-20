<p align="center">
  <img src="docs/logo.svg" width="88" alt="Tessera">
</p>

<h1 align="center">Tessera</h1>

<p align="center">
  A password manager that keeps your vault on your own devices and syncs them directly.<br>
  No account or cloud needed, post-quantum cryptography end to end.
</p>

<p align="center">
  <img src="https://img.shields.io/badge/Android-13%2B-3D8BFD" alt="Android 13 and newer">
  <img src="https://img.shields.io/badge/Linux-NixOS%20%C2%B7%20Wayland-3D8BFD" alt="Linux">
  <img src="https://img.shields.io/badge/crypto-ML--KEM--1024%20%C2%B7%20ML--DSA--87-6FC28B" alt="Post-quantum">
  <img src="https://img.shields.io/badge/license-MIT%20%C2%B7%20GPL--3.0-8C919A" alt="License">
</p>

<p align="center">
  <img src="docs/screenshots/hero.png" width="100%" alt="Tessera on a phone: an entry with a live 2FA code, autofill in Chrome, the vault, a strong password offered in the Discord app and an entry with its website icon">
</p>

## Why Tessera

- **Your devices are the vault.** Every phone and computer keeps a full encrypted copy and syncs with the others over your own network. Sync needs no server at all, and any device can bring in a new one, even if all the others are gone.
- **Post-quantum by design.** Devices talk over TLS 1.3 with ML-KEM-1024 key exchange and ML-DSA-87 identities, and the list of devices is signed with ML-DSA-87. No RSA or elliptic curves anywhere in the protocol.
- **It fills things in for you.** Suggestions right under the field or above the keyboard, in apps and browsers, a strong password on every sign-up form, one tap to save new logins and Wi-Fi passwords, one-time codes from SMS, passkeys, and a desktop picker one shortcut away.
- **Nothing is lost.** Edits made on different devices at the same time merge field by field, older versions stay in each entry's history, deleted entries wait 30 days in the trash, and an encrypted backup brings everything back on a new phone.

## Features

**Phone (Android)**

- Autofill for apps and websites in Chrome, Vanadium and other browsers, as a list under the field or as chips above the keyboard, whichever your keyboard supports
- Touch and hold an entry and slide to the field you need: in the vault list it is copied, in the autofill picker it goes into the field you came from, for sign-ins that ask for one thing per screen
- Strong password suggestion on sign-up and password-change forms, kept in a history until a login takes it, so a password is never lost halfway through a sign-up
- Save prompts for new and changed logins, and for Wi-Fi passwords typed in Settings, named after the network
- Passkeys and passwords for apps through Credential Manager on Android 14 and newer
- One-time codes from SMS suggested above the keyboard for five minutes, never stored (not in the Google Play build, see below)
- TOTP codes with a live countdown, secure notes, and cards that show their last four digits in the list and the number in groups of four
- Tags computed on the fly (2FA, Passkey, Wi-Fi, App, Note, Card) with a filter that appears only while you search
- Sharp website icons fetched from the sites themselves, never through a third party
- Fingerprint unlock, lock on leaving the app, auto-lock after a few idle minutes even while the app stays open, blurred recent-apps preview
- Quick Settings tile and home-screen widget for search without opening the app
- Battery friendly: no polling, a background fetch every few hours on Wi-Fi, optional push wake-ups

**Computer (Linux)**

- `tesserad`, a small daemon packaged as a NixOS module, with a hardened systemd sandbox
- `tessera`, a command line and a terminal UI for everything the phone can do
- Tessera Desktop, a compact window for Wayland desktops: one shortcut opens it, it types the username, password or TOTP for you, copies any field and shows every website of an entry with the same icons as the phone, and cards the same way the phone does. On KDE Plasma it also picks the entry from the focused window and stops typing if that window changes. Typing goes through the RemoteDesktop portal, which KDE Plasma and GNOME provide

**Sync and devices**

- A full mesh: every device syncs with every other one it can reach, found by its key over mDNS, without fixed host names
- Pairing by QR code or link, valid for five minutes and for one device
- Encrypted backups to a single file, restore on a fresh device, merge into a vault in use, and a reset of Tessera on a device that takes it out of the vault and clears only Tessera's own data

## Screenshots

**Getting started**

<img src="docs/screenshots/getting-started.png" width="100%" alt="Start a new vault, join one with a QR code, or restore a backup">

**Every day**

<img src="docs/screenshots/every-day.png" width="100%" alt="The vault with a field menu held open beside the finger, an entry with a live 2FA code, the password generator and a saved Wi-Fi network">

**Autofill**

<img src="docs/screenshots/autofill.png" width="100%" alt="Logins offered under the field in Chrome, a strong password offered in the Discord app, Wi-Fi passwords offered in Settings and a new Wi-Fi password saved">

**Settings and devices**

<img src="docs/screenshots/settings.png" width="100%" alt="One-screen setup, settings with backup and reset, the devices of the vault and the reset dialog">

**Tessera Desktop**

<img src="docs/screenshots/desktop.png" width="100%" alt="Tessera Desktop: a group of entries with icons and tags, a card with its last four digits, and the card opened with its number, expiry, CVV and PIN hidden">

## Hidden space

A second password can open a separate set of entries inside the same vault, described openly in [docs/hidden-space.md](docs/hidden-space.md). Nobody can prove from the file, sync traffic or the app that the second set exists: hidden entries are ordinary rows sealed with a hidden key, every vault carries chaff rows of the same shape, and the ordinary space ignores rows it cannot open without any warning. It protects against someone who forces the ordinary password; an expert with several old copies of the file and the ordinary password may see statistical hints, but never proof.

## How it works

```mermaid
flowchart LR
    subgraph Phone
        A[Android app] --> F[Rust core via UniFFI]
    end
    subgraph Computer
        O[Tessera Desktop] --> D[tesserad]
        C[tessera CLI and TUI] --> D
        D --> R[Rust core]
    end
    F <-- "TLS 1.3, ML-KEM-1024, ML-DSA-87" --> D
    F <-- "same protocol" --> P[Other phones]
    D <-- "same protocol" --> L[Other computers]
```

- **One core everywhere.** The vault, the sync protocol and the cryptography live in one Rust workspace. The phone links it through UniFFI, the computer runs it as `tesserad`, and the CLI, TUI and Tessera Desktop talk to the daemon over a Unix socket that only its owner can open.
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

The app runs on Android 13 and newer. It comes in two builds that differ in one thing:

- `full` reads one-time codes from incoming SMS. This is the APK you build yourself.
- `play` leaves SMS out, because Google Play only lets SMS apps read messages. Everything else is the same.

Build and install it with the development shell, which brings the Android SDK, the NDK and the Rust toolchain:

```sh
cd android
nix develop
make build                    # full APK in app/build/outputs/apk/full/release, Play bundle in app/build/outputs/bundle/playRelease
make install PHONE=<address>  # installs the full APK, or plug the phone in over USB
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

Tessera Desktop comes as a Home Manager module and shows up in the application menu. Bind a global shortcut to `tessera-desktop`: running it again shows the window of the copy that already runs. `tessera-desktop --scan-qr` adds a TOTP from a QR code you select on the screen.

```nix
{
  imports = [ tessera.homeModules.default ];
  programs.tessera-desktop.enable = true;
}
```

### Backups and moving devices

- **Back up:** Settings, Export on the phone, or `tessera export tessera-2026-01-31.tessera` on a computer. The file is encrypted with the master password you enter at export time; opening it on the phone starts the import flow, and on the desktop double-clicking it opens Tessera Desktop's import.
- **Restore:** on a fresh phone choose Restore from a backup. The restored vault starts with that phone alone; add your other devices to it as usual.
- **Merge:** Settings, Import a backup, or `tessera import tessera-2026-01-31.tessera`, adds the entries of a backup to the vault in use. Entries already there are kept, newer edits win and exact copies are skipped.
- **Move a device to another vault:** back it up, choose Reset Tessera in Settings, join the other vault, and import the backup there.

## Development

```
core/      vault, entries, sync protocol, backups, cryptography
net/       TLS transport, identities, pairing invites
api/       socket protocol between the daemon and its clients
daemon/    tesserad: sync server, mDNS, push, ssh-agent
cli/       tessera command line and terminal UI
ffi/       UniFFI bindings for the Android app
android/   the Android app (Kotlin, Jetpack Compose)
desktop/   Tessera Desktop for Linux (Rust, Qt Quick through CXX-Qt)
nix/       packages, NixOS and Home Manager modules, VM test
```

Everything is tested, from the core to the screens:

| Suite | Command | Tests |
| --- | --- | --- |
| Rust workspace | `cargo test --workspace` | 172 |
| Tessera Desktop, Rust and Qt Quick | `nix build .#tessera-desktop` | 164 |
| Android unit tests | `make -C android test` | 30 |
| Android device tests on an emulator | `make -C android check` | 33 |
| NixOS VM with several desktops | `nix flake check` | 1 |

`make check` runs a local test hub on a free port, starts the app on a freshly cleared emulator for the first-start flows, and then drives every screen, real autofill in a WebView and in apps, Credential Manager, passkeys, Wi-Fi saving from Settings and the system file picker for backups. `make check SHARDS=2` starts or reuses one emulator per shard, recorded in `android/.cache/emulator-0` and `android/.cache/emulator-1`, gives each shard its own test hub and pairing links, runs the first-start flows on shard 0 and then runs the rest on both emulators in parallel with `-e numShards 2 -e shardIndex N`, printing one merged result; `make emulator SHARDS=2` starts both. `make emulator` starts an emulator for the current worktree on a free console port from a shared read-only AVD and records it in `android/.cache/emulator`, so several worktrees can start emulators and run `make check` at the same time without coordination. `make check EMULATOR_API=33` runs the same tests on Android 13, the oldest version the app supports. Every device test sets up its own state, so `make check TEST=VaultFlowTest` or `TEST=VaultListTest#aCardOpensAsACardThatCopiesWhatIsTappedAndTurnsOver` runs just that in about a minute and a half.

## Roadmap

- A release on Google Play
- An optional relay that keeps encrypted changes for devices that are never on the same network, without ever seeing a password
- Import from other password managers
- Tessera Desktop on macOS

## License

The core, the daemon, the command line and the Android app are released under the [MIT license](LICENSE). Tessera Desktop is released under the [GNU GPL 3.0 or later](desktop/LICENSE).

Passphrases are made from the [EFF large wordlist](https://www.eff.org/dice) by the Electronic Frontier Foundation, used under [CC BY 3.0](https://creativecommons.org/licenses/by/3.0/us/).
