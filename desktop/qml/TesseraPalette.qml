import QtQuick
import "Theme.js" as ThemeJs

QtObject {
    readonly property bool dark: ThemeJs.state().dark
    readonly property color window: dark ? "#141619" : "#f4f5f7"
    readonly property color base: dark ? "#1c1f23" : "#ffffff"
    readonly property color button: dark ? "#1c1f23" : "#edeff2"
    readonly property color midlight: dark ? "#23272c" : "#e8eaee"
    readonly property color mid: dark ? "#282c32" : "#dde0e5"
    readonly property color windowText: dark ? "#edeff2" : "#16181b"
    readonly property color buttonText: dark ? "#edeff2" : "#16181b"
    readonly property color placeholderText: dark ? "#8c919a" : "#626873"
    readonly property color faint: dark ? "#666c76" : "#6f7580"
    readonly property color highlight: dark ? "#3d8bfd" : "#2f6feb"
    readonly property color highlightedText: dark ? "#ffffff" : "#ffffff"
    readonly property color selection: dark ? "#262c35" : "#e6e9ef"
    readonly property color danger: dark ? "#f05252" : "#d93a3a"
    readonly property color warning: dark ? "#f5b544" : "#b0730a"
    readonly property color success: dark ? "#34c759" : "#1f9d4d"
    readonly property color synced: dark ? "#6fc28b" : "#2a8a52"
    readonly property color letter: "#edeff2"
    readonly property color logoTile: "#f2f3f5"
    readonly property color logoBorder: dark ? "#474e59" : "#c5cbd3"
    readonly property color backdrop: dark ? "#38000000" : "#29000000"
    readonly property color scrim: "#8c000000"
    readonly property var tagOrder: ["note", "card", "ssh", "wifi", "app", "totp", "passkey", "files"]
    readonly property var tagLabels: ({ "note": "Note", "card": "Card", "ssh": "SSH key", "wifi": "Wi-Fi", "app": "App", "totp": "2FA", "passkey": "Passkey", "files": "Files" })
    readonly property var tagTints: dark
        ? ({ "note": "#f5b544", "card": "#f2876b", "ssh": "#9bb0c9", "wifi": "#3d8bfd", "app": "#4fc1c9", "totp": "#6fc28b", "passkey": "#b794f6", "files": "#8c919a" })
        : ({ "note": "#b0730a", "card": "#cc583a", "ssh": "#4c6b8a", "wifi": "#2f6feb", "app": "#16858d", "totp": "#2a8a52", "passkey": "#7b4fd1", "files": "#626873" })
    readonly property var tiles: ["#4a6178", "#4f6b5c", "#7a5c45", "#746843", "#46696e", "#5f6670", "#6e504a", "#56664a", "#3f5a73", "#6b6250"]

    readonly property int fontTiny: 10
    readonly property int fontCaption: 11
    readonly property int fontSmall: 12
    readonly property int fontBody: 13
    readonly property int fontLarge: 15
    readonly property int fontTitle: 17
    readonly property int fontHeadline: 22
    readonly property int fontDisplay: 28

    readonly property int spaceXxs: 2
    readonly property int spaceXs: 4
    readonly property int spaceS: 6
    readonly property int spaceM: 8
    readonly property int spaceL: 10
    readonly property int spaceXl: 12
    readonly property int spaceXxl: 16
    readonly property int spaceHuge: 24

    readonly property int radiusXs: 2
    readonly property int radiusS: 6
    readonly property int radiusM: 8
    readonly property int radiusL: 12

    readonly property int controlHeight: 34
    readonly property int controlHeightCompact: 32
    readonly property int controlHeightSmall: 26
    readonly property int fieldHeight: 34
    readonly property int pageMargin: 16
    readonly property int pageWidth: 680
    readonly property int dialogPadding: 18
    readonly property int sheetPaddingV: 14
    readonly property int rowPaddingV: 9
    readonly property int chipPaddingH: 9
    readonly property int dialogWidth: 420

    function tile(title) {
        const text = (title || "").trim().toLowerCase()
        let hash = 0
        for (let index = 0; index < text.length; ++index) {
            hash = (Math.imul(31, hash) + text.charCodeAt(index)) | 0
        }
        return tiles[((hash % tiles.length) + tiles.length) % tiles.length]
    }
}
