# Android

The app runs on Android 13 and newer. Passkeys and Credential Manager need Android 14 and newer.

## Two builds

The app comes in two builds that differ in the code permissions:

- **`full`**, the APK from GitHub and the one you build yourself. It can read an incoming SMS to offer the one-time code in it, and with your permission it reads one-time codes and confirmation links from notifications (Gmail and other mail apps). Both are optional and off until you allow them.
- **`play`**, the build on Google Play. It has no SMS permission and no notification listener at all, and no screen, permission row or text about codes from SMS or notifications. Everything else is the same.

SMS codes and mail codes from notifications are `full` only.

## Install

- **Google Play:** join the closed test from the Play listing. The `play` build is the one installed from there.
- **GitHub:** download the `full` APK from the releases, or build it from source as [building.md](building.md#android) describes. Android asks to allow installs from the app you open it from.

On first start, create a new vault (optionally with a hidden space, see below), join a vault from another device with a QR code or link, restore a Tessera backup, or move from another password manager, which creates a vault and goes straight to the import. The phone is named after its model; Devices renames it.

The list then starts with Next steps: turn on autofill, unlock with biometrics when the phone has a fingerprint or face enrolled, add another device, and bring your passwords. Each one disappears when it is done or closed, Hide puts them all away, and Settings → Show next steps brings them back. Turn on autofill opens the Set up Tessera screen (choose Tessera in Settings → Passwords, passkeys and accounts); once autofill is on, Try autofill opens a sample sign-in form inside Tessera that fills a sample login, never one of yours. None of this needs Google Play services: the QR scanner is built in.

## Autofill and saving

- Tessera fills logins in apps and in Chrome, Vanadium and other browsers. Suggestions appear as a list under the field or as chips above the keyboard, whichever your keyboard supports.
- Suggestions appear only where there is evidence for them. A login needs an autofill hint (username, password, email), a password field in the same form, or a login-looking field (an email or login label, an email input) on a screen that is clearly about signing in or up (its title or buttons, an earlier step of the same sign-in, or a login screen of the app). A code needs a code hint, a code label or a code screen; a card needs card fields (see checkout below). Everything else gets no suggestion, no chip and no save prompt; Touch and hold in the field and choose Autofill to ask for one anyway.
- As a safety net some fields never get a guessed suggestion, in all nine languages: amounts, sums, prices, quantities and currencies (and decimal inputs), IBANs, account numbers, transfers, recipients and payees, payment purpose and references, messages, chats, replies, comments, notes and descriptions, search and filter fields, coupons, promo codes and gift cards, and contact names. A username or password hint, or a password field in the same form, still wins over such a label.
- Touch and hold an entry and slide to the username, password or code you need. In the vault list it is copied; in the autofill picker it goes into the field you came from.
- Field reading and form judgement live in the Rust core: hints, input types, labels and visible text in nine languages. It tells a login from a phone number, a date, a name or a search field, tells a new password from a current one, and links an app-saved login to its verified website domains.
- A strong password is offered on sign-up and password-change forms. It is filled at once and saved after you submit, so it is never lost halfway through a form. Backing out without submitting keeps it in the generated password history.
- New and changed logins trigger one Tessera save sheet after the site accepted them; the sheet updates the existing login when the site changed or reset its password, and keeps the old password in History. A password-only reset page picks the matching login instead of creating one without a username.
- Wi-Fi passwords typed in Android Settings are offered for saving, named after the network.
- The save sheet puts a new login into a group of your choice, and the save sheet and the login editor list recently generated passwords, so one made for a form you left can still be used.
- Passkeys and passwords for apps work through Credential Manager on Android 14 and newer. The passkeys themselves are made and used by the Rust core, the same code the browser extension uses on the computer, so a passkey saved on the phone signs in there too and the other way round.
- One-time codes shown in separate boxes are filled one character per box, in order.
- Picking a card in a payment form fills the number, the holder, the expiry and the security code. In a checkout form the card's billing address fills the billing fields: name, email, phone, address lines, city, region, postal code and country, lists included; shipping fields are left alone.
- When Chrome has its own autofill turned on instead of Tessera, one plain sentence names Chrome's setting "Autofill using another service" and opens it when the browser allows. It can be hidden for good; a row in Settings → Autofill keeps the state.
- While the vault is locked, filling asks for the master password only after you pick a login or entry. A save made while locked waits in the inbox and is applied when you unlock Tessera.

## Lock and appearance

- **Lock Tessera:** When I leave Tessera, After 1, 3, 5 or 15 minutes, After 1 hour, When the screen turns off, or Only when the phone restarts. After 3 minutes by default. Until then, suggestions fill without asking.
- After a fill with the master password, a short fill session keeps filling the same site or app for up to one idle minute, and five minutes in total.
- Biometric unlock wraps only the ordinary space's key. Lock now locks at once.
- **Theme:** System, Light or Dark. System follows the phone. The light theme covers every screen, sheet and dialog.
- Blocked screenshots and a blurred preview in recent apps.
- Website icons are fetched from the sites themselves like a browser does, shared between your devices through the vault, and never fetched for hidden entries.
- Codes from SMS (`full` only): a code is offered above the keyboard as soon as it arrives and stays in memory for five minutes. It is never saved. A code can also be copied from the notification, and sent to your computer when it is on the same network.
- Codes from notifications (`full` only): optional notification access, off by default, reads one-time codes and confirmation links from Gmail and other mail apps, offers the code while you type and keeps it in memory for five minutes. A notification offers to copy the code, and a code can be relayed to your computer. The journal records the app name, never the digits.

## Organize

- Tags such as 2FA, Passkey, Wi-Fi, App, Note and Card, with a filter that appears while you search.
- Notes in Markdown: headings, lists, checklists, tables and links, rendered with nothing loaded from the network; links open only when you tap them. A note that looks like Markdown is detected and turned on, and Formatting (Markdown) in the editor always wins. Search finds notes by words in their body, and a title despite a typo or skipped letters. Tapping a checklist box ticks the item in the note text, as an edit with History and Undo.
- Cards take an optional Billing address in the editor, for checkout forms; the details show it only when it has something in it.
- Groups: rename, reorder, and delete. Deleting a group asks whether its entries move to another group or to the trash; an empty group gets a plain confirmation. An Undo snackbar recreates the group and its entries.
- Multi-select: hold an entry, choose Select, then tap others. The selection bar offers Select all, Move to group and Move to trash, one synced change with Undo.
- Trash keeps entries for 30 days; restore one or empty the trash.
- History shows earlier versions of an entry and restores any of them.
- The editor checks what you type and never drops a character: a card number with letters or the wrong length, an impossible expiry date or a website without a domain gets a warning under the field, and saving asks to fix it or Save anyway. The card number is grouped as you type and shows the card type. A 2FA key that is not a key gets one plain sentence and is not saved. Save on an empty new entry stays off and says why.
- Password check finds reused and weak passwords. The generator makes passwords and passphrases and keeps a history until a login takes one.
- A Quick Settings tile and a home-screen widget search the vault without opening the app.

## Hidden space

Create one with one quiet line under the master password step when making a vault, or later by long-pressing the Settings title, which opens the Hidden spaces screen (it is not in the Settings list, so it does not advertise itself). There you create any number of spaces with only the new hidden password twice, and delete one after entering its password and confirming. Inside a hidden space the same screen deletes that space and returns to the unlock screen. Each hidden password must differ from the ordinary one and from the other hidden passwords, and is never stored for biometric unlock. Only one space is open at a time; locking returns to the unlock screen. Deleting takes effect on this phone at once, other devices drop the space when they next sync, and copies made earlier (backups, devices that have not synced yet) can still open it with its password. The hidden space tells only its own user when deniability gets weaker. When a device of the vault runs an older version, a hidden space cannot change until it updates; inside the space a line names those devices, and one that is no longer used can be removed in Devices with the master password. Read [hidden-space.md](hidden-space.md) for what it protects against and its limits.

## Backup, reset and privacy

- Settings → Export writes an encrypted `.tessera` backup; restoring or importing works as [import.md](import.md) describes.
- Settings → This phone → Reset Tessera takes the phone out of the vault and clears only Tessera's own data, nothing else on the phone.
- Background sync runs over Wi-Fi (an unmetered network) every three hours, and when you open the app if the last fetch was a few minutes ago; Settings shows it as "Background sync — Over Wi-Fi". Nothing runs in the background on mobile data: there is no relay, so the phone catches up when it next meets another device of the vault on the same local network. Attached files move only over Wi-Fi: they are downloaded on the next Wi-Fi sync or when you open one (that fetches just that file, if a device that has it is reachable), and files you add on mobile data stay on the phone and are uploaded on the next Wi-Fi sync. "Sync now" on mobile data syncs entries but not attachments. Nothing is fetched in the background while roaming. Sync can be turned off in Settings. Optional push wake-ups come from your own computers and carry no vault data.
- The app keeps a short diagnostics journal in its own storage for bug reports. It never records a password or code, and it is never sent anywhere.
- No ads, no analytics, no tracking. See [PRIVACY.md](../PRIVACY.md).

The interface is available in English, Russian, German, Spanish, French, Italian, Japanese, Polish and Brazilian Portuguese. "Tessera" is never translated.
