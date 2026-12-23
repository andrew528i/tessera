import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Layouts

Dialog {
    id: control
    property string message: ""
    property string acceptText: ""
    property string rejectText: ""
    property string titleObjectName: ""
    property string messageObjectName: ""
    property string acceptObjectName: "dialogAccept"
    property string rejectObjectName: "dialogReject"
    property string acceptVariant: "primary"
    property bool acceptEnabled: true
    property string acceptHint: ""
    property string error: ""
    property bool closeOnAccept: true
    property bool rejectFocused: false
    property int preferredWidth: theme.dialogWidth
    property Item focusOrigin: null
    default property alias content: body.data
    signal acceptRequested()

    function returnPressed(item) {
        if (item instanceof AbstractButton) {
            item.clicked()
        } else {
            submit()
        }
    }

    function firstInput(item) {
        if (!item || !item.visible || !item.enabled) {
            return null
        }
        if (item instanceof TextInput || item instanceof TextField) {
            return item
        }
        for (let index = 0; index < item.children.length; ++index) {
            const found = firstInput(item.children[index])
            if (found) {
                return found
            }
        }
        return null
    }

    function focusFirstInput() {
        if (rejectFocused) {
            rejectButton.forceActiveFocus()
            return
        }
        const input = firstInput(body)
        if (input) {
            input.forceActiveFocus()
        } else {
            contentItem.forceActiveFocus()
        }
    }

    function restoreFocus() {
        const origin = focusOrigin
        focusOrigin = null
        if (!origin || !origin.visible || !origin.enabled) {
            return
        }
        const current = origin.Window.activeFocusItem
        let item = origin.parent
        while (item && item !== current) {
            item = item.parent
        }
        if (item === current) {
            origin.forceActiveFocus()
        }
    }

    function submit() {
        if (!acceptEnabled || acceptText.length === 0) {
            return
        }
        acceptRequested()
        if (closeOnAccept) {
            accept()
        }
    }

    parent: Overlay.overlay
    modal: true
    focus: true
    padding: theme.dialogPadding
    width: Math.min(preferredWidth, parent ? parent.width - 2 * theme.spaceHuge : preferredWidth)
    x: parent ? Math.round((parent.width - width) / 2) : 0
    y: parent ? Math.round((parent.height - height) / 2) : 0
    header: null
    footer: null
    closePolicy: Popup.CloseOnEscape
    onAboutToShow: focusOrigin = parent ? parent.Window.activeFocusItem : null
    onOpened: focusFirstInput()
    onClosed: restoreFocus()

    TesseraPalette { id: theme }

    Overlay.modal: Rectangle {
        color: theme.scrim
    }

    background: Rectangle {
        radius: theme.radiusL
        color: theme.window
        border.width: 1
        border.color: theme.mid
    }

    contentItem: ColumnLayout {
        spacing: theme.spaceL
        focus: true
        Keys.onReturnPressed: control.returnPressed(Window.activeFocusItem)
        Keys.onEnterPressed: control.returnPressed(Window.activeFocusItem)

        Label {
            objectName: control.titleObjectName
            Layout.fillWidth: true
            visible: text.length > 0
            text: control.title
            color: theme.windowText
            font.pixelSize: theme.fontTitle
            font.weight: Font.DemiBold
            wrapMode: Text.WordWrap
        }

        Label {
            objectName: control.messageObjectName
            Layout.fillWidth: true
            visible: text.length > 0
            text: control.message
            color: theme.windowText
            font.pixelSize: theme.fontSmall
            wrapMode: Text.WordWrap
        }

        ColumnLayout {
            id: body
            Layout.fillWidth: true
            visible: children.length > 0
            spacing: theme.spaceM
        }

        Label {
            Layout.fillWidth: true
            visible: text.length > 0
            text: control.error
            color: theme.danger
            font.pixelSize: theme.fontSmall
            wrapMode: Text.WordWrap
        }

        Label {
            Layout.fillWidth: true
            visible: !control.acceptEnabled && text.length > 0
            text: control.acceptHint
            color: theme.placeholderText
            font.pixelSize: theme.fontSmall
            wrapMode: Text.WordWrap
        }

        RowLayout {
            Layout.fillWidth: true
            Layout.topMargin: theme.spaceXs
            visible: control.acceptText.length > 0 || control.rejectText.length > 0
            spacing: theme.spaceM

            Item { Layout.fillWidth: true; Layout.minimumWidth: 0 }
            OverlayButton {
                id: rejectButton
                objectName: control.rejectObjectName
                visible: control.rejectText.length > 0
                text: control.rejectText
                onClicked: control.reject()
            }
            OverlayButton {
                objectName: control.acceptObjectName
                visible: control.acceptText.length > 0
                enabled: control.acceptEnabled
                variant: control.acceptVariant
                text: control.acceptText
                onClicked: control.submit()
            }
        }
    }
}
