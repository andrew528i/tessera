# Hidden space

A second password opens a different set of entries that lives inside the same vault. Nobody can prove that the second set exists: not from the vault file, not from sync traffic, and not from the app's screens or logs. A typical use is someone forcing the owner to unlock Tessera: the owner gives the ordinary password or a fingerprint and sees an ordinary, lived-in vault.

A vault can hold any number of hidden spaces, each with its own password. Each password runs the same unlock work and opens only its own space; the ordinary space, and every other hidden space, shows no sign of how many spaces exist.

The feature is for people who know about it. There is no settings item. There is one quiet line while a vault is created, "Add a hidden space (optional)". Later, a calm screen under Settings → Security → Change master password → "Hidden spaces" creates and deletes hidden spaces: it needs no master password, because the open vault already proves who the user is, and it asks only for the new hidden password twice. A hidden password equal to the ordinary one, or to a space that already exists, is refused. Deleting a hidden space after entering its password and confirming wipes its entries on this device: every row of the space is overwritten with a sealed tombstone of the same size that no other space can tell from chaff, its files are removed, and its password then opens nothing here. Other devices drop the space when they next sync, without anyone opening it there. Copies made before the delete (backups, a device that stays offline, an old copy of the file) still hold the space and still open with its password.

## Threat model

- **Protects against:** a person who has the device, can force the ordinary password or a fingerprint, may copy the vault file, and knows that Tessera has this feature, but has not studied how it works inside.
- **Weaker against:** an expert with several copies of the file taken over time who also has the ordinary password. They may see statistical hints, but never proof.
- **Out of scope:** malware on an unlocked device; a person who watches the screen while the hidden space is open.

## Honest limits

- **Tessera is open source,** so an attacker knows the feature exists. The protection is that nobody can prove the hidden space is there, not that nobody suspects it.
- **An expert with several old copies of the file and the ordinary password** may see statistical hints, but never proof.
- **The ordinary vault should be real:** in daily use, with real entries, so it looks lived-in.
- **Private warnings:** if the hidden space grows past its target band, or a device in the vault does not understand opaque rows yet, Tessera tells only the hidden space's user that deniability gets weaker.
- **Deniability is statistical, also in one copy.** Every vault pairs a random 20 to 60 % of its chaff ids with a second random row, and a hidden entry is a second row next to a chaff row. A single copy therefore never proves a hidden space, but a share of paired ids near the top of the band is likelier with one. Past 60 % (or when chaff runs out) the space warns its user privately.
- **Long hidden sessions.** A hidden session or a delete writes a block of opaque rows with no ordinary row between them. Plain vaults write the same kind of block when they re-wrap a random 4 to 48 opaque rows (about one unlock or ordinary write in 32). A block longer than two such sweeps (96 rows) is a hint; split very long hidden sessions.
- **Deleting is not erasing old copies.** Backups, server copies and devices that never synced after the delete keep the space and open it with its password. A device that had the space open while offline keeps its unsynced edits until it syncs, then closes the space and tombstones them too.
- **Concurrent new entries.** Two devices that create hidden entries while offline from each other can, rarely, pick the same free chaff row; the two entries then merge into one when the devices sync. The chance is about one in the number of free chaff rows per pair of offline creations.
- **Older devices.** Hidden spaces change nothing until every device in the vault reports version 3. A device still on 1.2 must be updated before it joins a vault that already holds hidden spaces: 1.2 re-wraps an opaque id by keeping one row, which can drop a hidden entry.
- **No promises beyond this:** the hidden space is not protection against malware, a watched screen, or an expert with old copies and the ordinary password.

## Storage and plain columns

Hidden entries are ordinary rows in `versions`, the same table that holds the ordinary entries. A hidden entry is sealed with the hidden-space key instead of the vault item key; every opaque row is wrapped once more with the vault's outer key so the ordinary space can re-wrap it without reading it.

Every vault, with or without a hidden space, carries opaque rows of the same shape and size. Chaff rows hold random bytes. The ordinary space ignores rows it cannot open, silently: there is no counter, health warning, newer-version notice or log line. Opaque rows are classified as unknown, never as newer, because the format version is inside the sealed blob.

Every plain column of `versions` looks the same for an ordinary row, a hidden row and a chaff row:

| Plain column | Ordinary row | Hidden row | Chaff row |
| --- | --- | --- | --- |
| `id` | random 16-byte id | the id of a chaff row it pairs with, a random 16-byte id | random 16-byte id |
| `hash` | row digest from the same version store | row digest from the same version store | row digest from the same version store |
| `vector` | the device's plain vector clock, stamped the same way | a lineage vector: a random lineage id, then one tick of the writing device's opaque ticker per change | the same lineage vector: a random lineage id, one ticker tick per re-wrap |
| `epoch` | current vault key epoch | current key epoch (same number as the ordinary space) | current key epoch (same number) |
| `blob` | sealed and padded to the size buckets | sealed with the hidden key, outer-wrapped and padded to the same buckets | random bytes, outer-wrapped and padded to the same buckets |
| `seq` | global sequence from the version store | global sequence from the version store | global sequence from the version store |
| `source` | replication source or null on the authoring device | same replay path and source rules | same replay path and source rules |

The `blobs` table is unchanged. Hidden attachments are sealed with the hidden attachment key; they are never inside ordinary entries.

### Chaff

Each vault draws its own ratio `r` uniformly from 0.5 to 1.5 from its random seed, deterministically in the core. The target is `max(64, round(r × ordinary entries))` opaque ids:

