import QtQuick

EntryIcon {
    id: browserIcon
    property string name: ""
    readonly property var logos: ["librewolf", "firefox", "brave", "vivaldi", "opera", "edge", "duckduckgo", "samsung-internet", "vanadium", "chromium", "chrome"]
    readonly property string logoKey: {
        const plain = browserIcon.name.toLowerCase().replace(/\s+/g, "-")
        return browserIcon.logos.find(key => plain.indexOf(key) >= 0) || "browser"
    }
    logo: true
    title: name
    source: Qt.resolvedUrl("icons/source-" + browserIcon.logoKey + ".svg")
}
