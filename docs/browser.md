# Browser extension

The Tessera extension fills saved logins and cards and signs in with passkeys in Firefox and in Brave (and other Chromium browsers). It also makes strong passwords for sign-ups and offers to save or update a login after you sign in.

## Connect the browser

In Tessera Desktop open Settings > Browsers and press **Add to Firefox**. Firefox asks once whether to add the extension. Then a page opens and shows a six-digit code and Tessera Desktop asks "Allow this browser?" with the same code and the browser's name (unlock Tessera Desktop if it is locked; when its window is closed, a notification brings the request forward). Allow it only if the codes match. After that the browser is paired; Tessera Desktop lists paired browsers in Settings, where you can remove one at any time. Until a browser is paired, Tessera answers nothing to it: no logins, no search, no cards.

Browsers save passwords too, and their own suggestions are drawn over Tessera's menu. The same page therefore offers **Let Tessera do it alone**: the browser asks for the permission to change privacy settings, and Tessera switches off only the browser's offer to save passwords and, in Brave and other Chromium browsers, to save and fill cards. What the browser already holds stays in it. Removing the extension gives the setting back. If you chose **Not now**, the switch is in the browser's own settings. Until you decide, the Tessera button shows the same step at the bottom.

## Using it

- **Toolbar popup:** click the Tessera button or press **Ctrl+Shift+L** in Firefox or **Alt+Shift+T** in Brave and other Chromium browsers (change them in `about:addons` > Manage Extension Shortcuts or `brave://extensions/shortcuts`). In a login field, Alt+Down opens Tessera's menu from the keyboard. The popup shows whether Tessera is unlocked, puts the logins of the current site first ("Suggested for ...") and searches all your logins as you type. Enter fills the selected login; the arrow keys move; each row also copies the username, the password or the one-time code. Copied values leave the clipboard after 15 seconds if they are still there (not if you quit the browser before that).
- **In the page:** when you click or Tab into a sign-in, password, two-factor or card number field, Tessera's menu opens right under it with the matching logins or cards (the Tessera logo and the site sit in its header). Pick one with the mouse, or use Down and Up while the caret stays in the field and press Enter. Escape or a click elsewhere closes it, and it stays closed on that field until you click the field again or press Alt+Down. It also opens when a page focuses the field right after your click (a sign-in dialog, for example). Nothing opens when Tessera has no login for the site, when a page moves the focus by itself on load, or in search boxes, newsletter and comment forms, chat boxes and address forms without a card. While Tessera is locked, the menu offers Unlock Tessera once per page, and again whenever you click into a card field.
- **Two-step sign-ins:** when the username and the password are on separate pages (Google, Microsoft, Apple), the login you picked on the first page comes first on the next one, for five minutes, in the same tab and on the same site. A two-factor field gets the one-time code of that login.
- **Cards:** the card number, the holder, the expiry (one field or month and year, inputs or lists), the security code and the billing address of the card are filled in the form you clicked, on secure (https) pages only. A delivery address (under a "Delivery" or "Shipping" heading, or marked as shipping) is left alone. Separate first and last name fields get the saved name split in two, and a phone field that already shows a dialling code, or sits next to a dialling-code list, gets the number without its code. The country list is chosen first; when the page rebuilds the form after that, Tessera waits for it and fills the new fields, and if the page wipes the form a moment later, Tessera fills it once more unless you already typed in it. A card number alone is enough for the offer: an expiry or security code that shows up only after the number is filled for up to four seconds, until you type something yourself. Fields the page hides (transparent, clipped, moved off the screen or marked as hidden) get nothing. With no card saved, a click into a card field says so once per page. Cards are recognised by the same rules as on Android (`core/src/checkout.rs`).

## Payment forms of providers

Shops rarely keep the card fields in their own page. The provider (Stripe, Adyen and others) puts them in a frame of its own site, often one frame per field. Click into any of these fields: Tessera's menu opens under it and names both the site the card goes to and the page around it. The card goes only into

- the frame you clicked in, and
- the frames of the same provider that sit next to it in the same page, are visible and belong to the same form.

A frame of another site, a hidden frame and the provider's frame inside somebody else's frame get nothing. A holder's name or an address that the shop keeps outside the provider's frame is not filled together with the frame; click into it when the shop marks it as a card field, or type it.

| Provider | Fields | Filled | Checked |
|---|---|---|---|
| Stripe Checkout | in Stripe's own page | yes | live, Firefox |
| Stripe Checkout inside a shop | one frame | yes | live, Firefox |
| Stripe Card Element, Payment Element | one frame, expiry and code can slide in later | yes | live, Firefox |
| Stripe split elements | a frame per field | yes | local copy of the structure |
| Braintree Hosted Fields | a frame per field, hidden helper fields | yes | live, Firefox |
| Square | one frame | yes | live, Firefox |
| Checkout.com Flow | a frame per field, inside another frame | yes | live, Firefox |
| Mollie Components | a frame per field, hidden helper fields | yes | live, Firefox |
| CloudPayments widget | one frame | yes | live, Firefox |
| WooCommerce with Stripe | Stripe's own fields | expected | only as Stripe above |
| Adyen, PayPal card fields, Worldpay, Shopify, Paddle, YooKassa, T-Bank, Ameriabank and ArCa | frames or a page of their own | expected | not tried: no public test form was found |
| Any form in a sandboxed frame without an origin | one frame | no | copy by hand |

