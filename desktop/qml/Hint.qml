import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Layouts
import "Hints.js" as Hints
import "Groups.js" as Groups

ToolTip {
    id: hint
    property Item target: parent
    property string label: ""
    property string keys: ""
    property bool wanted: false
    property bool beside: false
    readonly property var surface: target ? target.Window.window : null
    readonly property real floor: !surface ? 0 : surface.dialogArea !== undefined ? surface.dialogArea.y + surface.dialogArea.height : surface.height
    readonly property bool above: !!surface && target.mapToItem(null, 0, target.height).y + implicitHeight + theme.spaceS > floor

    x: !target ? 0 : beside ? target.width + theme.spaceS : Math.round((target.width - width) / 2)
    y: !target ? 0 : beside ? Math.round((target.height - height) / 2) : (above ? -height - theme.spaceS : target.height + theme.spaceS)
    padding: 0
    margins: theme.spaceS
    closePolicy: Popup.NoAutoClose
    onVisibleChanged: visible ? Hints.shown(hint) : Hints.hidden(hint)
    onWantedChanged: refresh()
    onLabelChanged: refresh()
    Component.onCompleted: refresh()
    Component.onDestruction: Hints.hidden(hint)

    function refresh() {
        if (wanted && label.length > 0) {
            if (!visible) {
                delay = Hints.delay()
                visible = true
            }
        } else {
            visible = false
        }
    }

    TesseraPalette { id: theme }

    contentItem: RowLayout {
        spacing: theme.spaceM

        Label {
            objectName: "hintLabel"
            Layout.leftMargin: theme.spaceM
            Layout.rightMargin: hint.keys.length > 0 ? 0 : theme.spaceM
            Layout.topMargin: theme.spaceXs
            Layout.bottomMargin: theme.spaceXs
            Layout.maximumWidth: 280
            text: hint.label
            wrapMode: Text.WordWrap
            color: theme.windowText
            font.pixelSize: theme.fontCaption
        }
        Label {
            objectName: "hintKeys"
            visible: hint.keys.length > 0
            Layout.rightMargin: theme.spaceM
            text: Groups.shownKeys(hint.keys)
            color: theme.placeholderText
            font.pixelSize: theme.fontCaption
            font.family: "monospace"
            font.letterSpacing: 0.3
        }
    }

    background: Rectangle {
        radius: theme.radiusS
        color: theme.base
        border.width: 1
        border.color: theme.mid
    }
}
