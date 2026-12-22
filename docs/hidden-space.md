# Hidden space

A second password opens a different set of entries that lives inside the same vault. The aim is that nobody can prove the second set exists from one copy of the vault file, from the app's screens or from its logs. Several copies taken over time are different: see the honest limits below. A typical use is someone forcing the owner to unlock Tessera: the owner gives the ordinary password or a fingerprint and sees an ordinary, lived-in vault.

A vault can hold any number of hidden spaces, each with its own password. Each password runs the same unlock work and opens only its own space; the ordinary space, and every other hidden space, shows no sign of how many spaces exist.

The feature is for people who know about it. There is no settings item. There is one quiet line while a vault is created, "Add a hidden space (optional)". A long press on the Settings title (on Desktop, press and hold it, or hold Space or Enter on it) opens the calm Hidden spaces screen; it needs no master password, because the open vault already proves who the user is. That screen creates another hidden space with only the new hidden password twice, and deletes a space after entering its password and confirming. Inside a hidden space the same screen deletes the space you are in, then returns to the unlock screen without a message. A hidden password equal to the ordinary one, or to a space that already exists, is refused. Deleting a hidden space wipes its entries on this device: every row of the space is overwritten with a sealed tombstone of the same size that no other space can tell from chaff, its files are removed, and its password then opens nothing here. The app asks to sync right after the delete, and other devices drop the space when they receive the tombstones, without anyone opening it there. Copies made before the delete (backups, a device that has not synced yet, an old copy of the file) still hold the space and still open with its password; the confirmation in the app says so plainly.

## Threat model

- **Protects against:** a person who has the device, can force the ordinary password or a fingerprint, may copy the vault file, and knows that Tessera has this feature, but has not studied how it works inside.
- **Weaker against:** anyone with several copies of the file taken over time: two backups, the file and a later backup, or the sync server's copy at two moments. Hidden writes make changes that plain vaults never make (a row's inner bytes replaced, an old single row gaining a partner), so several copies can prove that a hidden space was used. No password is needed for that.
- **Out of scope:** malware on an unlocked device; a person who watches the screen while the hidden space is open.

## Honest limits

- **Tessera is open source,** so an attacker knows the feature exists. The protection is that one copy of the vault does not prove the hidden space is there, not that nobody suspects it.
- **Several copies over time can prove hidden use.** A hidden edit replaces the inner bytes of a row, which a plain vault never does, and anyone who has the vault id can see inner bytes. Plain vaults now also pair old single rows at random times, so a single row gaining a partner is no longer proof by itself, but an edit in place still is.
- **The ordinary vault should be real:** in daily use, with real entries, so it looks lived-in.
- **Private warnings:** if the hidden space grows past its target band, or a device in the vault does not understand opaque rows yet, Tessera tells only the hidden space's user that deniability gets weaker.
- **Deniability in one copy is statistical.** Every vault pairs a random 20 to 60 % of the chaff ids it is seeded with, and about 40 % of the chaff ids it adds later, with a second random row; a hidden entry is a second row next to a chaff row. Someone with the ordinary password knows the seed size and when the pairing happened, so for a grown vault the plain share falls in a much narrower band than 20 to 60 %. Decoys add more pairs to every vault, up to five a day per device since it joined. The hidden space warns its user privately as soon as its paired ids pass what that model and the decoy budget allow for the vault's age (two standard deviations above the later-chaff rate, plus five a day per device), or when chaff runs out; a space created in a vault on its first day can warn at once, and the warning goes away as the vault ages. Below that it is a hint, not proof; above it, it is strong evidence. The same holds for opaque ids beyond what the chaff plan explains: someone with the ordinary password can bound how many chaff ids a plain vault holds, and a hidden space that ran out of free rows, or an entry moved after a collision (below), sits one id above that bound until the vault grows past it.
- **A deleted space stays paired.** Its tombstones keep their chaff partners, so the paired share does not drop after a delete.
- **Blocks of hidden changes.** A hidden session, the first open of a space created later, or a delete writes a block of opaque rows with no ordinary row between them. Plain vaults write the same kind of block when they re-wrap a random 4 to 96 opaque rows (about one unlock or ordinary write in 32). Every hidden transaction is padded with re-wraps of single rows so the share of its rows on paired ids matches the vault's share, and its rows are shuffled inside the transaction. A block longer than two such sweeps (192 rows) is still a hint, so a very large space should be deleted in a vault that is otherwise in use, and very long hidden sessions split.
- **Deleting is not erasing old copies.** Backups, server copies and devices that never synced after the delete keep the space and open it with its password. A device that had the space open while offline keeps its unsynced edits until it syncs, then closes the space and tombstones them too. Every hidden entry carries, inside its encryption, the identity of the space it was written for, and a deleted space's identity is kept in its tombstones and in the root of a space created again with the same password, so entries written into a deleted space never show in the new one, on any device and in any order, whether the space was open or closed when the delete arrived.
- **New entries written while offline.** Two devices that create hidden entries while offline from each other can pick the same free chaff row. When they meet, every device applies the same rule: the entry created first (by its creation stamp) keeps the row, and each other entry moves to an id derived from the space key, the row and its creation stamp, so every device moves it to the same place and both entries survive intact. The move adds one opaque id outside the chaff plan (see the paired-share limit above); collisions need two offline devices writing at once, so this stays rare. A moved group takes its entries along when the row's other entry is not a group; if both colliding items are groups, entries of the moved one show in the kept group.
- **Older devices.** Every device of a vault with hidden spaces must run this version. Release 1.2 re-wraps an opaque id by keeping one row, which can drop a hidden entry, so update every device before using hidden spaces.
- **No promises beyond this:** the hidden space is not protection against malware, a watched screen, or an expert with old copies and the ordinary password.