- the first open after the update writes the initial seed up to the target, once every device in the signed device list reports a version that understands opaque rows;
- each new ordinary entry adds chaff with probability `r`;
- a random drip of 0 to 2 rows a week covers vaults that sit unchanged;
- at most 5 ids a day after the seed, at most `max(64, r × ordinary entries)` ids, and at most twice the ordinary vault plus 4 MB of opaque bytes;
- right after the seed (for older vaults: on the first open once every device runs version 3) the vault pairs a share of its chaff ids, drawn from the OS random generator between 20 and 60 % and never stored, with a second random row; later chaff ids get a second row with probability 40 %;
- opaque rows are never deleted; a hidden entry is a second row next to a chaff row it cannot open, so it adds no id and never touches the chaff row;
- a deleted hidden entry is overwritten in place with a sealed tombstone of the same size, which only its own space can tell from chaff and which that space reuses first;
- on every ordinary write, one to three random opaque rows get a fresh outer nonce, and about one maintenance step in 32 re-wraps a random 4 to 48 of them at once, so blocks of opaque changes happen in every vault.

### Lineage vectors

Opaque rows do not use the device vector clock. The first row of a chaff id or a pair starts a lineage with a random id; a re-wrap, a hidden edit or a tombstone adds one tick of the writing device's ticker to exactly the rows it replaces. So a write supersedes, on every device and through sync, only the rows it really replaces: re-wrapped copies and old versions of a hidden entry are pruned everywhere, while a chaff row and the hidden row next to it never prune each other. Two copies with identical contents that meet during sync collapse into one.

If the hidden space ever grows past its target band, it warns its own user inside the hidden space that deniability is getting weaker. Files count too.

## Keys and unlock

The password field takes any password. Argon2id runs once with the vault's existing salt and parameters; two keys come out through HKDF with different labels: one opens the ordinary vault, the other is the hidden key of that password. Every hidden space has its own password, so its own hidden key; a password opens a space only when some opaque row opens with that key as a live root (a root that is not tombstoned).

Every unlock attempt does the same work in the same order: the KDF, an attempt on the ordinary key, and an attempt to open every opaque row with the hidden key. A wrong password is just "wrong password". Biometrics wrap only the ordinary key. Only one space is open at a time; autofill, Credential Manager, the quick window and the Android interface serve only the open space. Lock always returns to the unlock screen; the next ordinary password opens the ordinary vault again.

With several hidden spaces, each space has its own entries, groups, settings and inbox key; the spaces share the vault's chaff pool and every row keeps the same shape and size as an ordinary or chaff row. Private warnings (waiting for every device, growing past the target band) show only inside the space they concern. Deleting a space overwrites each of its rows with a sealed tombstone of the same size, overwrites its unapplied inbox records with random bytes of the same length, and removes its files. A tombstone supersedes the rows it replaces, so every device drops the old entries when it syncs, without opening the space. A device that still has the space open closes it when the root tombstone arrives and tombstones its own unsynced edits. A space created again with the same password starts empty and reuses the tombstoned rows. The ordinary space and the other hidden spaces are untouched.

## Backups, sync and older devices

There is no new file and no schema change. Existing vaults open unchanged; the outer wrapping key is written into the ordinary encrypted data on the first unlock after the update, and chaff is seeded on the first open once every device in the signed device list reports a version that understands opaque rows.

Release 1.2 already reported version 2, so the paired rows, tombstones and several spaces of this version need version 3 on every device. Until then nothing opaque beyond the hidden root is written, nothing is paired, and a hidden space can be neither changed nor deleted. A hidden space can be created, tells its own user privately that it is waiting for every device, and starts writing when the last device updates.

A new `.tessera` backup carries the opaque rows, so restoring it on a fresh device keeps the hidden space. An ordinary import into another vault carries only the open space. An old backup still restores as before. Sync treats opaque rows like every other row and prunes only what a newer row supersedes; a device with only the ordinary space open stores, syncs and re-wraps them and never drops or repairs them.

### Locked saves through the inbox

When the hidden space was the last open space and the vault is locked, a save goes into the inbox as an opaque hidden record. It uses the same ML-KEM envelope, padding and signature shape as an ordinary inbox record and is exactly as long; to the ordinary space it is one more opaque row it ignores. The hidden space has its own inbox key pair, kept as hidden items in chaff-shaped rows; those rows pair with existing chaff rather than adding ids, and waits until every listed device understands opaque rows like all other opaque data. Until then a locked save is refused rather than stored where the ordinary space could see it.

A hidden record is applied only when the hidden space itself is unlocked; the ordinary space never applies or shows it. Discarding a hidden record replaces its plaintext with an opaque tombstone, leaving the row opaque like chaff. A hidden save leaves no local draft on the device.

## Traces outside the vault

- the diagnostics journal and the activity log say nothing about the hidden space, including unlocks and errors;
- hidden entries use letter tiles or icons already cached for ordinary entries; no website icon is fetched for a hidden entry;
- Recent, search history, notifications, quick tiles, shortcuts and widgets see only the open space;
- the clipboard is cleared as usual and secure fields disable keyboard learning;
- Android backup is disabled for the app, and `FLAG_SECURE` stays on while the hidden space is open;
- the devices list and the inbox do not expose hidden saves: hidden saves are opaque inbox records applied only by the hidden space, with generic diagnostics lines that carry no title, username, domain or password;
- on Desktop, the tray, the quick window's history and portal tokens see only the open space.
