# Sync and devices

Tessera has no server. Every phone and computer you add keeps a full encrypted copy of the vault and syncs with the others directly.

## How the mesh works

- Every device syncs with every other device it can reach, found by its key over mDNS, without fixed host names. Addresses change; keys do not.
- Devices talk over TLS 1.3 with ML-KEM-1024 key exchange and ML-DSA-87 identities. A device's fingerprint is its name on the network.
- A computer can serve the others with `services.tessera.listen.enable = true` in the NixOS module, on TCP port 7700 by default. A device without a host name offers its local network address.
- Devices never need to be on the same network at the same time. Each one keeps the full vault and syncs whenever it meets another one again.

## Pairing a device

Any device of the vault can bring in a new one. Both have to be on the same network, and it does not matter which of them shows the code:

- **The new device shows a code.** On a computer choose "I already use Tessera on another device" and a QR code appears at once; a phone can show one too. On a device that has the vault open Devices → Add a device and scan it, with the phone or with a computer's camera. It asks once, with the name of the new device, and then copies the vault over. The code lasts five minutes, renews itself on the screen and works once.
- **The device with the vault shows a code.** Devices → Add a device, or `tessera device add` on a computer. Scan it on the new device. It lasts five minutes and works for one device.

Every code also exists as a link, for computers without a camera. The new device then asks for the master password and says through which device it joined; until the vault is opened there, "Start over" leaves it again.

After the scan both devices try to reach each other, so it is enough when one of them lets connections in. If that cannot work, Tessera says why: a phone on mobile data hears at once that it needs the same Wi-Fi, and the code it scanned stays valid, so it goes on by itself when the network is there. Without an answer it names the likely reasons: another Wi-Fi or a guest network, a VPN on one of them, a firewall on the computer.

A computer that joined keeps accepting connections from the other devices, otherwise a phone could not sync with it later; Settings → Let other devices connect turns that off. Right after pairing the other device checks that it can really get in. If a firewall is in the way, Tessera says so under Devices, with the line that opens it:

| System | Line |
| --- | --- |
| NixOS | `services.tessera.listen.enable = true;` (opens TCP 7700 and UDP 5353) |
| firewalld | `sudo firewall-cmd --permanent --add-port=7700/tcp && sudo firewall-cmd --permanent --add-service=mdns && sudo firewall-cmd --reload` |
| ufw | `sudo ufw allow 7700/tcp && sudo ufw allow 5353/udp` |

Adding, renaming and removing devices are statements signed with the vault's ML-DSA-87 key. Even a locked device can check them, and only someone who knows the master password can change who belongs to the vault. Removing a device means it can no longer sync.

## Merging

- Entries merge field by field, not as whole documents. Each field carries a hybrid logical clock stamp, so concurrent edits on two devices settle without ping-pong, and version vectors tell each side what the other still lacks.
- Every change to an entry keeps the earlier version in History.
- Deleted entries move to the trash and wait 30 days before they are purged on the next open after that.
- Groups, tags and website icons sync the same way. Website icons are small records outside the entry list.
- A card with a billing address is stored in a newer entry format. A device still on 1.2 keeps such a card untouched, without showing or changing it, and asks to update; every other entry stays usable there.

## Locked devices and background sync

- A locked device still relays encrypted changes for others and stores what it receives; it decrypts them on the next unlock, without the master password.
- On Android, background sync runs every three hours on Wi-Fi (an unmetered network), by default on and can be turned off in Settings; the row says "Over Wi-Fi". Sync is direct between devices with no relay: on mobile data nothing runs in the background, and the phone catches up when it next meets another device of the vault on the same local network. Opening the app also catches up from a reachable device if the last fetch was a few minutes ago. Attached files move only over Wi-Fi: they are downloaded on the next Wi-Fi sync or when you open one (that fetch brings just that file, if a device that has it is reachable); files added on mobile data stay on the phone and are uploaded on the next Wi-Fi sync, and "Sync now" on mobile data syncs entries only. While roaming, nothing is fetched in the background.
- Optional push wake-ups: your own computer can wake the phone through Google's Firebase Cloud Messaging when the vault changes. The phone shares its push token only with your computers, and a wake-up message carries no vault data.
- A save made while the vault is locked waits in the inbox and is applied at the next unlock. The hidden space has its own opaque inbox, described in [hidden-space.md](hidden-space.md).

## Backups are separate

Sync is between devices that are still in the vault. An encrypted `.tessera` backup is a file you keep, and restores a vault on a new phone or merges into a vault in use: see [import.md](import.md).

## Devices and reset

- Settings → Devices (or `tessera device list`) shows the devices of the vault; rename or remove one there.
- In the apps each device shows its version ("Older version" for one from before 1.3) and when the vault last heard from it, directly or through another device. A device that needs an update, or has not been seen for 30 days, is marked and can be removed right from its row.
- Settings → Sync now, or `tessera sync`, syncs at once.
- Settings → This phone → Reset Tessera takes the phone out of the vault and clears only Tessera's own data. Your other devices keep their copies.
- If the master password was changed on two devices at the same moment, some changes on one device may have been saved under the other password; `tessera recover` brings them back.
