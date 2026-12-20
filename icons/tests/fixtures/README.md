# Recorded website icon fixtures

These files were fetched by hand once, on 2026-12-20, with the browser-like request headers in
`icons/src/web.rs` (`User-Agent: Mozilla/5.0 (X11; Linux x86_64) ... Chrome/140.0.0.0 Safari/537.36`,
`Accept-Language: en-US,en;q=0.9,ru;q=0.8`). Tests replay them through a fixture `Web`
implementation and never touch the network.

- `gosuslugi.ru` — a page whose declared icon is a 1x1 data placeholder and whose only usable icon
  is the 16x16 `/favicon.ico`; also has a wide Open Graph banner that is not an icon.
- `rutracker.org` — `/` redirects 301 to `/forum/index.php`; declares `favicon-32x32.png`,
  `favicon-16x16.png`, `favicon.ico`, `manifest.json` (its 192/256 icons return 403 Cloudflare
  challenges) and a `mask-icon` (403).
- `developer.mozilla.org` — `/` redirects 302 to `/en-US/`; declares an SVG `rel="icon"`,
  an apple-touch icon and a manifest.
- `web.dev` — a manifest at `/_pwa/web/manifest.json` with 72–512 px PNG icons.
- `esbuild.github.io` — declares `/favicon.svg` as `rel="icon"`.
- `en.wikipedia.org` — `/favicon.ico` with 48, 32 and 16 px frames plus an apple-touch icon.

Each `fixture.json` lists the recorded page chain (status and `Location`), response statuses,
content types and files. `index.json` maps site names to their fixture.
