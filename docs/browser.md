# Browser extension

The Tessera extension fills a saved login into the page you are on, in Firefox and in Brave (and other Chromium browsers). It is a first version: it fills sign-in forms of the top page and nothing else yet. Saving new logins, the generator, one-time codes and passkeys come later.

## How it works

Click the Tessera button in the toolbar or press **Ctrl+Shift+L** (change it in the browser's extension shortcut settings). The popup lists the logins saved for the site of the current tab, best match first. Pick one with the mouse, or press Enter for the first one; the arrow keys move between them.

- A login matches when its website is the page's host (`www.` does not matter) or a subdomain of the same site, on the same port. A page without TLS (`http://`) gets only logins saved with `http://` and exactly that address, such as a router at `http://192.168.1.1`.
- Nothing is filled when a page loads, only after you ask. Only the top page is filled, never a frame from another site, and only visible fields. A password only goes into a password field, and a sign-up form is left for you.
- The extension works while Tessera is unlocked on this computer, in Tessera Desktop for example. When it is locked, the popup says so; unlock Tessera in the app and open the popup again. The extension never asks for your master password.
- It only sees your ordinary entries: a hidden space is never searched, and while only a hidden space is open the popup says Tessera is locked.

The extension has no network access and keeps nothing. It talks to a small helper, `tessera-browser-host`, which the browser starts and which asks the Tessera daemon for the logins of one site at a time.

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

- Nothing from Tessera runs in a page until you open the popup; the extension asks only for the active tab (`activeTab`), `scripting` and `nativeMessaging`.
- The site comes from the browser's own address of the tab, never from the page, and it is checked again in the page right before filling. If the page navigated in between, nothing is filled.
- Only Tessera's own extension can start the helper: the browser checks the extension id from the helper's manifest, and the helper checks it again.
- The helper accepts only two kinds of small, strictly checked messages: the logins of one site, and the values of one login for that site. The daemon answers them only while a session is unlocked, and only with logins whose website matches.
- Any program running as you can ask the daemon for the login of a site it names while Tessera is unlocked, as with the ssh-agent; such a program could also read your browser's memory or install a browser extension of its own, so Tessera does not treat other programs of the same user as a boundary.

## Tests

Origin matching lives in the core (`core/src/site.rs`, `core/src/save.rs`), the message checks in the helper (`extension/host`), and the daemon requests in `daemon/tests/daemon.rs`. `extension/tests/e2e.py` drives headless Firefox over Marionette against a local test site and checks what the page really holds after a fill:

```sh
python3 extension/tests/e2e.py --host "$(command -v tessera-browser-host)" --extension extension/build/firefox
```

It needs a running daemon with a vault (the test VMs after `tessera demo`) and adds and removes its own test login.
