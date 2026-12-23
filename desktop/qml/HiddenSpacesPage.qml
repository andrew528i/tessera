import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Layouts

FocusScope {
    id: hiddenRoot
    required property var main
    property string pending: ""
    property string createError: ""
    property string deleteError: ""
    readonly property bool inside: main.status.hidden === true
    readonly property var hiddenStatus: inside ? main.status.hiddenStatus : null
    readonly property bool busy: pending.length > 0
    readonly property bool throttled: main.throttleSeconds > 0
    readonly property string createReason: newPassword.text.length === 0 ? qsTr("Enter the hidden password")
        : repeatPassword.text.length === 0 ? qsTr("Repeat the hidden password")
        : ""
    readonly property bool createReady: !busy && !throttled && createReason.length === 0 && newPassword.issue.length === 0 && repeatPassword.issue.length === 0
    readonly property string deleteReason: throttled ? "" : deletePassword.text.length === 0 ? qsTr("Enter the hidden space password") : ""
    readonly property bool deleteReady: !busy && !throttled && deletePassword.text.length > 0
    signal closeRequested()

    function reset() {
        pending = ""
        createError = ""
        deleteError = ""
        newPassword.text = ""
        repeatPassword.text = ""
        deletePassword.text = ""
        confirmDialog.close()
    }

    function focusFirstField() {
        if (inside) {
            deletePassword.field.forceActiveFocus()
        } else {
            newPassword.field.forceActiveFocus()
        }
    }

    function submitCreate() {
        if (!createReady) {
            return
        }
        createError = ""
        pending = "create"
        main.api.createHiddenSpace(newPassword.text, repeatPassword.text)
    }

    function askDelete() {
        if (!deleteReady) {
            return
        }
        deleteError = ""
        confirmDialog.open()
    }

    function submitDelete() {
        if (!deleteReady) {
            return
        }
        pending = "delete"
        main.api.deleteHiddenSpace(deletePassword.text)
    }

    function finished(ok, message) {
        const action = pending
        pending = ""
        confirmDialog.close()
        if (action === "create") {
            createError = ok || throttled ? "" : message
            if (ok) {
                newPassword.text = ""
                repeatPassword.text = ""
            }
        } else if (action === "delete") {
            deleteError = ok || throttled ? "" : message
            if (ok) {
                deletePassword.text = ""
            }
        }
    }

    onVisibleChanged: {
        reset()
        if (visible) {
            focusFirstField()
        }
    }
    Keys.onEscapePressed: if (!busy) closeRequested()

    Connections {
        target: hiddenRoot.main.api
        ignoreUnknownSignals: true
        function onHiddenSpaceFinished(ok, message) { hiddenRoot.finished(ok, message) }
    }

    TesseraPalette { id: theme }

    ScrollView {
        id: hiddenScroll
        objectName: "hiddenSpacesScroll"
        anchors.fill: parent
        clip: true
        contentWidth: availableWidth
        ScrollBar.horizontal.policy: ScrollBar.AlwaysOff
        ScrollBar.vertical: TesseraScrollBar {
            parent: hiddenScroll
            x: hiddenScroll.mirrored ? 0 : hiddenScroll.width - width
            y: hiddenScroll.topPadding
            height: hiddenScroll.availableHeight
        }

        ColumnLayout {
            width: Math.min(hiddenScroll.availableWidth, theme.pageWidth)
            x: Math.max(0, (hiddenScroll.availableWidth - width) / 2)
            spacing: theme.spaceL

            RowLayout {
                Layout.fillWidth: true
                Layout.bottomMargin: theme.spaceXs
                spacing: theme.spaceM
                OverlayButton {
                    objectName: "hiddenSpacesBack"
                    variant: "quiet"
                    iconName: "back"
                    Layout.preferredWidth: theme.controlHeight
                    enabled: !hiddenRoot.busy
                    Accessible.name: qsTr("Back")
                    onClicked: hiddenRoot.closeRequested()
                    ToolTip.visible: hovered
                    ToolTip.text: qsTr("Back")
                }
                Label {
                    objectName: "hiddenSpacesTitle"
                    Layout.fillWidth: true
                    text: qsTr("Hidden spaces")
                    color: theme.windowText
                    font.pixelSize: theme.fontTitle
                    font.weight: Font.DemiBold
                    elide: Text.ElideRight
                }
            }

            Label {
                objectName: "hiddenIntro"
                Layout.fillWidth: true
                wrapMode: Text.WordWrap
                text: hiddenRoot.inside
                    ? qsTr("You are in this hidden space. Enter its password to delete it. To create another hidden space, unlock the ordinary vault with your master password.")
                    : qsTr("A hidden space is a separate set of entries with its own password. You can make more than one. Nothing in the ordinary vault points to them.")
                color: theme.placeholderText
                font.pixelSize: theme.fontBody
            }

            Label {
                objectName: "hiddenWarning"
                textFormat: Text.PlainText
                Layout.fillWidth: true
                visible: text.length > 0
                wrapMode: Text.WordWrap
                text: !hiddenRoot.hiddenStatus ? "" : [
                    hiddenRoot.hiddenStatus.waitingForDevices ? hiddenRoot.main.waitingText(hiddenRoot.hiddenStatus.waitingFor) : "",
                    hiddenRoot.hiddenStatus.weakerDeniability ? qsTr("This hidden space is getting large. Someone who studies your vault could suspect it is there.") : ""
                ].filter(line => line.length > 0).join("\n")
                color: theme.warningText
                font.pixelSize: theme.fontBody
            }

            Label {
                visible: !hiddenRoot.inside
                text: qsTr("Create a hidden space")
                color: theme.windowText
                font.pixelSize: theme.fontLarge
                font.weight: Font.DemiBold
                Layout.topMargin: theme.spaceS
            }
            SettingsCard {
                visible: !hiddenRoot.inside
                ColumnLayout {
                    Layout.fillWidth: true
                    Layout.margins: theme.spaceXxl
                    spacing: theme.spaceL
                    LabeledField {
                        id: newPassword
                        objectName: "hiddenNewPassword"
                        label: qsTr("Hidden password (at least 8 characters)")
                        secret: true
                        issue: text.length > 0 && text.length < 8 ? qsTr("The hidden password needs at least 8 characters") : ""
                        onEdited: hiddenRoot.createError = ""
                        onAccepted: hiddenRoot.submitCreate()
                    }
                    LabeledField {
                        id: repeatPassword
                        objectName: "hiddenRepeatPassword"
                        label: qsTr("Repeat the hidden password")
                        secret: true
                        issue: text.length > 0 && text !== newPassword.text ? qsTr("The passwords do not match") : ""
                        onEdited: hiddenRoot.createError = ""
                        onAccepted: hiddenRoot.submitCreate()
                    }
                    Label {
                        objectName: "hiddenCreateError"
                        Layout.fillWidth: true
                        visible: text.length > 0
                        wrapMode: Text.WordWrap
                        text: hiddenRoot.throttled ? hiddenRoot.main.throttleMessage : hiddenRoot.createError
                        color: theme.danger
                        font.pixelSize: theme.fontSmall
                    }
                    OverlayButton {
                        objectName: "hiddenCreate"
                        variant: "primary"
                        Layout.alignment: Qt.AlignLeft
                        text: hiddenRoot.pending === "create" ? qsTr("Creating…") : qsTr("Create")
                        enabled: hiddenRoot.createReady
                        onClicked: hiddenRoot.submitCreate()
                    }
                    Label {
                        objectName: "hiddenCreateReason"
                        Layout.fillWidth: true
                        Layout.preferredHeight: implicitHeight
                        opacity: text.length > 0 && !hiddenRoot.busy ? 1 : 0
                        Accessible.ignored: opacity === 0
                        wrapMode: Text.WordWrap
                        text: hiddenRoot.createReason
                        color: theme.placeholderText
                        font.pixelSize: theme.fontSmall
                    }
                }
            }

            Label {
                text: hiddenRoot.inside ? qsTr("Delete this hidden space") : qsTr("Delete a hidden space")
                color: theme.windowText
                font.pixelSize: theme.fontLarge
                font.weight: Font.DemiBold
                Layout.topMargin: theme.spaceS
            }
            SettingsCard {
                ColumnLayout {
                    Layout.fillWidth: true
                    Layout.margins: theme.spaceXxl
                    spacing: theme.spaceL
                    Label {
                        visible: !hiddenRoot.inside
                        Layout.fillWidth: true
                        wrapMode: Text.WordWrap
                        text: qsTr("Enter the password of the hidden space you want to delete.")
                        color: theme.placeholderText
                        font.pixelSize: theme.fontBody
                    }
                    LabeledField {
                        id: deletePassword
                        objectName: "hiddenDeletePassword"
                        label: qsTr("Hidden space password")
                        secret: true
                        onEdited: hiddenRoot.deleteError = ""
                        onAccepted: hiddenRoot.askDelete()
                    }
                    Label {
                        objectName: "hiddenDeleteError"
                        Layout.fillWidth: true
                        visible: text.length > 0
                        wrapMode: Text.WordWrap
                        text: hiddenRoot.throttled ? hiddenRoot.main.throttleMessage : hiddenRoot.deleteError
                        color: theme.danger
                        font.pixelSize: theme.fontSmall
                    }
                    OverlayButton {
                        objectName: "hiddenDelete"
                        variant: "danger"
                        Layout.alignment: Qt.AlignLeft
                        iconName: "trash"
                        text: hiddenRoot.pending === "delete" ? qsTr("Deleting…") : hiddenRoot.inside ? qsTr("Delete this hidden space") : qsTr("Delete hidden space")
                        enabled: hiddenRoot.deleteReady
                        onClicked: hiddenRoot.askDelete()
                    }
                    Label {
                        objectName: "hiddenDeleteReason"
                        Layout.fillWidth: true
                        Layout.preferredHeight: implicitHeight
                        opacity: text.length > 0 && !hiddenRoot.busy ? 1 : 0
                        Accessible.ignored: opacity === 0
                        wrapMode: Text.WordWrap
                        text: hiddenRoot.deleteReason
                        color: theme.placeholderText
                        font.pixelSize: theme.fontSmall
                    }
                }
            }
            Item { Layout.preferredHeight: theme.spaceM }
        }
    }

    AppDialog {
        id: confirmDialog
        objectName: "hiddenDeleteDialog"
        title: qsTr("Delete hidden space?")
        message: qsTr("This deletes the hidden space and its entries on this computer. Other devices delete it when they next sync. Copies made earlier, such as backups or devices that have not synced yet, can still open it with its password.")
        acceptText: hiddenRoot.pending === "delete" ? qsTr("Deleting…") : hiddenRoot.inside ? qsTr("Delete this hidden space") : qsTr("Delete hidden space")
        acceptVariant: "danger"
        acceptEnabled: !hiddenRoot.busy
        rejectText: qsTr("Cancel")
        acceptObjectName: "hiddenDeleteConfirm"
        rejectObjectName: "hiddenDeleteCancel"
        closeOnAccept: false
        closePolicy: hiddenRoot.busy ? Popup.NoAutoClose : Popup.CloseOnEscape
        onAcceptRequested: hiddenRoot.submitDelete()
        onClosed: if (hiddenRoot.pending.length === 0) deletePassword.field.forceActiveFocus()
    }
}
