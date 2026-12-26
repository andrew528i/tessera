# Tessera Desktop on a Mac

Tessera Desktop needs macOS 13 or newer, on Apple silicon or Intel. Download the disk image from the [releases](https://github.com/andrew528i/tessera/releases), or build it as described [below](#build).

## Install

1. Open the disk image and drag Tessera to Applications.
2. Open it from Applications, not from the disk image: browsers can reach only an installed copy. The first time, macOS says “Tessera” Not Opened, because the build is not signed with an Apple certificate. Press Done, not Move to Trash. Then open System Settings, Privacy & Security, scroll down to the line about Tessera, press Open Anyway and confirm.

Tessera lives in the menu bar. It shows a Dock icon only while its main window is open.

## Permissions

macOS asks only when Tessera first needs something.

| Permission | When | Without it |
|---|---|---|
| Accessibility | The first time you let Tessera type into another program | Copy the value instead |
| Local Network | When the vault has a second device, or you let other devices connect | No sync on this network |
| Notifications | When a browser first asks to connect | The question waits in Tessera |

Reading a 2FA code from the screen uses the picker of macOS 14 and needs no permission. On macOS 13 it asks for Screen Recording.

Settings, Permissions shows the current state.

**After an update** macOS may ask for Accessibility again. Without an Apple certificate it ties the permission to one exact build. The old entry would stay switched on and do nothing, so Tessera clears its own entry, and only its own, before it asks.

## Shortcut and typing

Control-Command-P opens the quick window over any program, also over a full-screen one. You can change it in Settings.

Tessera types real keys of your keyboard layout, so it does not depend on what a program tells macOS about its fields. It stops when another window comes to the front. Programs that read only key codes, such as remote desktops and virtual machines, get the keys of a Latin layout; letters that need more than such a key do not reach them.

Values you copy are marked as secret for clipboard managers, stay off your other Apple devices and are cleared after the time in Settings.

## Browsers

Tessera tells Firefox, LibreWolf, Chrome, Chromium, Brave, Edge, Vivaldi and Arc where its helper is. Start the browser once, then Tessera. Brave reads the folder of Chrome, so Tessera writes there too. Checked so far: Brave. Safari is not supported.

## Files

Everything is in `~/Library/Application Support/Tessera`. The vault is in `vault.noindex`; the name keeps Spotlight out. Time Machine backs it up on purpose: it is encrypted with your master password, and losing the only copy is worse. Old backups keep old versions, which open with the master password of that time.

Sync and filling in browsers work while Tessera runs. Quitting it stops both.

## Remove

Choose Remove Tessera from this Mac in the Tessera menu. The vault stays unless you tick the box and confirm again, and then it goes to the Trash.

## Build

You need Xcode, Rust 1.95 and protobuf, and yara for the scan. `qt.sh` downloads the official Qt 6.11.3 and checks it.

```sh
export QT_ROOT=~/Qt/6.11.3/macos
desktop/macos/qt.sh "$QT_ROOT"
make -C desktop test-macos
desktop/macos/bundle.sh       # desktop/target/macos/Tessera.app, both architectures
desktop/macos/scan.sh desktop/target/macos/Tessera.app
desktop/macos/dmg.sh
```

`PROFILE=debug ARCHS=arm64` makes a quicker build with its own identifier, so its permissions stay apart from an installed Tessera.

### The scan

`scan.sh` checks the build with the malware rules of the Mac it runs on, and CI refuses a build that matches. In December 2026 the rule MACOS.REALSTAR matched our daemon by mistake: it looks for any three of twelve strings, and a module named `browsers`, a dependency with a module named `utils` and an English word list were enough. macOS moved the application to the Trash. We renamed our module and strip symbols from releases; the symbols are kept next to the build for crash reports.

### Signing for everyone

Opening Tessera without the detour through System Settings needs a membership in the Apple Developer Program, a Developer ID Application certificate and notarization. `IDENTITY="Developer ID Application: …" desktop/macos/bundle.sh` signs with a certificate; the entitlement `disable-library-validation` should go then, and `notarytool` and `stapler` are not part of the scripts yet.
