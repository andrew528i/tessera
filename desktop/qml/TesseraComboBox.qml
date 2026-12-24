import QtQuick
import QtQuick.Controls.Basic

ComboBox {
    id: combo

    implicitHeight: theme.fieldHeight
    font.pixelSize: theme.fontBody

    TesseraPalette { id: theme }

    delegate: TesseraMenuItem {
        required property var modelData
        required property int index
        width: ListView.view ? ListView.view.width : implicitWidth
        text: combo.textRole ? modelData[combo.textRole] : modelData
        highlighted: combo.highlightedIndex === index
    }

    indicator: Icon {
        x: combo.width - width - theme.spaceL
        y: (combo.height - height) / 2
        name: "chevronDown"
        size: 12
        color: combo.enabled ? theme.placeholderText : theme.faint
    }

    contentItem: Text {
        leftPadding: theme.spaceL
        rightPadding: combo.indicator.width + theme.spaceL
        text: combo.displayText
        font: combo.font
        color: combo.enabled ? theme.windowText : theme.faint
        verticalAlignment: Text.AlignVCenter
        elide: Text.ElideRight
    }

    background: Rectangle {
        implicitWidth: 120
        radius: theme.radiusM
        color: theme.base
        border.width: 1
        border.color: combo.activeFocus || combo.popup.visible ? theme.highlight : theme.mid
    }

    popup: Popup {
        y: combo.height + theme.spaceXxs
        bottomMargin: combo.Window.window && combo.Window.window.dialogArea !== undefined ? combo.Window.window.height - combo.Window.window.dialogArea.y - combo.Window.window.dialogArea.height : -1
        width: combo.width
        implicitHeight: contentItem.implicitHeight + 2 * padding
        padding: theme.spaceXs

        contentItem: ListView {
            clip: true
            implicitHeight: contentHeight
            model: combo.popup.visible ? combo.delegateModel : null
            currentIndex: combo.highlightedIndex
        }

        background: Rectangle {
            radius: theme.radiusM
            color: theme.base
            border.width: 1
            border.color: theme.mid
        }
    }
}
