import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Window
import "Icons.js" as Icons

Item {
    id: badge
    objectName: "totpCountdown"
    property int period: 30
    property int remaining: 0
    property real size: 30
    readonly property real fraction: period > 0 ? Math.max(0, Math.min(1, remaining / period)) : 0
    readonly property color tint: remaining <= 5 ? theme.danger : remaining <= 10 ? theme.warning : theme.highlight
    property real shownFraction: fraction

    implicitWidth: size
    implicitHeight: size
    Accessible.role: Accessible.StaticText
    Accessible.name: qsTr("%n second(s) left", "", remaining)

    Behavior on shownFraction {
        NumberAnimation { duration: 400 }
    }

    TesseraPalette { id: theme }

    Image {
        objectName: "totpRing"
        anchors.fill: parent
        source: Icons.image(badge.ring())
        sourceSize.width: Math.ceil(badge.size * Screen.devicePixelRatio)
        sourceSize.height: Math.ceil(badge.size * Screen.devicePixelRatio)
        cache: false
        smooth: true
    }

    function ring() {
        const radius = size / 2 - 1.5
        const length = 2 * Math.PI * radius
        const shown = length * shownFraction
        const circle = "<circle cx=\"" + size / 2 + "\" cy=\"" + size / 2 + "\" r=\"" + radius + "\" fill=\"none\" stroke-width=\"3\" "
        let svg = "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 " + size + " " + size + "\">"
            + circle + "stroke=\"" + Icons.rgb(theme.mid) + "\" stroke-opacity=\"" + theme.mid.a + "\"/>"
        if (shown > 0) {
            svg += circle + "stroke=\"" + Icons.rgb(tint) + "\" stroke-opacity=\"" + tint.a + "\" stroke-linecap=\"round\" stroke-dasharray=\""
                + shown + " " + length + "\" transform=\"rotate(-90 " + size / 2 + " " + size / 2 + ")\"/>"
        }
        return svg + "</svg>"
    }

    Label {
        objectName: "totpSeconds"
        anchors.centerIn: parent
        text: badge.remaining
        color: theme.placeholderText
        font.pixelSize: theme.fontCaption
        Accessible.ignored: true
    }
}