When a form refuses the number, the menu stays open with a button to copy the number, the expiry and the security code. When no menu appears at all, open the Tessera button: on a page that asks for a card it lists your cards, and on any page a search for the card's title finds them, each with the same copy buttons. Copied values leave the clipboard after 15 seconds.

## Passkeys

When a site offers "Sign in with a passkey" or "Create a passkey", Tessera answers instead of the browser's security key prompt. The passkeys are the same ones the phone keeps: a passkey made on the phone signs in on the computer and the other way round, because both sync as fields of a login.

- **Sign in:** a Tessera sheet opens in the top right corner with the passkeys of this site, by account. Pick one with the mouse, or press Enter on the selected one; Escape or Cancel stops. When Tessera has no passkey for the site, the browser's own prompt opens right away.
- **Passkey autofill:** on sites that suggest passkeys in the username field, your passkeys appear in Tessera's menu under the field, marked "Passkey". Picking one signs you in; nothing is typed into the field.
- **Create:** the sheet names the account and offers Save passkey. The passkey goes into the login of the same account on this site, or a new login named after the site, and the sheet says which ("Added to the login …", "Saved as a new login …"). When a login already held a passkey for the same account, the new one replaces it and the old one stays in the login's History.
- **Use a security key instead** hands the request to the browser, for a USB key or another device. Sites that ask only for key types Tessera does not make (anything but ES256) go to the browser without a sheet.
- **Locked:** the sheet offers Unlock Tessera and lists the passkeys as soon as Tessera is unlocked.

Passkeys are answered in the top page only; a sign-in inside a frame of the page goes to the browser.

A login matches when its website is the page's host (`www.` does not matter) or a subdomain of the same site, on the same port. A page without TLS (`http://`) gets only logins saved with `http://` and exactly that address, such as a router at `http://192.168.1.1`.

Nothing is filled when a page loads, only after you ask. Logins are filled only in the top page, its open shadow roots and frames of the same origin, never in a frame of another site. Cards also go into a payment provider's frame, but only one you clicked in (see above). A password only goes into the password field the core recognised, and a sign-up form is left for you.

The extension works while Tessera is unlocked on this computer, in Tessera Desktop for example. When it is locked, the popup and the menu in login fields say so and offer **Unlock Tessera**, which opens Tessera Desktop's quick window on its unlock form (over D-Bus, the way `tessera-desktop --quick` does). Your logins appear as soon as Tessera is unlocked, wherever you unlock it. The extension never asks for your master password. It only sees your ordinary entries: a hidden space is never searched, and while only a hidden space is open the popup says Tessera is locked.

The extension has no network access and keeps nothing. It talks to a small helper, `tessera-browser-host`, which the browser starts and which asks the Tessera daemon for what the page needs.

## How the browser finds Tessera

