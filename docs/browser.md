# Browser extension

The Tessera extension fills saved logins and cards in Firefox and in Brave (and other Chromium browsers). Saving new logins, the generator and passkeys come later.

## Using it

- **Toolbar popup:** click the Tessera button or press **Ctrl+Shift+L** (change it in the browser's extension shortcut settings). The popup shows whether Tessera is unlocked, puts the logins of the current site first ("Suggested for ...") and searches all your logins as you type. Enter fills the selected login; the arrow keys move; each row also copies the username, the password or the one-time code. Copied values leave the clipboard after 15 seconds if they are still there.
- **In the page:** on sign-in, password, two-factor and payment fields Tessera shows its small icon inside the field. Click it, or press Alt+Down in the field, and pick a login or a card from the menu. Search boxes, newsletter and comment forms, chat boxes and address forms without a card never get the icon.
- **Two-step sign-ins:** when the username and the password are on separate pages (Google, Microsoft, Apple), the login you picked on the first page comes first on the next one, for five minutes, in the same tab and on the same site. A two-factor field gets the one-time code of that login.
- **Cards:** the card number, the holder, the expiry (one field or month and year, inputs or lists), the security code and the billing address of the card are filled in the form you clicked, on secure (https) pages only.

A login matches when its website is the page's host (`www.` does not matter) or a subdomain of the same site, on the same port. A page without TLS (`http://`) gets only logins saved with `http://` and exactly that address, such as a router at `http://192.168.1.1`.

Nothing is filled when a page loads, only after you ask. Only the top page, its open shadow roots and frames of the same origin are filled, never a frame of another site: card fields inside a payment provider's frame (Stripe, Adyen and the like) cannot be filled, copy the card number from the Tessera app instead. A password only goes into the password field the core recognised, and a sign-up form is left for you.

The extension works while Tessera is unlocked on this computer, in Tessera Desktop for example. When it is locked, the popup says so; unlock Tessera in the app and open the popup again. The extension never asks for your master password. It only sees your ordinary entries: a hidden space is never searched, and while only a hidden space is open the popup says Tessera is locked.

The extension has no network access and keeps nothing. It talks to a small helper, `tessera-browser-host`, which the browser starts and which asks the Tessera daemon for what the page needs.

## Install on NixOS

The `tessera` package ships the helper, its browser manifests and the extension. Enable the helper in Home Manager:

```nix
programs.tessera-browser.enable = true;
```

With `services.tessera` enabled the extension itself is in `/run/current-system/sw/share/tessera/browser`, with a `firefox` and a `chromium` folder; add it to the browser as below.

## Install on other distributions

Build the helper and the extension from this repository, then register the helper for your browsers:

```sh
cargo build --release -p tessera-browser-host
sudo install -m755 target/release/tessera-browser-host /usr/local/bin/
make -C extension build install-host HOST=/usr/local/bin/tessera-browser-host
```

`install-host` writes the manifest for every browser it finds in your home folder: Firefox, Brave, Chromium and Chrome. The daemon must be running, as described in [desktop.md](desktop.md); the helper finds it at `/run/tessera/tessera.sock` or at `TESSERA_SOCKET`.

## Add the extension to the browser

- **Brave, Chromium, Chrome:** open `brave://extensions` (or `chrome://extensions`), turn on Developer mode, choose Load unpacked and pick `extension/build/chromium`. It stays installed.
- **Firefox:** release Firefox keeps only signed extensions. Until Tessera is signed, open `about:debugging`, choose This Firefox, Load Temporary Add-on and pick `extension/build/firefox/manifest.json`; it stays until Firefox restarts. Firefox Developer Edition, Nightly and ESR can install the unsigned package for good: set `xpinstall.signatures.required` to false in `about:config`, run `make -C extension xpi` and open `extension/build/tessera-firefox.xpi`.

## Security

- The page never sees your logins: the in-page icon and menu live in a closed shadow root and an extension frame the page cannot read. The menu only reacts to real clicks and keys, and it fills nothing if the page covered, hid or made it transparent.
- The site comes from the browser's own address of the tab, never from the page, and it is checked again in the page right before filling. If the page navigated in between, nothing is filled.
- Only Tessera's own extension can start the helper: the browser checks the extension id from the helper's manifest, and the helper checks it again.
- The helper accepts only a few small, strictly checked messages, and the daemon answers them only while a session is unlocked. Fills are tied to the site of the page; search and copy cover your logins (never notes, cards' secrets outside a fill, or a hidden space).
- Any program running as you can ask the daemon the same questions while Tessera is unlocked, as with the ssh-agent; such a program could also read your browser's memory or install a browser extension of its own, so Tessera does not treat other programs of the same user as a boundary.

## Tests

Origin matching lives in the core (`core/src/site.rs`, `core/src/save.rs`), the message checks in the helper (`extension/host`), and the daemon requests in `daemon/tests/daemon.rs`. `extension/tests/e2e.py` drives headless Firefox over Marionette against local test pages (classic, username-first with a reload, single-page steps, late rendering, shadow DOM, same-origin frames, show-password toggles, two-factor, sign-up, search and newsletter boxes, card checkouts with one-field and split expiry, a cross-origin payment frame) and checks what the pages really hold after a fill. It runs extension pages in the browser's main process so it can read the popup:

```sh
python3 extension/tests/e2e.py --host "$(command -v tessera-browser-host)" --extension extension/build/firefox
```

It needs a running daemon with a vault (the test VMs after `tessera demo`) and adds and removes its own test login.
