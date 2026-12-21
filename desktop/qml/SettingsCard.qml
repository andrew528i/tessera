import QtQuick
import QtQuick.Layouts

Rectangle {
    id: card
    Layout.fillWidth: true
    Layout.preferredHeight: implicitHeight
    implicitHeight: cardColumn.implicitHeight
    radius: theme.radiusM
    color: theme.base
    border.width: 1
    border.color: theme.mid
    clip: true
    default property alias content: cardColumn.data

    TesseraPalette { id: theme }

    ColumnLayout {
        id: cardColumn
        anchors.left: parent.left
        anchors.right: parent.right
        anchors.top: parent.top
        spacing: 0
    }
}
