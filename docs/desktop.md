# Computer: daemon, command line and Tessera Desktop

On Linux the vault lives in `tesserad`, a small daemon packaged as a NixOS module with a hardened systemd sandbox. The `tessera` command line, its terminal UI and Tessera Desktop talk to the daemon over a Unix socket that only its owner can open (`/run/tessera/tessera.sock`, or `--socket`).

## Install the daemon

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

`services.tessera` options: `owner` (the only user allowed to talk to the daemon), `name` (this computer's name in the device list, the host name by default), `listen.enable`, `listen.port` (7700 by default, opened in the firewall together with mDNS), `listen.advertise` (a host name the others try first), and `pushCredentials` (a Firebase service account JSON used to wake your phones when the vault changes).

## Start a vault and use the command line

```sh
tessera init                  # a new vault on this computer
tessera pair '<link>'         # or join the vault of another device
tessera device add            # show a QR code and link for the next device
tessera add --title GitHub --username alex --url github.com --generate
tessera get github            # print one value, the password by default
tessera totp github           # print the current one-time code
tessera tui                   # browse the vault in the terminal and copy values
```

Other commands include `list`, `show`, `edit`, `mv`, `rm`, `restore`, `purge`, `group`, `history`, `revert`, `generate`, `health`, `passwd`, `sync`, `recover`, `export`, `import`, `activity`, `undo-import` and `device`. `tessera status` shows whether the vault is set up, paired and synced. `tessera import` accepts a Tessera backup and the exports listed in [import.md](import.md); `--review` prints every entry with its status before importing.

The terminal UI and the command line share the same vault with the phone.

## Tessera Desktop

Tessera Desktop is a compact window for Linux desktops: KDE Plasma and GNOME on Wayland, and X11 desktops such as Cinnamon. It comes as a Home Manager module and shows up in the application menu.

```nix
{
  imports = [ tessera.homeModules.default ];
  programs.tessera-desktop.enable = true;
  # optional: let this configuration manage the shortcut and autostart
  # programs.tessera-desktop.shortcut = "Super+Shift+P";
  # programs.tessera-desktop.autostart = true;
}
```

- **One shortcut opens it:** `Super+Shift+P` by default, `Ctrl+Alt+P` on Cinnamon and MATE, whose menus keep the Super key (`Super+P` belongs to the desktop on KDE and GNOME), changeable in Settings and lockable by your configuration. On KDE Plasma and GNOME the desktop asks whether Tessera may use it, and Settings shows whether it is active and why not. Running `tessera-desktop` again brings back the main window of the copy that already runs; `tessera-desktop --quick` opens the quick window, for binding a key yourself. `tessera-desktop --scan-qr` reads a TOTP QR code from a part of the screen you select and adds it to an entry.
- **Types and copies for you:** one key press types the username, password or one-time code into the window you were in, through the RemoteDesktop portal on KDE Plasma and GNOME and through XTest on X11 desktops such as Cinnamon. The exact characters arrive whichever of your layouts is active: Tessera presses the keys of whichever of your layouts has the character, switches back afterwards, and refuses a value your layouts cannot type before pressing anything. On X11 each character borrows one unused key for a single press. Typing stops when another window gets the focus. When typing is not possible, not allowed, or the window you were in is not the active one, Tessera says so and offers to copy the value instead; it never copies on its own. Secrets copied to the clipboard are cleared after 15 seconds by default.
- **Picks the entry:** from the focused window it offers the matching entry, and stops typing if that window changes.
- **Tray icon:** a click opens the quick window; the menu has Open (the main window), Generate, Devices, Settings, Sync now, Lock or Unlock, and Quit. Before a vault exists it offers "Set up Tessera…" instead. Start at login is a switch in Settings.
- **The quick window** is a small floating window: a click into another app closes it. With KDE's focus follows mouse it stays and keeps the keyboard while the pointer moves away; close it with Esc or the shortcut. GNOME set to focus the window under the pointer keeps it open too, but there typing stops when the pointer reaches another window; Tessera then offers to copy the value.
- **The same vault:** groups, search, tags, cards shown as on the phone, website icons shared from your other devices, History, Trash, password check, generator, Journal, devices, and an Import and export section with the same review and row preview as the phone. A multi-select of entries reads Ctrl or Shift click, moves to a group or the trash, and asks before trashing more than one entry.
- **Cards:** the details pane shows the card face and the card values in the phone's order on two pages that slide; switch with the Card and Details pills, the Left and Right keys, a drag or a sideways scroll. The editor has an optional Billing address section for checkout forms.
- **Wi-Fi networks:** a new Wi-Fi entry takes the network name, a password (empty for an open network) and notes. It is the same kind of entry the phone saves from Android Settings, so the phone fills it, and Share network shows a QR code that a phone scans to join.
- **Notes in Markdown:** headings, lists, checklists, tables, code and links are shown formatted, with nothing loaded from the network and no HTML run. A link opens only after a dialog shows where it goes; links that are not web addresses can only be copied. Copy text copies the note without the Markdown, Copy Markdown copies the source. Formatting (Markdown) under Options in the editor turns it on or off, and Preview shows the note before saving. Search finds notes by words in their text, and a title despite a typo or skipped letters. Clicking a checklist box ticks the item in the note text, as an edit with History.
- **Appearance and language:** System, Light or Dark, and the same nine languages as the phone.
- **Lock:** after 15 minutes, 1 hour, 4 hours, 24 hours (the default) or Never, and on screen lock. Lock with the button or Ctrl+L; a visible Lock stays available. While locked, the main window shrinks to its unlock form and gets your size back after unlock; a maximized window stays as it is.
- **Hidden space:** on a locked Desktop the same shortcut accepts the hidden password and opens the hidden space; after locking, the ordinary password opens the ordinary vault again. Create it with one quiet line at vault setup, or press and hold the Settings title (with the keyboard: Tab to the title and hold Space or Enter) to open Hidden spaces, which creates a space with only its new password and deletes one after its password and a confirmation; inside a hidden space it deletes that space and locks; there, Change master password and Add a device say to open the vault with the master password instead, and a line names the devices that must update before the space can change. It is not in the Settings list, so it does not advertise itself. See [hidden-space.md](hidden-space.md).
- **Browsers:** the Tessera browser extension asks Tessera Desktop "Allow this browser?" with a six-digit code the first time; Settings lists paired browsers and removes one. See [browser.md](browser.md).
- **Files:** double-clicking a `.tessera` file opens Tessera Desktop's import. Exporting a passkey writes it to a file with a warning that the file holds the passkey itself.

## Security of the daemon

`tesserad` runs as its own user, with `NoNewPrivileges`, `ProtectSystem = "strict"`, `ProtectHome`, private temporary files and devices, restricted address families and a system call filter, under the NixOS module. Its socket is reachable only by the owner you name. Everything sensitive stays in the Rust core: the daemon holds the vault replica and the sync server.
