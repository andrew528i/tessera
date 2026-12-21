import QtQuick
import QtQuick.Controls.Basic

Rectangle {
    id: badge
    objectName: "totpBadge"
    property int period: 30
    property int remaining: period
    property bool selected: false
    readonly property color fullColor: theme.synced
    readonly property color expiringColor: theme.warning
    readonly property color foreground: {
        const ratio = remaining / period
        return Qt.rgba(
            expiringColor.r + (fullColor.r - expiringColor.r) * ratio,
            expiringColor.g + (fullColor.g - expiringColor.g) * ratio,
            expiringColor.b + (fullColor.b - expiringColor.b) * ratio,
            1
        )
    }

    width: 32
    height: 6
    radius: theme.radiusXs
    color: Qt.rgba(foreground.r, foreground.g, foreground.b, 0.22)

    function updateRemaining() {
        remaining = period - Math.floor(Date.now() / 1000) % period
    }

    onPeriodChanged: updateRemaining()
    Component.onCompleted: updateRemaining()

    TesseraPalette { id: theme }

    Rectangle {
        anchors.left: parent.left
        anchors.top: parent.top
        anchors.bottom: parent.bottom
        width: parent.width * badge.remaining / badge.period
        radius: theme.radiusXs
        color: badge.foreground

        Behavior on color {
            ColorAnimation { duration: 450 }
        }
    }

    Timer {
        interval: 1000
        repeat: true
        running: badge.visible && (badge.Window.visible ?? false)
        onTriggered: badge.updateRemaining()
    }
}
