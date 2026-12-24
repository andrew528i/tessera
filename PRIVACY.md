# Privacy policy

Tessera is a password manager that keeps your data on your own devices. There is no Tessera account and no Tessera server, so there is nobody on our side who could read, sell or lose your data.

## What stays on your devices

- **Your vault.** Logins, passwords, notes, cards, SSH keys, passkeys, one-time code secrets and attachments are encrypted with your master password and stored only on the devices you add to the vault. A hidden space, if you create one, lives in the same encrypted vault and does not leave your devices either.
- **Sync.** Your devices talk to each other directly over your own network, encrypted end to end. No copy of the vault passes through anyone else.
- **Backups.** An encrypted backup is written only to the file you pick, and it opens only with your master password.
- **Codes from SMS and notifications.** The build from GitHub (`full`) can read an incoming SMS to suggest the one-time code in it. With your permission it can also read one-time codes and confirmation links in notifications from mail apps, and offer the code while you type. A code is kept in memory for five minutes, appears only on your device and your own computer if you allow sending it there, and is never saved. The Google Play build (`play`) does not read SMS or notifications at all.
- **Camera.** The camera is used only to scan the QR code that adds a device, and the picture never leaves the phone.
- **Browser extension.** The optional extension for Firefox and Brave reads the address of the tab and the form fields of the pages you open, to put its icon into sign-in and payment fields, and asks Tessera on the same computer for matching logins or cards through a small helper the browser starts. When a site asks for a passkey, the extension passes the site's request to Tessera, which signs it on the computer; the passkey's private key never reaches the browser. It has no network access of its own and keeps no logins, cards or passkeys; nothing it handles leaves the computer. A browser gets answers only after you allow it in Tessera Desktop with a six-digit code shown in both places; the extension keeps a random pairing key in the browser's own storage, and Tessera keeps only a digest of it. You can remove a paired browser in Tessera Desktop's Settings.
- **Diagnostics.** The app keeps a short technical log in its own storage on the phone to help with bug reports. It notes things like which website or app asked for autofill and the name of the entry that was offered, but never a password, code or other secret, and it is never sent anywhere. You can share it yourself if you want help.

## What leaves your devices

- **Website icons.** To show a website's icon, the app asks that website for it directly, the same way a browser does. The website sees a request from your device, nothing about your vault.
- **Wake-ups through Firebase Cloud Messaging.** While background sync is on, which it is by default and you can change in Settings, the phone gets a push token from Google's Firebase Cloud Messaging and shares it only with your own computers, so they can wake the phone up when something changes. A wake-up message carries no vault data. Google's handling of it is covered by the [Google Privacy Policy](https://policies.google.com/privacy).

Tessera has no ads, no analytics and no tracking, and it does not collect, sell or share personal data.

## Deleting your data

Settings, This phone, Reset Tessera takes the phone out of the vault and deletes everything Tessera stored on it. Uninstalling the app does the same. Your other devices keep their copies until you reset them too.

## Children

Tessera is not directed at children under 13.

## Changes and contact

Changes to this policy are published in this file, and its history is public in the repository. Questions go to [GitHub issues](https://github.com/andrew528i/tessera/issues), and security reports follow [SECURITY.md](SECURITY.md).

Last updated: 24 December 2026.
