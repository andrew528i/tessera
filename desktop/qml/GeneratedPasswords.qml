import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Layouts

ColumnLayout {
    id: generated
    property int rowHeight: 48
    property bool busy: false
    property string fresh: ""
    property string place: ""
    property string placeLabel: ""
    property bool revealed: false
    property int currentIndex: 0
    property string deleteId: ""
    property double now: Date.now()
    property string style: "strong"
    property int length: 0
    property bool settingsOpen: false
    property var lengths: ({})
    readonly property var styles: [
        { "name": "strong", "label": "Strong" },
        { "name": "words", "label": "Words", "unit": "words" },
        { "name": "pin", "label": "PIN", "unit": "digits" },
        { "name": "letters", "label": "Letters", "unit": "characters" },
        { "name": "symbols", "label": "Symbols", "unit": "characters" }
    ].map(spec => Object.assign({}, spec, lengths[spec.name] || {}))
    readonly property var styleSpec: styles.find(spec => spec.name === style) || styles[0]
    readonly property bool sized: styleSpec.from !== undefined
    readonly property int styleLength: !sized ? 0 : length >= styleSpec.from && length <= styleSpec.to ? length : styleSpec.initial
    readonly property int keptCount: keptModel.count
    readonly property color dangerColor: theme.danger
    spacing: theme.spaceM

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

    function chooseStyle(name) {
        if (busy || name === styleSpec.name) {
            return
        }
        style = name
        length = sized ? styleSpec.initial : 0
        regenerateRequested()
    }

    function chooseLength(value) {
        if (busy || value === styleLength) {
            return
        }
        length = value
        regenerateRequested()
    }

    function ago(created) {
        const minutes = Math.max(0, Math.floor((now - created) / 60000))
        if (minutes < 1) {
            return qsTr("just now")
        }
        if (minutes < 60) {
            return qsTr("%1 min ago").arg(minutes).replace(/ /g, "\u00a0")
        }
        const hours = Math.floor(minutes / 60)
        if (hours < 24) {
            return qsTr("%1 h ago").arg(hours)
        }
        const days = Math.floor(hours / 24)
        return days === 1 ? qsTr("yesterday") : qsTr("%1 days ago").arg(days)
    }

    TesseraPalette { id: theme }

    RowLayout {
        Layout.fillWidth: true
        spacing: theme.spaceM

        OverlayButton {
            objectName: "generatedBack"
            iconName: "back"
            Layout.preferredWidth: 40
            onClicked: generated.closeRequested()
            hint: qsTr("Back")
        }
        Label {
            Layout.fillWidth: true
            text: generated.settingsOpen ? qsTr("Generator settings") : qsTr("New password")
            color: theme.windowText
            font.pixelSize: theme.fontLarge
            font.weight: Font.DemiBold
        }
        OverlayButton {
            objectName: "generatorSettingsButton"
            variant: generated.settingsOpen ? "primary" : "normal"
            iconName: "settings"
            Layout.preferredWidth: 40
            onClicked: generated.settingsOpen = !generated.settingsOpen
            hint: qsTr("Generator settings")
        }
    }

    Rectangle {
        objectName: "generatorSettings"
        visible: generated.settingsOpen
        Layout.fillWidth: true
        implicitHeight: settingsColumn.implicitHeight + 24
        radius: theme.radiusL
        color: theme.base
        border.width: 1
        border.color: theme.mid

        ColumnLayout {
            id: settingsColumn
            anchors.left: parent.left
            anchors.right: parent.right
            anchors.top: parent.top
            anchors.margins: theme.spaceXl
            spacing: theme.spaceL

            Flow {
                Layout.fillWidth: true
                spacing: theme.spaceS

                Repeater {
                    model: generated.styles

                    Rectangle {
                        id: styleChip
                        required property var modelData
                        readonly property bool chosen: generated.styleSpec.name === modelData.name
                        objectName: "generatorStyle:" + modelData.name
                        implicitWidth: styleLabel.implicitWidth + 22
                        implicitHeight: 28
                        radius: theme.radiusM
                        color: chosen ? theme.selection : "transparent"
                        border.width: 1
                        border.color: chosen ? theme.highlight : theme.mid

                        Label {
                            id: styleLabel
                            anchors.centerIn: parent
                            text: styleChip.modelData.label
                            color: styleChip.chosen ? theme.windowText : theme.placeholderText
                            font.pixelSize: theme.fontCaption
                        }
                        MouseArea {
                            anchors.fill: parent
                            enabled: !generated.busy
                            onClicked: generated.chooseStyle(styleChip.modelData.name)
                        }
                    }
                }
            }
            RowLayout {
                visible: generated.sized
                Layout.fillWidth: true
                spacing: theme.spaceM

                TesseraSlider {
                    id: lengthSlider
                    objectName: "generatorLength"
                    Layout.fillWidth: true
                    from: generated.sized ? generated.styleSpec.from : 0
                    to: generated.sized ? generated.styleSpec.to : 0
                    stepSize: 1
                    snapMode: Slider.SnapAlways
                    value: generated.styleLength
                    enabled: !generated.busy
                    onMoved: generated.chooseLength(Math.round(value))
                }
                Label {
                    objectName: "generatorLengthLabel"
                    text: generated.styleLength + " " + (generated.styleSpec.unit || "")
                    color: theme.placeholderText
                    font.pixelSize: theme.fontTiny
                }
            }
        }
    }

    Rectangle {
        objectName: "freshPassword"
        Layout.fillWidth: true
        implicitHeight: freshColumn.implicitHeight + 24
        radius: theme.radiusL
        color: theme.base
        border.width: 1
        border.color: generated.currentIndex === 0 ? theme.highlight : theme.mid

        ColumnLayout {
            id: freshColumn
            anchors.left: parent.left
            anchors.right: parent.right
            anchors.top: parent.top
            anchors.margins: theme.spaceXl
            spacing: theme.spaceL

            Label {
                objectName: "freshPasswordText"
                Layout.fillWidth: true
                text: generated.fresh || "…"
                color: theme.windowText
                font.family: "monospace"
                font.pixelSize: theme.fontTitle
                horizontalAlignment: Text.AlignHCenter
                elide: Text.ElideMiddle
            }
            Label {
                Layout.fillWidth: true
                text: generated.placeLabel ? qsTr("Kept for %1 once you use it").arg(generated.placeLabel) : qsTr("Kept here once you use it")
                color: theme.placeholderText
                font.pixelSize: theme.fontTiny
                horizontalAlignment: Text.AlignHCenter
                elide: Text.ElideRight
            }
            RowLayout {
                Layout.fillWidth: true
                spacing: theme.spaceS

                OverlayButton {
                    objectName: "regeneratePassword"
                    variant: "quiet"
                    text: qsTr("Generate")
                    enabled: !generated.busy
                    onClicked: generated.regenerateRequested()
                }
                Item { Layout.fillWidth: true }
                OverlayButton {
                    objectName: "copyFreshPassword"
                    text: qsTr("Copy")
                    enabled: !generated.busy && generated.fresh.length > 0
                    onClicked: {
                        generated.currentIndex = 0
                        generated.use("copy")
                    }
                }
                OverlayButton {
                    objectName: "typeFreshPassword"
                    variant: "primary"
                    text: qsTr("Type")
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
        text: qsTr("Kept, not saved yet")
        color: theme.placeholderText
        font.pixelSize: theme.fontCaption
        Layout.topMargin: theme.spaceS
    }

    ListView {
        id: keptList
        objectName: "keptList"
        visible: generated.keptCount > 0
        Layout.fillWidth: true
        Layout.leftMargin: -theme.spaceM
        Layout.rightMargin: -theme.spaceM
        Layout.preferredHeight: Math.min(260, contentHeight)
        model: ListModel { id: keptModel }
        currentIndex: generated.currentIndex - 1
        clip: true
        ScrollBar.vertical: TesseraScrollBar {}
        spacing: theme.spaceXxs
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
            height: Math.max(generated.rowHeight, Math.ceil(keptTexts.implicitHeight) + 2 * theme.spaceS)
            radius: theme.radiusM
            color: selected ? theme.selection : rowMouse.pressed ? theme.mid : rowMouse.containsMouse ? theme.midlight : "transparent"

            Rectangle {
                visible: keptRow.selected
                anchors.left: parent.left
                anchors.leftMargin: theme.spaceXxs
                anchors.verticalCenter: parent.verticalCenter
                width: 3
                height: 22
                radius: theme.radiusXs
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
                anchors.leftMargin: theme.spaceM
                anchors.rightMargin: theme.spaceM
                spacing: theme.spaceXl

                EntryIcon {
                    title: keptRow.place || qsTr("Generated")
                    size: 30
                }
                ColumnLayout {
                    id: keptTexts
                    Layout.fillWidth: true
                    spacing: theme.spaceXxs

                    Label {
                        Layout.fillWidth: true
                        text: keptRow.deleting ? qsTr("Enter or Delete forgets it, Esc keeps it") : (keptRow.place || qsTr("Unknown window")) + (keptRow.username ? "  ·  " + keptRow.username : "")
                        color: keptRow.deleting ? generated.dangerColor : theme.windowText
                        font.pixelSize: theme.fontBody
                        font.weight: Font.DemiBold
                        elide: Text.ElideRight
                    }
                    Label {
                        Layout.fillWidth: true
                        text: qsTr("%1  ·  %2").arg(generated.ago(keptRow.created)).arg(keptRow.selected && generated.revealed ? keptRow.password : "•".repeat(12) + (keptRow.selected ? qsTr("   Ctrl+H shows it") : ""))
                        color: theme.placeholderText
                        font.pixelSize: theme.fontCaption
                        font.family: keptRow.selected && generated.revealed ? "monospace" : Qt.application.font.family
                        elide: Text.ElideRight
                    }
                }
                OverlayButton {
                    objectName: "saveKept:" + keptRow.index
                    variant: "quiet"
                    text: qsTr("Save as login")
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
                    text: keptRow.deleting ? qsTr("Forget") : qsTr("Delete")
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
