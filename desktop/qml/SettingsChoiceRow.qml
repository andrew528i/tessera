import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Layouts

ColumnLayout {
    id: choiceRow
    property string label: ""
    property string icon: ""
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

    function moveFrom(current, step) {
        const items = []
        for (let index = 0; index < choicesFlow.children.length; ++index) {
            const child = choicesFlow.children[index]
            if (child.optionValue !== undefined && child.visible) {
                items.push(child)
            }
        }
        const at = items.indexOf(current) + step
        if (at >= 0 && at < items.length) {
            items[at].forceActiveFocus(Qt.TabFocusReason)
        }
    }

    RowLayout {
        Layout.fillWidth: true
        spacing: theme.spaceXl
        Icon {
            visible: choiceRow.icon.length > 0
            name: choiceRow.icon
            color: theme.placeholderText
            size: 16
            Layout.alignment: Qt.AlignVCenter
        }
        Label {
            Layout.fillWidth: true
            text: choiceRow.label
            color: theme.windowText
            font.pixelSize: theme.fontBody
            wrapMode: Text.WordWrap
        }
    }
    Flow {
        id: choicesFlow
        Layout.fillWidth: true
        Layout.leftMargin: theme.spaceXxl + theme.spaceXl
        Layout.preferredHeight: implicitHeight
        spacing: choiceRow.compact ? theme.spaceXs : theme.spaceS
        Repeater {
            model: choiceRow.options
            delegate: OverlayButton {
                id: choiceButton
                required property var modelData
                readonly property var optionValue: choiceRow.numeric ? modelData : modelData[0]
                readonly property string optionText: choiceRow.numeric ? String(modelData) : modelData[1]
                readonly property bool chosen: choiceRow.currentValue === optionValue
                objectName: choiceRow.prefix.length > 0 ? choiceRow.prefix + ":" + optionValue : ""
                implicitWidth: Math.max(56, contentItem.implicitWidth + 2 * theme.spaceL)
                compact: true
                variant: chosen ? "selected" : "normal"
                text: optionText
                Accessible.role: Accessible.RadioButton
                Accessible.checkable: true
                Accessible.checked: chosen
                Keys.onLeftPressed: choiceRow.moveFrom(choiceButton, -1)
                Keys.onRightPressed: choiceRow.moveFrom(choiceButton, 1)
                onClicked: choiceRow.picked(optionValue)
            }
        }
    }
}
