# Features

Tessera is a password manager for Android and Linux. Every device keeps a full encrypted copy of the vault and syncs with the others directly. No account or cloud needed, post-quantum cryptography end to end.

## Entries

- Logins with one or more websites, secure notes, and cards that show their last four digits in the list and the number in groups of four
- An optional billing address on a card: name on the bill if it is not the card holder, email, phone, two address lines, city, region, postal code and country, folded away while empty
- Notes in Markdown: headings, lists, checklists, tables and links, rendered on the phone and the computer with nothing loaded from the network. Markdown in a note is detected and turned on, and the switch under Formatting (Markdown) always wins. Ticking a checklist box in the rendered note saves the change as an edit, with History
- Search finds notes by words in their body on Android and Tessera Desktop, and finds a title despite a typo or skipped letters; protected notes are never searched
- TOTP codes with a live countdown, and passkeys stored in the entry
- Tags computed on the fly (2FA, Passkey, Wi-Fi, App, Note, Card) with a filter that appears only while you search
- Groups with rename and reorder; deleting a group asks whether its entries move to another group or to the trash, and an empty group gets a plain confirmation
- Selecting several entries at once: on Android from the hold menu, on Desktop with Ctrl or Shift click, then move them to a group or to the trash in one synced change, with Undo
- Each entry keeps its earlier versions in History, and any version can be restored
- Trash: deleted entries wait 30 days, can be restored, or emptied for good
- Password check for reused and weak passwords
- Password generator for passwords and passphrases; generated passwords are kept in a history until a login takes them
- Sharp website icons fetched from the sites themselves, never through a third party. Good icons are shared between your devices through the vault, and letter tiles are used for entries without one

## Autofill on Android

- Logins suggested right under the field or as chips above the keyboard, in apps and in Chrome, Vanadium and other browsers, whichever your keyboard supports
- Touch and hold an entry and slide to the field you need: in the vault list it is copied, in the autofill picker it goes into the field you came from, for sign-ins that ask for one thing per screen
- Field reading and form judgement live in the Rust core: hints, input types, labels and visible text, in nine languages. It tells a login from a phone number, a date or a search field, tells a new password from a current one, reads a username shown only as a label, and links an app-saved login to its verified website domains
- Strong password suggestion on sign-up and password-change forms, filled once and saved after you submit, so a password is never lost halfway through a sign-up
- Save prompts for new and changed logins, and for Wi-Fi passwords typed in Settings, named after the network. A change or reset page updates the existing login, with the old password kept in History
- Passkeys and passwords for apps through Credential Manager on Android 14 and newer
- One-time codes split across separate boxes are filled one character per box
- Cards fill payment forms, and their billing address fills the billing fields of a checkout form
- Saving while locked: a login saved before the next unlock waits in the inbox and is applied when you unlock Tessera
- A hint when Chrome is set to its own autofill instead of Tessera, naming Chrome's "Autofill using another service" setting
- Codes from SMS and from notifications are available in the GitHub build only, see [android.md](android.md)

## Appearance and lock

- Theme: System, Light or Dark, System by default, on Android and Desktop
- One lock setting on Android: When I leave Tessera, After 1, 3, 5 or 15 minutes, After 1 hour, When the screen turns off, or Only when the phone restarts. After 3 minutes by default. A fill session after you fill a field lasts up to a minute idle and five minutes in total
- Fingerprint unlock, auto-lock, screenshots blocked and a blurred preview in recent apps
- Clipboard clears itself after a short time: 30 seconds on Android, 15 seconds by default on Desktop
- Wrong master passwords slow down: after two wrong tries each further try waits longer, up to 5 minutes, and restarting the app or the daemon does not clear the wait

## Computer

- `tesserad`, a small daemon packaged as a NixOS module with a hardened systemd sandbox
- `tessera`, a command line and a terminal UI for everything the phone can do
- Tessera Desktop for KDE Plasma and GNOME on Wayland and X11 desktops such as Cinnamon. One shortcut opens a small quick window (`tessera-desktop --quick` opens it from a key you bind yourself); it picks the entry from the focused window and types the username, password or TOTP into it with the exact characters under any of your keyboard layouts, or copies any field. It stops typing if that window changes
- A browser extension for Firefox and Brave fills logins and cards on websites after you pick one in the field's menu or the toolbar popup, keeps the login you picked across two-step sign-ins, and works only after you allow the browser in Tessera Desktop. See [browser.md](browser.md)
- The main window holds the same vault as the phone: groups, cards, Markdown notes, History, Trash, password check, devices, import and export, and hidden spaces. See [desktop.md](desktop.md)

## Sync and devices

- A full mesh: every device syncs with every other one it can reach, found by its key over mDNS, without fixed host names
- Pairing by QR code or link, valid for five minutes and for one device
- The device list shows each device's version and last sync, and marks a device that needs an update or has not been seen for 30 days
- Entries merge field by field when two devices edit the same entry at the same time; entries are never overwritten as a whole
- Encrypted backups to a single `.tessera` file, restore on a fresh device, merge into a vault in use, and a reset of Tessera on a device that takes it out of the vault and clears only Tessera's own data
- A locked device still relays encrypted changes and decrypts them on the next unlock. See [sync.md](sync.md)
- On Android, background sync runs over Wi-Fi only (the Settings row says "Over Wi-Fi") and moves attached files only over Wi-Fi, or one file when you open it; it stays quiet on mobile data and while roaming; there is no relay, so on mobile data the phone waits until it meets another device on a local network, and files added on mobile data are uploaded on the next Wi-Fi sync

## Hidden space

A second password can open a separate set of entries inside the same vault, and a vault can hold any number of hidden spaces, each with its own password. There is no settings item: long-press the Settings title (press and hold on Desktop) to open the Hidden spaces screen, where you create a space with only the new hidden password twice or delete one after entering its password; a space can also be created during vault setup. It protects against someone who forces the ordinary password, not against everything: [hidden-space.md](hidden-space.md) explains the limits openly.

## Private by default

No ads, no analytics, no tracking. No Tessera account and no Tessera server. See [PRIVACY.md](../PRIVACY.md).

## Roadmap

- An optional relay that keeps encrypted changes for devices that are never on the same network, without ever seeing a password
- Tessera Desktop on macOS
