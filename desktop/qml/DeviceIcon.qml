import QtQuick

Rectangle {
    id: tile
    property string kind: "computer"
    property string title: ""
    property int size: 32
    width: size
    height: size
    radius: Math.round(size * 0.28)
    color: theme.base

    TesseraPalette { id: theme }

    Item {
        visible: tile.kind === "mobile"
        anchors.centerIn: parent
        width: Math.round(tile.size * 0.36)
        height: Math.round(tile.size * 0.58)

        Rectangle {
            anchors.fill: parent
            radius: Math.round(tile.size * 0.09)
            color: "transparent"
            border.width: Math.max(1.5, Math.round(tile.size * 0.06))
            border.color: theme.highlightedText
        }
        Rectangle {
            anchors.horizontalCenter: parent.horizontalCenter
            anchors.bottom: parent.bottom
            anchors.bottomMargin: Math.round(tile.size * 0.06)
            width: Math.round(tile.size * 0.14)
            height: Math.max(1, Math.round(tile.size * 0.05))
            radius: height / 2
            color: theme.highlightedText
        }
    }

    Item {
        visible: tile.kind !== "mobile"
        anchors.centerIn: parent
        width: Math.round(tile.size * 0.62)
        height: Math.round(tile.size * 0.54)

        Rectangle {
            id: screen
            anchors.top: parent.top
            anchors.horizontalCenter: parent.horizontalCenter
            width: parent.width
            height: Math.round(tile.size * 0.36)
            radius: Math.round(tile.size * 0.06)
            color: "transparent"
            border.width: Math.max(1.5, Math.round(tile.size * 0.06))
            border.color: theme.highlightedText
        }
        Rectangle {
            anchors.horizontalCenter: parent.horizontalCenter
            anchors.top: screen.bottom
            width: Math.max(1.5, Math.round(tile.size * 0.06))
            height: Math.round(tile.size * 0.1)
            color: theme.highlightedText
        }
        Rectangle {
            anchors.horizontalCenter: parent.horizontalCenter
            anchors.bottom: parent.bottom
            width: Math.round(parent.width * 0.56)
            height: Math.max(1.5, Math.round(tile.size * 0.06))
            radius: height / 2
            color: theme.highlightedText
        }
    }
}
