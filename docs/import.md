# Import and backups

## Backups

A `.tessera` backup is one encrypted file. It opens only with the master password you enter at export time, and it carries everything in the vault you exported.

- **Back up:** Settings → Export on the phone, `tessera export tessera-2026-01-31.tessera` on a computer, or Import and export → Export in Tessera Desktop. Opening the file on a phone starts the import flow; double-clicking it opens Tessera Desktop's import.
- **Restore on a fresh phone:** choose Restore from a backup. The restored vault starts with that phone alone; add your other devices as usual.
- **Merge into a vault in use:** Settings → Import a backup, or `tessera import tessera-2026-01-31.tessera`. Entries already there are kept, newer edits win and exact copies are skipped.
- **Move a device to another vault:** back it up, choose Reset Tessera in Settings, join the other vault, and import the backup there.
- A new backup made with a vault that has a hidden space keeps the hidden space when restored. An ordinary import into another vault carries only the space that is open: see [hidden-space.md](hidden-space.md).

## Import from other password managers

| Source | Files |
| --- | --- |
| Tessera | `.tessera` backup |
| KeePassXC | `.kdbx`, `.xml`, `.csv`, `.html`, `.passkey`; a key file can be chosen for a database |
| 1Password | `.1pux`, `.csv`, `.1pif` |
| Bitwarden | `.json` and `.csv`; a password-protected JSON export is the one that opens here, an account-restricted export does not |
| Apple Passwords | `.csv` |
| Chrome, Chromium, Vanadium, Brave, Vivaldi, Edge, Opera, Samsung Internet, DuckDuckGo | `.csv` |
| Firefox, LibreWolf | `.csv` |

On Android the import screen lists these sources with their logos, and the browsers installed on the phone under Installed on this phone. On a computer use Import and export in Tessera Desktop, or `tessera import file`. The screen names the exact menu path for each source (for example Chrome → Password Manager → Export).

## Check what will be imported

Before anything is written, the review shows sections with counts:

- **New entries**, **Updates** of entries you already have, **Conflicts**, **Already in Tessera**, and entries from the recycle bin of the source.
- Tap or click a row to open a read-only preview: for a new entry its fields, for an update or a conflict two columns, **In Tessera** and **In the file**, with History below. Password and one-time code stay hidden until **Show**, which asks for the master password.
- A conflict offers **Keep both**, **Replace** or **Skip**, one row at a time or for all conflicts. Conflict rows have no checkbox; they count in the import unless you choose Skip.
- **All conflicts** sets one choice for every conflict. Changed fields are listed in plain words, such as "Changed: Notes, Password, Websites".
- The placement step keeps the source's folders as groups, puts everything into one group, or puts everything into no group.
- What cannot be imported is listed before you commit: tags, earlier versions, attachments, icons and favourites, expired entries, a second passkey of the same entry, entries too large to import, SSH keys (skipped for now, named in the review and the result), or a recycle-bin entry (left unchecked, can be ticked).

After the import the result screen says how many entries are new, updated, copied and skipped and why, lists the imported entries with their groups, names the groups it created and offers a password check for weak or reused passwords. **Undo import** there or in the Journal first says what will change: new entries move to the trash and stay restorable for 30 days (entries you edited after the import are named), updated entries go back to their previous version. Groups the import created are removed with it and come back with the entries when you restore them from the trash. On the command line: `tessera import file.tessera --review`, then `tessera activity` and `tessera undo-import <id>`.

An unencrypted export file (a plain CSV or JSON from another manager) is not deleted automatically; Tessera offers to delete it after a successful import, and keeps it if you say no.

## When a file does not open

- **Wrong password, or a key file is missing:** enter the password the file was made with, and choose the key file for a KeePassXC database.
- **Too many wrong master passwords:** after two wrong tries each further try waits longer (5 seconds, then doubling up to 5 minutes), shown as a countdown. The wait is kept next to the vault, so restarting the app or the daemon does not clear it. The same wait applies to unlocking, changing the master password, exporting and hidden space operations.
- **Made by a newer Tessera:** update Tessera on this device first. A backup that holds a card with a billing address needs Tessera 1.3 or newer; older versions refuse it instead of importing the card without its address.
- **Not supported:** the file is not from one of the sources above. Choose an export from one of them.
- **An account-restricted Bitwarden JSON:** export again from Bitwarden → Tools → Export vault, format JSON and "Password protected".
- **Damaged or empty:** export it again from the app that made it. A file with no entries has nothing to import. Backups made before this release do not carry the damage check, so a damaged or truncated old backup still reports a wrong password.
