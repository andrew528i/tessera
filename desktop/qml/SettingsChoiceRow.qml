import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Layouts

ColumnLayout {
    id: choiceRow
    property string label: ""
    property var options: []
    property var currentValue: null
    property string prefix: ""
    property bool numeric: false
    property bool compact: false
    signal picked(var value)
    Layout.fillWidth: true
    Layout.leftMargin: theme.spaceXl
    Layout.rightMargin: theme.spaceXl
    Layout.topMargin: theme.rowPaddingV
    Layout.bottomMargin: theme.rowPaddingV
    spacing: theme.spaceM

    TesseraPalette { id: theme }

    Label {
        Layout.fillWidth: true
        text: choiceRow.label
        color: theme.windowText
        font.pixelSize: theme.fontBody
        wrapMode: Text.WordWrap
    }
    Flow {
        id: choicesFlow
        Layout.fillWidth: true
        Layout.preferredHeight: implicitHeight
        spacing: choiceRow.compact ? theme.spaceXs : theme.spaceS
        Repeater {
            model: choiceRow.options
            delegate: OverlayButton {
                id: choiceButton
                required property var modelData
                readonly property var optionValue: choiceRow.numeric ? modelData : modelData[0]
                readonly property string optionText: choiceRow.numeric ? String(modelData) : modelData[1]
                objectName: choiceRow.prefix.length > 0 ? choiceRow.prefix + ":" + optionValue : ""
                implicitWidth: Math.max(56, contentItem.implicitWidth + 18)
                compact: true
                variant: choiceRow.currentValue === optionValue ? "selected" : "normal"
                text: optionText
                onClicked: choiceRow.picked(optionValue)
            }
        }
    }
}
