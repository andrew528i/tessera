import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Layouts

ColumnLayout {
    id: activity
    property bool busy: false
    property var items: []
    property string pendingId: ""
    property bool confirming: false
    property var undoPreview: ({})
    spacing: 8

    signal closeRequested()
    signal activityRequested()
    signal undoPreviewRequested(string id)
    signal undoImportRequested(string id)

    TesseraPalette { id: palette }

    function reset() {
        items = []
        pendingId = ""
        confirming = false
        undoPreview = ({})
    }

    function setItems(list) {
        items = list || []
        confirming = false
        pendingId = ""
        undoPreview = ({})
    }

    function setUndoPreview(preview) {
        undoPreview = preview
        confirming = true
    }

    function requestUndo(id) {
        pendingId = id
        undoPreview = ({})
        undoPreviewRequested(id)
    }

    function confirmUndo() {
        if (!busy && pendingId && undoPreview.entries > 0) {
            const id = pendingId
            undoImportRequested(id)
        }
    }

    function cancelUndo() {
        pendingId = ""
        confirming = false
        undoPreview = ({})
    }

    function whenText(time) {
        return new Date(time).toLocaleString(Qt.locale(), Locale.ShortFormat)
    }

    function actionText(item) {
        return item.action === "export" ? "Exported" : "Imported"
    }

    focus: true

    RowLayout {
        Layout.fillWidth: true
        Label {
            text: "Activity"
            color: palette.windowText
            font.pixelSize: 15
            font.weight: Font.DemiBold
        }
        Item { Layout.fillWidth: true }
        OverlayButton {
            objectName: "activityBack"
            text: "←"
            Layout.preferredWidth: 40
            enabled: !activity.busy
            onClicked: activity.closeRequested()
            ToolTip.visible: hovered
            ToolTip.text: "Back"
        }
    }

    Label {
        visible: activity.items.length === 0
        text: "No imports or exports yet"
        color: palette.placeholderText
        font.pixelSize: 12
    }

    Repeater {
        model: activity.items
        Rectangle {
            Layout.fillWidth: true
            implicitHeight: entryColumn.implicitHeight + 16
            radius: 8
            color: palette.base
            border.width: 1
            border.color: palette.mid

            ColumnLayout {
                id: entryColumn
                anchors.left: parent.left
                anchors.right: parent.right
                anchors.top: parent.top
                anchors.margins: 8
                spacing: 3
                RowLayout {
                    Layout.fillWidth: true
                    Label {
                        text: activity.whenText(modelData.time)
                        color: palette.windowText
                        font.pixelSize: 12
                        font.weight: Font.DemiBold
                    }
                    Item { Layout.fillWidth: true }
                    Label {
                        text: modelData.undone !== null && modelData.undone !== undefined ? "Undone" : ""
                        color: palette.placeholderText
                        font.pixelSize: 11
                    }
                }
                Label {
                    text: activity.actionText(modelData) + " · " + (modelData.device || "unknown device")
                    color: palette.windowText
                    font.pixelSize: 12
                }
                Label {
                    Layout.fillWidth: true
                    wrapMode: Text.WordWrap
                    text: modelData.outcome
                    color: palette.placeholderText
                    font.pixelSize: 11
                }
                OverlayButton {
                    objectName: "undoActivity:" + modelData.id
                    visible: modelData.action === "import" && (modelData.undone === null || modelData.undone === undefined)
                    text: "Undo"
                    enabled: !activity.busy
                    onClicked: activity.requestUndo(modelData.id)
                }
            }
        }
    }

    Rectangle {
        visible: activity.confirming
        Layout.fillWidth: true
        implicitHeight: confirmColumn.implicitHeight + 16
        radius: 8
        color: palette.base
        border.width: 1
        border.color: palette.highlight

        ColumnLayout {
            id: confirmColumn
            anchors.left: parent.left
            anchors.right: parent.right
            anchors.top: parent.top
            anchors.margins: 8
            spacing: 6
            Label {
                objectName: "undoConfirmText"
                Layout.fillWidth: true
                wrapMode: Text.WordWrap
                color: palette.windowText
                font.pixelSize: 12
                text: activity.undoPreview.undone
                    ? "This import is already undone"
                    : activity.undoPreview.entries > 0
                        ? activity.undoPreview.entries + (activity.undoPreview.entries === 1 ? " entry" : " entries") + " will move to the trash"
                            + (activity.undoPreview.edited > 0 ? ", " + activity.undoPreview.edited + " of them were edited after the import" : "")
                            + ". They can be restored for 30 days."
                        : "Nothing from this import is left to undo"
            }
            RowLayout {
                OverlayButton {
                    objectName: "undoCancel"
                    text: "Cancel"
                    enabled: !activity.busy
                    onClicked: activity.cancelUndo()
                }
                OverlayButton {
                    objectName: "undoConfirm"
                    text: "Move to trash"
                    enabled: !activity.busy && activity.undoPreview.entries > 0 && !activity.undoPreview.undone
                    onClicked: activity.confirmUndo()
                }
            }
        }
    }
}
