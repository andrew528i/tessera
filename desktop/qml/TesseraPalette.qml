import QtQuick
import "Theme.js" as ThemeJs

QtObject {
    readonly property bool dark: ThemeJs.state().dark
    readonly property bool keyboard: ThemeJs.state().keyboard
    readonly property bool reducedMotion: ThemeJs.state().reducedMotion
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
    readonly property color markup: dark ? "#9bb0c9" : "#4c6b8a"
    readonly property color highlightedText: dark ? "#ffffff" : "#ffffff"
    readonly property color selection: dark ? "#262c35" : "#e6e9ef"
    readonly property color danger: dark ? "#f05252" : "#d93a3a"
    readonly property color changeTint: Qt.rgba(highlight.r, highlight.g, highlight.b, dark ? 0.14 : 0.10)
    readonly property color warning: dark ? "#f5b544" : "#b0730a"
    readonly property color warningText: dark ? "#f5b544" : "#8a5a00"
    readonly property color synced: dark ? "#6fc28b" : "#2a8a52"
    readonly property color letter: "#edeff2"
    readonly property color logoTile: "#f2f3f5"
    readonly property color qrPaper: "#ffffff"
    readonly property color qrInk: "#141619"
    readonly property color logoBorder: dark ? "#474e59" : "#c5cbd3"
    readonly property color scrim: "#8c000000"
    readonly property var tagOrder: ["note", "card", "ssh", "wifi", "app", "totp", "passkey", "files"]
    readonly property var tiles: ["#4a6178", "#4f6b5c", "#7a5c45", "#746843", "#46696e", "#5f6670", "#6e504a", "#56664a", "#3f5a73", "#6b6250"]

    readonly property real fontScale: ThemeJs.state().fontScale
    readonly property int fontTiny: Math.round(10 * fontScale)
    readonly property int fontCaption: Math.round(11 * fontScale)
    readonly property int fontSmall: Math.round(12 * fontScale)
    readonly property int fontBody: Math.round(13 * fontScale)
    readonly property int fontLarge: Math.round(15 * fontScale)
    readonly property int fontTitle: Math.round(17 * fontScale)
    readonly property int fontHeadline: Math.round(22 * fontScale)
    readonly property int fontDisplay: Math.round(28 * fontScale)

    readonly property int spaceXxs: 2
    readonly property int spaceXs: 4
    readonly property int spaceS: 6
    readonly property int spaceM: 8
    readonly property int spaceL: 10
    readonly property int spaceXl: 12
    readonly property int spaceXxl: 16
    readonly property int spaceHuge: 24
    readonly property int windowMargin: 40
    readonly property int panelRoom: 56
    readonly property int pageMargin: 16
    readonly property int cardGap: 12

    readonly property int radiusXs: 2
    readonly property int radiusS: 6
    readonly property int radiusM: 8
    readonly property int radiusL: 12

    readonly property int controlHeight: 34
    readonly property int controlHeightCompact: 32
    readonly property int controlHeightSmall: 26
    readonly property int fieldHeight: 34
    readonly property int pageWidth: 1000
    readonly property int dialogPadding: 18
    readonly property int sheetPaddingV: 16
    readonly property int rowPaddingV: 9
    readonly property int chipPaddingH: 9
    readonly property int dialogWidth: 420

    readonly property int motionQuick: 120
    readonly property int motionStandard: 250
    readonly property int motionEmphasis: 380

    function tile(title) {
        const text = (title || "").trim().toLowerCase()
        let hash = 0
        for (let index = 0; index < text.length; ++index) {
            hash = (Math.imul(31, hash) + text.charCodeAt(index)) | 0
        }
        return tiles[((hash % tiles.length) + tiles.length) % tiles.length]
    }

    function tagTint(tag) {
        switch (tag) {
        case "note": return dark ? "#f5b544" : "#7b5007"
        case "card": return dark ? "#f38e74" : "#933f2a"
        case "ssh": return dark ? "#9bb0c9" : "#425d78"
        case "wifi": return dark ? "#75adfe" : "#2454b3"
        case "app": return dark ? "#4fc1c9" : "#10646a"
        case "totp": return dark ? "#6fc28b" : "#1f663d"
        case "passkey": return dark ? "#bb9af7" : "#6943b2"
        case "files": return dark ? "#a8abb2" : "#555a64"
        default: return placeholderText
        }
    }

    function tagLabel(tag) {
        switch (tag) {
        case "note": return qsTr("Note")
        case "card": return qsTr("Card")
        case "ssh": return qsTr("SSH key")
        case "wifi": return qsTr("Wi-Fi")
        case "app": return qsTr("App")
        case "totp": return qsTr("2FA")
        case "passkey": return qsTr("Passkey")
        case "files": return qsTr("Files")
        default: return tag
        }
    }
}
