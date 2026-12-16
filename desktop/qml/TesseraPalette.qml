import QtQuick

QtObject {
    readonly property color window: "#141619"
    readonly property color base: "#1c1f23"
    readonly property color button: "#1c1f23"
    readonly property color midlight: "#23272c"
    readonly property color mid: "#282c32"
    readonly property color windowText: "#edeff2"
    readonly property color buttonText: "#edeff2"
    readonly property color placeholderText: "#8c919a"
    readonly property color faint: "#5d626b"
    readonly property color highlight: "#3d8bfd"
    readonly property color highlightedText: "#ffffff"
    readonly property color selection: "#262c35"
    readonly property color danger: "#c94f5d"
    readonly property color warning: "#f5b544"
    readonly property var tagOrder: ["note", "card", "ssh", "wifi", "app", "totp", "passkey", "files"]
    readonly property var tagLabels: ({ "note": "Note", "card": "Card", "ssh": "SSH key", "wifi": "Wi-Fi", "app": "App", "totp": "2FA", "passkey": "Passkey", "files": "Files" })
    readonly property var tagTints: ({ "note": "#f5b544", "card": "#f2876b", "ssh": "#9bb0c9", "wifi": "#3d8bfd", "app": "#4fc1c9", "totp": "#6fc28b", "passkey": "#b794f6", "files": "#8c919a" })
    readonly property var tiles: ["#4a6178", "#4f6b5c", "#7a5c45", "#746843", "#46696e", "#5f6670", "#6e504a", "#56664a", "#3f5a73", "#6b6250"]

    function tile(title) {
        const text = (title || "").trim().toLowerCase()
        let hash = 0
        for (let index = 0; index < text.length; ++index) {
            hash = (Math.imul(31, hash) + text.charCodeAt(index)) | 0
        }
        return tiles[((hash % tiles.length) + tiles.length) % tiles.length]
    }
}
