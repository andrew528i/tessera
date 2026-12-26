# Tessera Desktop on Windows

Tessera Desktop needs Windows 10 (1809) or 11 on a 64-bit PC. Everything it uses comes with it: no .NET, no Visual C++ package, no administrator. Download it from the [releases](https://github.com/andrew528i/tessera/releases); `SHA256SUMS.txt` there names the right file. Or build it as described [below](#build).

## Install

1. Start `Tessera-…-x64.exe`, or `Tessera-…-arm64.exe` on a computer with an ARM processor such as Snapdragon (Settings > System > About names it under System type). It installs for your account only.
2. The installer is not signed with a certificate, so you may be warned. Edge says that the file is not commonly downloaded. Point at it in the list of downloads, press the three dots and Keep, then the arrow next to Delete and Keep anyway. When Windows says that it protected your PC, press More info, then Run anyway. If Smart App Control is on, Windows 11 blocks unsigned programs without this choice.

Tessera lives next to the clock. Windows may hide its icon behind the arrow; drag it out to keep it in sight.

## Shortcut and typing

Win+Shift+K opens the quick window over any program. You can change it in Settings.

Tessera types real keys of the layout of the program in front, so it does not depend on what a program tells Windows about its fields. Characters the layout lacks are sent as text to every program with a known kind of text field: browsers, consoles, office programs and most others. Some programs read only keys:

- **Remote desktops and virtual machines** get the whole value in the places of the current layout, or of an English keyboard when the current layout has no Latin letters. The other side must use the same layout. While such a window has captured the keyboard, it also gets Tessera's shortcut; release it first.
- **Other programs without a known text field**, some games for example: Tessera switches to an installed layout that has the characters, waits until the program has taken every key, and puts the old layout back.

When no layout has a character of the value, Tessera types nothing there and offers to copy it. It stops when another window comes to the front.

Windows does not let ordinary programs type into programs that run as administrator, into its question whether to allow changes, or into the lock screen. Tessera says so and offers to copy.

Values you copy stay out of the clipboard history and off your other Windows devices, and are cleared after the time in Settings.

### Why Win+Shift+K

Windows 11 23H2 gives it away, and it works with an English and a Russian keyboard. The others we considered:

| Shortcut | Why not |
|---|---|
| Win+P, Win+Shift+P, Win+Ctrl+P | Windows has them already |
| Alt+Shift+Space, Ctrl+Shift+Space | Alt+Shift and Ctrl+Shift switch the keyboard language |
| Ctrl+Alt+P | The same as AltGr+P, which types a character on some keyboards |
| Win+Alt+P | Free, but the Alt key alone reaches the program in front and can open its menu |
| Win+Shift+L | Free, but one missed key locks the computer |

## Sync and the firewall

Tessera listens to nothing outside this computer until the vault has a second device or you let other devices connect. Then Windows asks whether to let it through the firewall. If you refuse, this computer still connects to the others, but they cannot start a sync with it.

## Camera

Tessera can read the code of another device or of a 2FA setup with a webcam. If Windows refuses, allow desktop apps to use the camera in Settings, Privacy & security, Camera.

## Browsers

The installer tells Firefox, Chrome, Edge, Brave and Chromium where the Tessera helper is. LibreWolf, Vivaldi and Opera should find it through the settings of Firefox or Chrome; that is not checked yet. Sync and filling in browsers work while Tessera runs; quitting it stops both.

## Files

Everything is in `%LOCALAPPDATA%\Tessera`. The vault in it is encrypted with your master password. What the daemon can and cannot keep from other programs is in [security.md](security.md#windows).

## Remove

Remove Tessera in Settings, Apps. It asks whether to keep the vault, and asks again before it deletes one.

## Build

You need Visual Studio 2022 with the C++ tools and Rust 1.95. The scripts download the official Qt 6.11.3, protoc, Noto Sans and Inno Setup, and check each by its SHA-256.

```powershell
desktop\windows\qt.ps1 C:\Qt          # then set QMAKE to its qmake.exe and add its bin to PATH
.github\protoc.ps1 C:\protoc
cargo build --release -p tessera-daemon -p tessera-cli -p tessera-browser-host
cargo build --release --manifest-path desktop\Cargo.toml
desktop\windows\package.ps1 dist
desktop\windows\installer.ps1 dist installer
```

`installer.ps1` also installs, updates and removes Tessera on the machine it runs on, so use it on one without your vault.

### Signing for everyone

An unsigned file starts without any reputation at every release, so the warning comes back each time. A certificate does not remove it at once: Microsoft says that reputation then grows with the publisher, and that EV certificates no longer skip the warning. Microsoft's own service, Artifact Signing, starts at 9.99 USD a month. The Microsoft Store signs MSIX packages itself and shows no warning; an EXE installer in the Store has to be signed by its publisher. Winget does not ask for a signature, but scans every version for malware.
