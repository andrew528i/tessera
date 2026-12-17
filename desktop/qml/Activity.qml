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
        return item.action === "export" ? qsTr("Exported") : qsTr("Imported")
    }

    focus: true

    RowLayout {
        Layout.fillWidth: true
        Label {
            text: qsTr("Activity")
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
            ToolTip.text: qsTr("Back")
        }
    }

    Label {
        visible: activity.items.length === 0
        text: qsTr("No imports or exports yet")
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
                        text: modelData.undone !== null && modelData.undone !== undefined ? qsTr("Undone") : ""
                        color: palette.placeholderText
                        font.pixelSize: 11
                    }
                }
                Label {
                    text: activity.actionText(modelData) + " · " + (modelData.device || qsTr("unknown device"))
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
                    text: qsTr("Undo")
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
                    ? qsTr("This import is already undone")
                    : activity.undoPreview.entries > 0
                        ? (activity.undoPreview.entries === 1 ? qsTr("1 entry will move to the trash") : qsTr("%1 entries will move to the trash").arg(activity.undoPreview.entries))
                            + (activity.undoPreview.edited > 0 ? ", " + qsTr("%1 of them were edited after the import").arg(activity.undoPreview.edited) : "")
                            + qsTr(". They can be restored for 30 days.")
                        : qsTr("Nothing from this import is left to undo")
            }
            RowLayout {
                OverlayButton {
                    objectName: "undoCancel"
                    text: qsTr("Cancel")
                    enabled: !activity.busy
                    onClicked: activity.cancelUndo()
                }
                OverlayButton {
                    objectName: "undoConfirm"
                    text: qsTr("Move to trash")
                    enabled: !activity.busy && activity.undoPreview.entries > 0 && !activity.undoPreview.undone
                    onClicked: activity.confirmUndo()
                }
            }
        }
    }
}
