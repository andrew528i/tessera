# Security

Tessera guards passwords, so security reports get priority over everything else. Report a vulnerability privately, as [SECURITY.md](../SECURITY.md) describes.

## Cryptography

| What | How |
| --- | --- |
| Master password | Argon2id, 256 MiB, 3 passes, 4 lanes, unwraps the vault keys |
| Entries and files | AES-256-GCM with keys derived through HKDF-SHA512, one key per purpose and key epoch |
| Device identity | ML-DSA-87 key pair per device, its fingerprint is the device's name on the network |
| Transport | TLS 1.3 only, ML-KEM-1024 key exchange, raw ML-DSA-87 public keys, AES-256-GCM |
| Device list | Statements signed with the vault's ML-DSA-87 key, a new key epoch on every password change |
| Backups | One `.tessera` file, Argon2id from the master password entered at export time, AES-256-GCM over the whole content with the header as associated data |

No RSA or elliptic curves anywhere in the protocol.

Wrong master passwords slow down: after two wrong tries each further try waits longer, from 5 seconds up to 5 minutes. The wait is kept next to the vault, so restarting the app or the daemon does not clear it, and it covers unlocking, changing the master password, exporting and hidden space operations.

## One core everywhere

The vault, the sync protocol and the cryptography live in one Rust workspace. The phone links it through UniFFI, the computer runs it as `tesserad`, and the CLI, TUI and Tessera Desktop talk to the daemon over a Unix socket that only its owner can open. Form judgement and field reading for autofill, the lock and fill-session rules, import and the hidden space live in the same core, so the clients only present the rules.

## Entries merge, they do not overwrite

Each field carries a hybrid logical clock stamp, so concurrent edits on two devices merge field by field and settle without ping-pong. Version vectors decide what each side still lacks. Older versions stay in each entry's history.

## The device list is signed

Adding, renaming and removing devices are statements signed with the vault's ML-DSA-87 key. Even a locked device can check them, and only someone who knows the master password can change who belongs to the vault. A password change starts a new key epoch on every device.

## Pairing by the code of a new device

The code a new device shows holds the fingerprint of its ML-DSA-87 key, a random 256-bit secret, a port and up to three addresses, packed small so that a cheap webcam can read it. Its name and kind come later, over the connection, once the other device has proven the secret. It is valid for five minutes and for the first device that proves the secret.

- **Who is who:** the connection is the usual TLS 1.3 with ML-KEM-1024 and ML-DSA-87 keys on both sides. The device with the vault accepts only the key from the code. The new device accepts the other one only with an HMAC-SHA512 over both fingerprints under the secret, compared in constant time, and proves the secret the same way before it gets anything. The secret itself never crosses the network.
- **Who agrees:** the vault has to be open in its ordinary space, and the device asks once, with the name and kind of the new one. The answer signs one statement for exactly that key; the vault keys are not kept waiting.
- **How they find each other:** after the scan the device with the vault calls the addresses in the code, but only those on its own networks, never host names or the internet. It also announces itself over mDNS under a tag made from the secret, which only the new device recognises. If a firewall swallows that too, the new device tries the hosts its system has just heard from (the neighbour table): only private and link-local addresses, at most 32 of them, only TCP port 7700 and only while a code is on the screen. Before a host has proven the secret it learns the public key of the new device and nothing else.

What this does not close:

- **Somebody photographs the code.** From the same network they can answer first and pull the new device into a vault of their own. They get nothing from yours: the new device says through which device it joined before you type anything, your password does not open their vault, "Start over" leaves it, and your own device reports that the code was already used.
- **Somebody makes you scan their code.** If you agree to add their device, it gets an encrypted copy of the vault, and what remains is the strength of the master password. That is why the question names the device and says that it gets everything, why codes are read only by Tessera's own scanner or from a pasted link, and why the device has to be on your network. Remove a device you do not know and change the master password.

There is no number to compare on both screens: the scanned code already ties the two devices together, and a number would stop neither of these.

## A locked device still relays

Phones fetch encrypted changes in the background without the master password and decrypt them on the next unlock. A locked device stores, syncs and re-wraps opaque rows without opening them. Locked saves wait in the inbox and are applied at the next unlock, only for the space that made them.

## Network exposure

- **Sync traffic:** someone on your network can see that two devices talk and how much they exchange, never what.
- **Website icons:** to show a website's icon, the app asks that website directly, the same way a browser would. No third party is involved, and no icon is fetched for a hidden entry.
- **Push wake-ups:** while background sync is on, the phone gets a push token from Google's Firebase Cloud Messaging and shares it only with your own computers, so they can wake the phone when the vault changes. A wake-up message carries no vault data.
- **No server, no analytics:** there is no Tessera account or Tessera server, no ads, no analytics and no tracking.

## Windows

On NixOS the daemon runs as a system user of its own, so another program you start cannot reach its memory or its files. On Windows Tessera installs without an administrator, and the price is that the daemon runs as you. Its pipe and its files refuse every other account of the computer, and the vault on the disk is always encrypted, but Windows does not separate programs of one person from each other: a malicious program running as you could read the memory of an unlocked Tessera, talk to it in its place, or delete the encrypted vault. Locking wipes the keys, so keep auto-lock on; Tessera also locks together with Windows, before sleep and when another person signs in.

## Hidden space

A second password, and any number of further ones, can each open a separate set of entries inside the same vault. The aim is that one copy of the vault does not prove the spaces exist, not that nobody suspects them. Several copies taken over time (backups, the sync server's copy at two moments) can prove that a hidden space was used, and it does not protect against malware or a watched screen. The full threat model, storage and limits are in [hidden-space.md](hidden-space.md).

## What Tessera does not do

- It cannot recover a forgotten master password. There is no reset link and no recovery key; keep the password, and a backup, somewhere safe.
- It cannot protect a device that is already compromised while the vault is unlocked on it.
- It does not protect against a person who watches the screen while a hidden space is open, or against malware on the device.

## Reporting

Please report security issues privately, see [SECURITY.md](../SECURITY.md). Weaknesses that need an already compromised and unlocked device are out of scope.