## Storage and plain columns

Hidden entries are ordinary rows in `versions`, the same table that holds the ordinary entries. A hidden entry is sealed with the hidden-space key instead of the vault item key; every opaque row is wrapped once more with the vault's outer key so the ordinary space can re-wrap it without reading it.

Every vault, with or without a hidden space, carries opaque rows of the same shape and size. Chaff rows hold random bytes. The ordinary space ignores rows it cannot open, silently: there is no counter, health warning, newer-version notice or log line. Opaque rows are classified as unknown, never as newer, because the format version is inside the sealed blob.

Opaque rows are not hidden from someone with the file: the outer key comes from the public vault id, and the `vector` column of an opaque row holds lineage and ticker ids instead of device ids. What must not differ is a hidden row against a chaff row, and every plain column below treats those two the same:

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
- right after the seed (for older vaults: on the first open after the update) the vault pairs a share of its chaff ids, drawn from the OS random generator between 20 and 60 % and never stored, with a second random row; each later chaff id brings a second row with probability 40 %, half the time for itself and half the time for a random older single, so old singles gain partners in every vault;
- one chaff row in 16 is drawn on the bucket a hidden inbox record uses;
- opaque rows are never deleted; a hidden entry is a second row next to a chaff row it cannot open, so it adds no id and never touches the chaff row;
- a deleted hidden entry is overwritten in place with a sealed tombstone of the same size, which only its own space can tell from chaff and which that space reuses first;
- on every ordinary write, one to three random opaque rows get a fresh outer nonce, and about one maintenance step in 32 re-wraps a random 4 to 96 of them at once, so blocks of opaque changes happen in every vault.

### Lineage vectors

Opaque rows do not use the device vector clock. The first row of a chaff id or a pair starts a lineage with a random id; a re-wrap, a hidden edit or a tombstone adds one tick of the writing device's ticker to exactly the rows it replaces. So a write supersedes, on every device and through sync, only the rows it really replaces: re-wrapped copies and old versions of a hidden entry are pruned everywhere, while a chaff row and the hidden row next to it never prune each other. Two copies with identical contents that meet during sync collapse into one.

If the hidden space ever grows past its target band, it warns its own user inside the hidden space that deniability is getting weaker. Files count too.

## Keys and unlock

The password field takes any password. Argon2id runs once with the vault's existing salt and parameters; two keys come out through HKDF with different labels: one opens the ordinary vault, the other is the hidden key of that password. Every hidden space has its own password, so its own hidden key; a password opens a space only when some opaque row opens with that key as a live root (a root that is not tombstoned).

Every unlock attempt does the same work in the same order: the KDF, an attempt on the ordinary key, and an attempt to open every opaque row with the hidden key. A wrong password is just "wrong password". Biometrics wrap only the ordinary key. Only one space is open at a time; autofill, Credential Manager, the quick window and the Android interface serve only the open space. Lock always returns to the unlock screen; the next ordinary password opens the ordinary vault again.

With several hidden spaces, each space has its own entries, groups, settings and inbox key; the spaces share the vault's chaff pool and every row keeps the same shape and size as an ordinary or chaff row. Private warnings (waiting for every device, growing past the target band) show only inside the space they concern. Deleting a space overwrites each of its rows with a sealed tombstone of the same size, overwrites its unapplied inbox records with random bytes of the same length, and removes its files. A tombstone supersedes the rows it replaces, so every device drops the old entries when it syncs, without opening the space. A device that still has the space open closes it when the root tombstone arrives and tombstones its own unsynced edits. A space created again with the same password starts empty and reuses the tombstoned rows. The ordinary space and the other hidden spaces are untouched.

