# Import source logos

Small local logo assets used by the import source lists. No logo is hotlinked at runtime.

| Source | Asset key | Origin | License / notice |
| --- | --- | --- | --- |
| Tessera | `tessera` | `docs/logo.svg` in this repository | GPL-3.0-or-later, same as Tessera |
| KeePassXC | `keepassxc` | Simple Icons `keepassxc` | Simple Icons CC0 1.0; KeePassXC name and mark are trademarks of the KeePassXC team |
| 1Password | `1password` | Simple Icons `1password` | Simple Icons CC0 1.0; 1Password mark is an AgileBits trademark |
| Bitwarden | `bitwarden` | Simple Icons `bitwarden` | Simple Icons CC0 1.0; Bitwarden mark is a Bitwarden trademark |
| Safari / Apple Passwords | `apple` | Simple Icons `safari` | Simple Icons CC0 1.0; Safari and Apple are Apple trademarks |
| Chrome | `chrome` | Simple Icons `googlechrome` path split into the four Chrome brand colours (red, green, yellow, blue with a white ring) | Simple Icons CC0 1.0; Google Chrome is a Google trademark |
| Chromium | `chromium` | Simple Icons `googlechrome` path, recoloured for the Chromium fallback | Simple Icons CC0 1.0; Chromium is a Chromium Project trademark |
| Firefox | `firefox` | Simple Icons `firefoxbrowser` | Simple Icons CC0 1.0; Firefox is a Mozilla trademark |
| LibreWolf | `librewolf` | Simple Icons `librewolf` | Simple Icons CC0 1.0; LibreWolf mark is a LibreWolf trademark |
| Brave | `brave` | Simple Icons `brave` | Simple Icons CC0 1.0; Brave is a Brave Software trademark |
| Vivaldi | `vivaldi` | Simple Icons `vivaldi` | Simple Icons CC0 1.0; Vivaldi is a Vivaldi Technologies trademark |
| Microsoft Edge | `edge` | Simple Icons `microsoftedge` | Simple Icons CC0 1.0; Microsoft Edge is a Microsoft trademark |
| Opera | `opera` | Simple Icons `opera` | Simple Icons CC0 1.0; Opera is an Opera trademark |
| Samsung Internet | `samsung-internet` | Custom globe mark created for Tessera (no Simple Icons entry) | GPL-3.0-or-later, same as Tessera; Samsung Internet is a Samsung trademark |
| DuckDuckGo | `duckduckgo` | Simple Icons `duckduckgo` | Simple Icons CC0 1.0; DuckDuckGo is a DuckDuckGo trademark |
| Vanadium | `vanadium` | Google Material Icons `public` glyph | Apache License 2.0; Vanadium is a GrapheneOS project name |
| Other browsers row | `browser` | Custom neutral globe glyph created for Tessera | GPL-3.0-or-later, same as Tessera |

Source of the Simple Icons marks: <https://simpleicons.org> / <https://github.com/simple-icons/simple-icons> (CC0 1.0 Universal).
Material Icons: <https://fonts.google.com/icons> (Apache License 2.0).
The marks are used only to identify the source the user is importing from, not to suggest endorsement.

Platform-specific copies live in `desktop/qml/icons/source-*.svg` and
`android/app/src/main/res/drawable/ic_source_*.xml`. When a browser is installed,
Android uses its `PackageManager` app icon and the desktop uses the icon named by
its `.desktop` file and icon theme; the bundled assets are the fallback.
Both platforms draw every source icon, including installed app icons, inside the same
dark rounded-square tile with the same size and inner padding.
