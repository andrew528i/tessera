import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Layouts

ColumnLayout {
    id: generated
    property bool busy: false
    property string fresh: ""
    property string place: ""
    property string placeLabel: ""
    property bool revealed: false
    property int currentIndex: 0
    property string deleteId: ""
    property double now: Date.now()
    readonly property int keptCount: keptModel.count
    readonly property color dangerColor: theme.danger
    spacing: 8

    signal closeRequested()
    signal regenerateRequested()
    signal useRequested(string id, string password, string place, string action)
    signal saveRequested(string id, string password, string place)
    signal forgetRequested(string id)

    function setKept(items) {
        keptModel.clear()
        for (const item of items) {
            keptModel.append(item)
        }
        deleteId = ""
        currentIndex = Math.min(currentIndex, keptModel.count)
        now = Date.now()
    }

    function selected() {
        if (currentIndex <= 0) {
            return { "id": "", "password": fresh, "place": place }
        }
        const item = keptModel.get(currentIndex - 1)
        return { "id": item.id, "password": item.password, "place": item.place }
    }

    function moveSelection(offset) {
        currentIndex = Math.max(0, Math.min(keptModel.count, currentIndex + offset))
        deleteId = ""
    }

    function use(action) {
        const item = selected()
        if (!busy && item.password) {
            useRequested(item.id, item.password, item.place, action)
        }
    }

    function save() {
        const item = selected()
        if (!busy && item.password) {
            saveRequested(item.id, item.password, item.place)
        }
    }

    function deleteCurrent() {
        const item = selected()
        if (busy || !item.id) {
            return
        }
        if (deleteId === item.id) {
            forgetRequested(item.id)
        } else {
            deleteId = item.id
        }
    }

    function ago(created) {
        const minutes = Math.max(0, Math.floor((now - created) / 60000))
        if (minutes < 1) {
            return "just now"
        }
        if (minutes < 60) {
            return minutes + " min ago"
        }
        const hours = Math.floor(minutes / 60)
        if (hours < 24) {
            return hours + " h ago"
        }
        const days = Math.floor(hours / 24)
        return days === 1 ? "yesterday" : days + " days ago"
    }

    TesseraPalette { id: theme }

    RowLayout {
        Layout.fillWidth: true
        spacing: 8

        Label {
            Layout.fillWidth: true
            text: "Strong password"
            color: theme.windowText
            font.pixelSize: 15
            font.weight: Font.DemiBold
        }
        OverlayButton {
            objectName: "generatedBack"
            text: "←"
            Layout.preferredWidth: 40
            onClicked: generated.closeRequested()
            ToolTip.visible: hovered
            ToolTip.text: "Back"
        }
    }

    Rectangle {
        objectName: "freshPassword"
        Layout.fillWidth: true
        implicitHeight: freshColumn.implicitHeight + 24
        radius: 10
        color: theme.base
        border.width: 1
        border.color: generated.currentIndex === 0 ? theme.highlight : theme.mid

        ColumnLayout {
            id: freshColumn
            anchors.left: parent.left
            anchors.right: parent.right
            anchors.top: parent.top
            anchors.margins: 12
            spacing: 10

            Label {
                objectName: "freshPasswordText"
                Layout.fillWidth: true
                text: generated.fresh || "…"
                color: theme.windowText
                font.family: "monospace"
                font.pixelSize: 17
                horizontalAlignment: Text.AlignHCenter
                elide: Text.ElideMiddle
            }
            Label {
                Layout.fillWidth: true
                text: generated.placeLabel ? "Kept for " + generated.placeLabel + " once you use it" : "Kept here once you use it"
                color: theme.placeholderText
                font.pixelSize: 10
                horizontalAlignment: Text.AlignHCenter
                elide: Text.ElideRight
            }
            RowLayout {
                Layout.fillWidth: true
                spacing: 6

                OverlayButton {
                    objectName: "regeneratePassword"
                    variant: "quiet"
                    text: "Another one"
                    enabled: !generated.busy
                    onClicked: generated.regenerateRequested()
                }
                Item { Layout.fillWidth: true }
                OverlayButton {
                    objectName: "copyFreshPassword"
                    text: "Copy"
                    enabled: !generated.busy && generated.fresh.length > 0
                    onClicked: {
                        generated.currentIndex = 0
                        generated.use("copy")
                    }
                }
                OverlayButton {
                    objectName: "typeFreshPassword"
                    variant: "primary"
                    text: "Type"
                    enabled: !generated.busy && generated.fresh.length > 0
                    onClicked: {
                        generated.currentIndex = 0
                        generated.use("type")
                    }
                }
            }
        }

        MouseArea {
            anchors.fill: parent
            z: -1
            onClicked: generated.currentIndex = 0
        }
    }

    Label {
        visible: generated.keptCount > 0
        text: "Kept, not saved yet"
        color: theme.placeholderText
        font.pixelSize: 11
        Layout.topMargin: 6
    }

    ListView {
        id: keptList
        objectName: "keptList"
        visible: generated.keptCount > 0
        Layout.fillWidth: true
        Layout.preferredHeight: Math.min(260, contentHeight)
        model: ListModel { id: keptModel }
        currentIndex: generated.currentIndex - 1
        clip: true
        spacing: 2
        interactive: contentHeight > height
        boundsBehavior: Flickable.StopAtBounds
        highlightFollowsCurrentItem: false
        onCurrentIndexChanged: if (currentIndex >= 0) positionViewAtIndex(currentIndex, ListView.Contain)

        delegate: Rectangle {
            id: keptRow
            required property int index
            required property string id
            required property string password
            required property string place
            required property string username
            required property double created
            readonly property bool selected: generated.currentIndex === index + 1
            readonly property bool deleting: generated.deleteId === id
            objectName: "kept:" + index
            width: keptList.width
            height: 48
            radius: 8
            color: selected ? theme.selection : rowMouse.containsMouse ? theme.midlight : "transparent"

            Rectangle {
                visible: keptRow.selected
                anchors.left: parent.left
                anchors.leftMargin: 3
                anchors.verticalCenter: parent.verticalCenter
                width: 3
                height: 22
                radius: 2
                color: theme.highlight
            }

            MouseArea {
                id: rowMouse
                anchors.fill: parent
                hoverEnabled: true
                onClicked: generated.currentIndex = keptRow.index + 1
                onDoubleClicked: {
                    generated.currentIndex = keptRow.index + 1
                    generated.use("type")
                }
            }

            RowLayout {
                anchors.fill: parent
                anchors.leftMargin: 12
                anchors.rightMargin: 6
                spacing: 12

                EntryIcon {
                    title: keptRow.place || "Generated"
                    size: 30
                }
                ColumnLayout {
                    Layout.fillWidth: true
                    spacing: 1

                    Label {
                        Layout.fillWidth: true
                        text: keptRow.deleting ? "Enter or Delete forgets it, Esc keeps it" : (keptRow.place || "Unknown window") + (keptRow.username ? "  ·  " + keptRow.username : "")
                        color: keptRow.deleting ? generated.dangerColor : theme.windowText
                        font.pixelSize: 13
                        font.weight: Font.DemiBold
                        elide: Text.ElideRight
                    }
                    Label {
                        Layout.fillWidth: true
                        text: generated.ago(keptRow.created) + "  ·  " + (keptRow.selected && generated.revealed ? keptRow.password : "•".repeat(12) + (keptRow.selected ? "   Ctrl+H shows it" : ""))
                        color: theme.placeholderText
                        font.pixelSize: 11
                        font.family: keptRow.selected && generated.revealed ? "monospace" : Qt.application.font.family
                        elide: Text.ElideRight
                    }
                }
                OverlayButton {
                    objectName: "saveKept:" + keptRow.index
                    variant: "quiet"
                    text: "Save as login"
                    visible: keptRow.selected || rowMouse.containsMouse
                    enabled: !generated.busy
                    onClicked: {
                        generated.currentIndex = keptRow.index + 1
                        generated.save()
                    }
                }
                OverlayButton {
                    objectName: "forgetKept:" + keptRow.index
                    variant: "danger"
                    text: keptRow.deleting ? "Forget" : "Delete"
                    visible: keptRow.selected || rowMouse.containsMouse
                    enabled: !generated.busy
                    onClicked: {
                        generated.currentIndex = keptRow.index + 1
                        generated.deleteCurrent()
                    }
                }
            }
        }
    }

    Timer {
        interval: 30000
        repeat: true
        running: generated.visible && generated.keptCount > 0
        onTriggered: generated.now = Date.now()
    }
}