Tessera Desktop connects the browsers of this computer itself: at every start, and each time its window opens, it writes a small file with the place of `tessera-browser-host` into the folders where the browsers look for helpers. A file that already works, such as one from a package or Home Manager, is left alone. A Flatpak or Snap browser is kept apart from other programs and cannot reach the helper; Settings > Browsers says so. The exception is Firefox where the desktop portal can start helpers (Ubuntu's Firefox snap): Ubuntu then asks once more.

## Install on NixOS

The `tessera` package ships the helper, its browser manifests and the extension. Enable the helper in Home Manager:

```nix
programs.tessera-browser.enable = true;
```

This also installs the package for your user, so the extension itself is in `~/.nix-profile/share/tessera/browser` (or `/etc/profiles/per-user/$USER/share/tessera/browser`), with a `firefox` and a `chromium` folder; add it to the browser as below.

## Install on other distributions

Build the helper and the extension from this repository, then register the helper for your browsers:

```sh
cargo build --release -p tessera-browser-host
sudo install -m755 target/release/tessera-browser-host /usr/local/bin/
make -C extension build install-host HOST=/usr/local/bin/tessera-browser-host
```

`install-host` writes the manifest for Firefox, LibreWolf, Brave, Chromium and Chrome when their profile folder exists, and says which browsers it skipped (start that browser once and run it again). Tessera Desktop does the same by itself and covers more browsers. The daemon must be running, as described in [desktop.md](desktop.md); the helper finds it at `/run/tessera/tessera.sock` or at `TESSERA_SOCKET`.

## Add the extension to the browser

In Tessera Desktop, Settings > Browsers lists the browsers of the computer and says for each whether it is connected, has the extension but is not connected yet, or has none. **Add to Firefox** hands it the signed extension that comes with Tessera; Firefox asks whether to add it.

For development, or until the extension is in their store:

- **Brave, Chromium, Chrome:** open `brave://extensions` (or `chrome://extensions`), turn on Developer mode, choose Load unpacked and pick `extension/build/chromium`. It stays installed.
- **Firefox:** release Firefox keeps only signed extensions. To try an unsigned build, open `about:debugging`, choose This Firefox, Load Temporary Add-on and pick `extension/build/firefox/manifest.json`; it stays until Firefox restarts. Firefox Developer Edition, Nightly and ESR can install the unsigned package for good: set `xpinstall.signatures.required` to false in `about:config`, run `make -C extension xpi` and open `extension/build/tessera-firefox.xpi`.

## Security

- The page never sees your logins: the in-page menu lives in a closed shadow root and an extension frame the page cannot read. It opens only after your own click or Tab into the field, only reacts to real clicks and keys, and fills nothing if the page covered, hid or made it transparent. A page that watches for the menu can still tell that Tessera has a login or a card for it.
- The site comes from the browser's own address of the tab, never from the page, and it is checked again in the page right before filling. If the page navigated in between, nothing is filled.
- Card numbers and security codes leave Tessera only when you pick a card in the menu on a secure page, or copy them yourself. For a provider's frame both the page and the frame must be secure.
- To find the frames that belong together, Tessera sends a random number from the clicked frame to the page around it, which passes it only to its own visible frames of the same origin. The shop's page can see that this happens, not the card.
- Pairing: the extension keeps a random key in its own storage; Tessera stores only a digest of it and answers browser requests only with a paired key. The helper also refuses to run unless a browser started it.
- What pairing protects against: a program running as you that simply talks to Tessera's socket while Tessera is unlocked gets nothing. What it does not protect against: malware running as you can read the browser profile (and the key in it), the browser's memory or your keystrokes, or install a browser extension of its own. Against that, only locking Tessera helps.
- Passkeys: the private key never leaves the daemon. The page's request goes to the daemon, which checks that the site may use the passkey (the passkey's site must be the page's host or a parent domain of it that is not a public suffix, over https or on `localhost`), signs there and returns only the signature. A passkey is used or saved only after your own click or Enter in Tessera's sheet or menu, and nothing happens if the page covered or hid it. Tessera counts as having verified you, since it is unlocked.
- Nothing about a hidden space ever reaches the browser.

## When something does not work

- No menu under a field: no saved login matches this site, the window is private and the browser keeps extensions out of private windows, or (for cards) the page is not https. Open the Tessera button to see which.
- "Tessera can't be reached": open Tessera Desktop once on this computer, it connects the browser. The browser needs no restart.
- "Tessera is not running": open Tessera, on Windows from the Start menu, on macOS from Applications, on Linux from the program menu. On Linux its background part is a service of the system: if the message stays, restart the computer, or start the service yourself (`services.tessera` on NixOS, `tessera` elsewhere).
- "Tessera needs an update": the daemon is older than the extension.
- A page that keeps changing without end gets no menu until the next click; the daemon notes that, without the site.
- The daemon logs failed browser requests (without sites or values) to its journal: `journalctl -u tessera`.

## Tests

Origin matching lives in the core (`core/src/site.rs`, `core/src/save.rs`), the message checks in the helper (`extension/host`), and the daemon requests in `daemon/tests/daemon.rs`. `extension/tests/e2e.py` drives headless Firefox over Marionette against local test pages (classic, username-first with a reload, single-page steps, late rendering, shadow DOM, same-origin frames, show-password toggles, two-factor, sign-up, search and newsletter boxes, card checkouts with one-field and split expiry, a billing address next to a delivery address, a cross-origin payment frame) and checks what the pages really hold after a fill. It pairs the browser through the daemon socket like Tessera Desktop would, and runs extension pages in the browser's main process so it can read the popup:

```sh
python3 extension/tests/e2e.py --host "$(command -v tessera-browser-host)" --extension extension/build/firefox
```

`extension/tests/cards.py` does the same for payment forms in Firefox (`--browser firefox`) and Brave (`--browser brave`): one frame, a frame per field, fields that appear or widen later, nested frames, a frame that refuses the number, and pages and frames that try to collect a card unseen.

It needs a running daemon with a vault (the test VMs after `tessera demo`) and adds and removes its own test login.

The passkey logic lives in the core (`core/src/webauthn.rs`, tested against the WebAuthn specification's test vectors and passkeys the Android app made before the logic moved to the core). `extension/tests/passkeys.py` runs a small relying party that verifies registrations and sign-ins with the `fido2` library and drives Firefox (`--browser firefox`) or Brave (`--browser brave`) through creating, signing in, cancelling, the security-key fallback, a locked Tessera, a covered sheet and passkey autofill. `extension/tests/real_passkeys.py` registers and signs in on webauthn.io and passkeys.io.

## Updates of the Firefox extension

The extension in the package is signed by Mozilla but not listed in its store, so Firefox asks the address in `update_url` of `extension/browser/manifest.firefox.json` for newer versions. `extension/updates.py FOLDER` writes that list and the signed file next to it; the site workflow runs it. `extension/tests/signed.py --release` stops a package whose signed file is missing, unsigned or older than the source.