## Backups, sync and older devices

There is no new file and no schema change. Existing vaults open unchanged; the outer wrapping key is written into the ordinary encrypted data on the first unlock after the update, and chaff is seeded on the first open once every device in the signed device list reports a version that understands opaque rows.

Until then nothing opaque beyond the hidden root is written. A hidden space can be created, tells its own user privately that it is waiting for every device, and starts writing when the last device updates.

Importing a backup into a hidden space gives every imported item a free row of the space, like any new entry, and keeps the item's original id inside its encryption, so importing the same backup again still finds and merges what is already there. A new `.tessera` backup carries the opaque rows, so restoring it on a fresh device keeps the hidden space. An ordinary import into another vault carries only the open space. An old backup still restores as before. Sync treats opaque rows like every other row and prunes only what a newer row supersedes; a device with only the ordinary space open stores, syncs and re-wraps them and never drops or repairs them.

### Locked saves through the inbox

When the hidden space was the last open space and the vault is locked, a save goes into the inbox as an opaque hidden record. It is sealed with ML-KEM to the hidden space's inbox key and stored like chaff: padded to a size bucket, with a new lineage vector, as the second row of a random single chaff id, so it adds no id. When the hidden space applies it, a new login takes the record's place on the same id (or, if that id already holds a row of the space, a free row of its own) and an update or a rejected record is overwritten in place with random bytes of the same size; discarding or deleting does the same. Every ordinary locked save also writes one decoy row of the same shape, and every device writes standalone decoys while locked: a random number on each lock (each further one with probability one half), one with probability one half on every locked autofill request or save prompt, and now and then on a sync received while locked. Decoys and hidden locked saves share one budget of 5 a day per device; decoys only go onto an existing free single row, never a fresh id, and stop when opaque bytes reach the byte ceiling. A device that already wrote 5 such rows on a day and then makes another hidden locked save shows one row more than a plain device can write that day; that stays visible until the hidden space next opens, so such rows appear in every vault and do not line up one for one with visible ordinary records. Two hidden saves that land on the same free row are both applied. The undo of a locked save names the record by the hash of its inner bytes, so it still works after a re-wrap or an app restart. The hidden space has its own inbox key pair, kept as hidden items in chaff-shaped rows; those rows pair with existing chaff rather than adding ids, and waits until every listed device understands opaque rows like all other opaque data. Until then a locked save is refused rather than stored where the ordinary space could see it.

A hidden record is applied only when the hidden space itself is unlocked; the ordinary space never applies or shows it. Discarding a hidden record overwrites it in place with random bytes of the same size. A hidden save leaves no local draft on the device. Which space was open last is kept only in memory. When the app does not know it, because Android stopped the app while it was locked, a locked save is not sent anywhere: it is held on the phone, sealed like an ordinary locked-save draft, and the next unlock asks "Keep the login for <site> you saved while Tessera was locked?" in whichever space opens, with the same words in the ordinary and the hidden space. Keep saves it into that space, Discard drops it, and the held copy is deleted either way.

## Traces outside the vault

- the diagnostics journal and the ordinary activity log say nothing about the hidden space: while a hidden space is open the journal keeps only lines that do not depend on the space (sync and background fetch results, network failures, nearby discovery and why the session locked), with the same text as in an ordinary session, so a hidden session leaves no gap; nothing about its entries, fills, saves, edits or errors is written, and locked saves and their application leave no journal line at all;
- the autofill index a locked phone fills from and the list of generated passwords are written only by the ordinary space: a hidden session keeps its generated passwords in memory, a locked phone after a hidden session offers only ordinary entries, and a password generated while locked after a hidden session is kept in memory and goes into the hidden space when it opens next, or is dropped when the ordinary space opens;
- a journal exported from a hidden session is deleted from the app's cache when the session ends;
- hidden entries use letter tiles or icons already cached for ordinary entries; no website icon is fetched for a hidden entry;
- Recent, search history, notifications, quick tiles, shortcuts and widgets see only the open space;
- the clipboard is cleared as usual, every copy made in a hidden space is marked sensitive and cleared, and secure fields disable keyboard learning;
- Android backup is disabled for the app, and `FLAG_SECURE` stays on while the hidden space is open;
- the devices list and the inbox do not expose hidden saves: hidden saves are opaque inbox records applied only by the hidden space, with no diagnostics lines;
- on Desktop, the tray, the quick window's history and portal tokens see only the open space; the app log never counts entries, and errors from the Hidden spaces screen are not logged.
