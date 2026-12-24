import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Layouts

Item {
    id: page
    required property var main
    property bool active: false
    property bool embedded: false
    readonly property real contentHeight: column.implicitHeight
    property string mode: "code"
    property string linkError: ""
    property bool linkBusy: false
    readonly property var join: main.join
    readonly property string stage: join.failed ? "failed" : join.stage || "starting"
    readonly property bool arriving: stage === "confirm" || stage === "copying" || stage === "joined"
    readonly property string shownMode: arriving ? "progress" : mode
    signal backRequested()

    function goBack() {
        if (page.mode === "code") {
            page.backRequested()
        } else {
            page.mode = "code"
        }
    }
    function start() {
        main.join = ({})
        main.api.joinStart()
        main.api.lookForCamera()
    }
    function startOver() {
        main.join = ({})
        main.api.joinStop()
        main.api.joinStart()
    }
    function clear() {
        linkField.text = ""
        linkError = ""
        linkBusy = false
        mode = "code"
        connectionHelp.open = false
    }
    function openLink(text) {
        const link = text.trim()
        if (link.length === 0 || linkBusy) {
            return
        }
        linkError = ""
        linkBusy = true
        main.api.joinLink(link)
    }
    function scanned(text) {
        if (text.indexOf("tessera://join?") === 0) {
            cameraScanner.problem = qsTr("This is the code of another new device. Scan the code of a device that already has your vault.")
        } else if (text.indexOf("tessera://pair?") !== 0) {
            cameraScanner.problem = qsTr("This is not a Tessera code.")
        } else {
            mode = "link"
            linkField.text = text
            openLink(text)
        }
    }

    onActiveChanged: {
        if (active) {
            start()
        } else {
            clear()
            main.api.joinStop()
        }
    }

    TesseraPalette { id: theme }

    Connections {
        target: page.main
        function onJoinLinkAnswered(data) {
            page.linkBusy = false
            page.linkError = data && data.failed ? data.failed : ""
            if (page.linkError.length === 0) {
                page.main.api.requestStatus()
            }
        }
    }
    Timer {
        interval: 700
        repeat: true
        running: page.active && page.stage !== "failed" && page.stage !== "joined"
        onTriggered: page.main.api.joinStatus()
    }
    Timer {
        interval: 5000
        repeat: true
        running: page.active && page.mode === "code" && !page.arriving
        onTriggered: page.main.api.lookForCamera()
    }
    onStageChanged: if (active && stage === "joined") main.api.requestStatus()

    Flickable {
        id: scroll
        anchors.fill: parent
        contentWidth: width
        contentHeight: Math.max(height, column.implicitHeight)
        interactive: !page.embedded
        boundsBehavior: Flickable.StopAtBounds
        clip: true
        ScrollBar.vertical: TesseraScrollBar {}

        ColumnLayout {
            id: column
            width: page.embedded ? scroll.width : Math.min(480, scroll.width - 2 * theme.spaceXxl)
            x: (scroll.width - width) / 2
            y: page.embedded ? 0 : Math.max(0, (scroll.contentHeight - implicitHeight) / 2)
            spacing: theme.spaceL

            OverlayButton {
                objectName: "joinBack"
                visible: page.embedded && !page.arriving
                variant: "quiet"
                flush: true
                iconName: "back"
                text: qsTr("Back")
                Layout.alignment: Qt.AlignLeft
                onClicked: page.goBack()
            }

            Label {
                objectName: "joinTitle"
                Layout.fillWidth: true
                horizontalAlignment: page.embedded ? Text.AlignLeft : Text.AlignHCenter
                wrapMode: Text.WordWrap
                text: page.stage === "confirm" ? qsTr("Confirm on %1").arg(page.join.host)
                    : page.stage === "copying" ? qsTr("Copying your vault from %1…").arg(page.join.host)
                    : page.stage === "joined" ? qsTr("Your vault is on this computer")
                    : qsTr("Join your vault")
                color: theme.windowText
                font.pixelSize: page.embedded ? theme.fontTitle : theme.fontHeadline
                font.weight: Font.DemiBold
            }

            ColumnLayout {
                objectName: "joinCodeMode"
                visible: page.shownMode === "code"
                Layout.fillWidth: true
                spacing: theme.spaceL

                Label {
                    objectName: "joinInstruction"
                    visible: page.stage === "waiting" || page.stage === "starting"
                    Layout.fillWidth: true
                    horizontalAlignment: Text.AlignHCenter
                    wrapMode: Text.WordWrap
                    text: qsTr("On your phone or another device that already has your vault, open Devices, choose Add a device and scan this code.")
                    color: theme.windowText
                    font.pixelSize: theme.fontBody
                }
                Label {
                    objectName: "joinNote"
                    visible: text.length > 0
                    Layout.fillWidth: true
                    horizontalAlignment: Text.AlignHCenter
                    wrapMode: Text.WordWrap
                    text: page.join.note === "declined" ? qsTr("The other device did not add this computer. To try again, scan the new code.")
                        : page.join.note === "lost" ? qsTr("The connection was lost before your vault arrived. Scan the new code to try again.")
                        : page.join.note === "failed" ? page.join.detail || ""
                        : ""
                    color: theme.warningText
                    font.pixelSize: theme.fontSmall
                }
                Item {
                    visible: page.stage === "waiting" || page.stage === "starting"
                    Layout.alignment: Qt.AlignHCenter
                    Layout.preferredWidth: joinQr.limit + 2 * theme.spaceHuge
                    Layout.preferredHeight: Layout.preferredWidth
                    QrCode {
                        id: joinQr
                        anchors.centerIn: parent
                        visible: page.stage === "waiting"
                        codeObjectName: "joinQr"
                        name: qsTr("Code to scan with the device that has your vault")
                        rows: page.join.link && page.main.api ? page.main.api.qrMatrix(page.join.link) : ""
                        limit: page.embedded ? Math.min(240, page.width - 2 * theme.spaceHuge) : Math.max(200, Math.min(400, page.height - 262))
                    }
                    TesseraBusyIndicator {
                        visible: page.stage === "starting"
                        running: visible
                        anchors.centerIn: parent
                        width: 28
                        height: 28
                    }
                }
                Label {
                    objectName: "joinProblem"
                    visible: page.stage === "no-network" || page.stage === "expired" || page.stage === "failed"
                    Layout.fillWidth: true
                    Layout.topMargin: theme.spaceXxl
                    Layout.bottomMargin: theme.spaceS
                    horizontalAlignment: Text.AlignHCenter
                    wrapMode: Text.WordWrap
                    text: page.stage === "no-network" ? qsTr("This computer is not connected to a network. Connect it to the same network as the device that has your vault, and the code appears here.")
                        : page.stage === "expired" ? qsTr("The code was hidden because nobody scanned it for a while.")
                        : page.join.failed || ""
                    color: page.stage === "failed" ? theme.danger : theme.windowText
                    font.pixelSize: theme.fontBody
                }
                OverlayButton {
                    objectName: "joinRetry"
                    visible: page.stage === "expired" || page.stage === "failed"
                    variant: "primary"
                    Layout.alignment: Qt.AlignHCenter
                    text: page.stage === "expired" ? qsTr("Show a new code") : qsTr("Try again")
                    onClicked: page.stage === "expired" ? page.main.api.joinRenew() : page.start()
                }
                Label {
                    objectName: "joinSameNetwork"
                    visible: page.stage === "waiting"
                    Layout.fillWidth: true
                    horizontalAlignment: Text.AlignHCenter
                    wrapMode: Text.WordWrap
                    text: qsTr("Both devices need to be on the same network. The code renews itself.")
                    color: theme.placeholderText
                    font.pixelSize: theme.fontSmall
                }
                ConnectionHelp { id: connectionHelp; visible: page.stage === "waiting"; Layout.fillWidth: true }
            }

            CameraScanner {
                id: cameraScanner
                objectName: "joinCamera"
                main: page.main
                visible: page.shownMode === "camera"
                active: page.active && page.shownMode === "camera"
                Layout.fillWidth: true
                limit: page.embedded ? Math.min(260, page.width) : Math.max(180, Math.min(320, page.height - 260))
                instruction: qsTr("On the device that has your vault, open Devices → Add a device and show its code to this camera.")
                onScanned: text => page.scanned(text)
            }

            ColumnLayout {
                objectName: "joinLinkMode"
                visible: page.shownMode === "link"
                Layout.fillWidth: true
                spacing: theme.spaceL

                Label {
                    Layout.fillWidth: true
                    wrapMode: Text.WordWrap
                    text: qsTr("Open Devices → Add a device on the device that has your vault. Copy its link here, or copy the link of this computer there.")
                    color: theme.placeholderText
                    font.pixelSize: theme.fontBody
                }
                LabeledField {
                    id: linkField
                    objectName: "joinLink"
                    label: qsTr("Link from the other device")
                    onAccepted: page.openLink(text)
                    onEdited: page.linkError = ""
                }
                Label {
                    objectName: "joinLinkError"
                    visible: text.length > 0
                    Layout.fillWidth: true
                    wrapMode: Text.WordWrap
                    text: page.linkError
                    color: theme.danger
                    font.pixelSize: theme.fontSmall
                }
                RowLayout {
                    Layout.fillWidth: true
                    spacing: theme.spaceM
                    OverlayButton {
                        objectName: "joinLinkSubmit"
                        variant: "primary"
                        enabled: linkField.text.trim().length > 0 && !page.linkBusy
                        text: page.linkBusy ? qsTr("Joining…") : qsTr("Join the vault")
                        onClicked: page.openLink(linkField.text)
                    }
                    OverlayButton {
                        objectName: "joinCopyLink"
                        iconName: "copy"
                        visible: !!page.join.link
                        text: confirmed ? qsTr("Copied") : qsTr("Copy the link of this computer")
                        onClicked: {
                            page.main.api.copyValue(page.join.link, qsTr("Copied"), Date.now() / 1000 + 60, true)
                            confirm()
                        }
                    }
                }
                Label {
                    objectName: "joinLinkHint"
                    visible: linkField.text.trim().length === 0
                    Layout.fillWidth: true
                    wrapMode: Text.WordWrap
                    text: qsTr("Paste the link from the other device first")
                    color: theme.placeholderText
                    font.pixelSize: theme.fontSmall
                }
            }

            ColumnLayout {
                objectName: "joinProgress"
                visible: page.shownMode === "progress"
                Layout.fillWidth: true
                spacing: theme.spaceXxl

                Label {
                    objectName: "joinProgressText"
                    Layout.fillWidth: true
                    horizontalAlignment: Text.AlignHCenter
                    wrapMode: Text.WordWrap
                    text: page.stage === "confirm" ? qsTr("%1 scanned the code. Choose Add there, and your vault comes to this computer.").arg(page.join.host)
                        : page.stage === "copying" ? qsTr("Keep both devices on and Tessera open on them.")
                        : ""
                    color: theme.placeholderText
                    font.pixelSize: theme.fontBody
                }
                TesseraBusyIndicator {
                    running: page.shownMode === "progress"
                    Layout.alignment: Qt.AlignHCenter
                    Layout.preferredWidth: 32
                    Layout.preferredHeight: 32
                }
                OverlayButton {
                    objectName: "joinStartOver"
                    visible: page.stage === "confirm"
                    variant: "quiet"
                    Layout.alignment: Qt.AlignHCenter
                    text: qsTr("Not your device? Start over")
                    onClicked: page.startOver()
                }
            }

            RowLayout {
                visible: !page.arriving
                Layout.alignment: page.mode === "link" ? Qt.AlignLeft : Qt.AlignHCenter
                spacing: theme.spaceM

                OverlayButton {
                    objectName: "joinBottomBack"
                    visible: !page.embedded
                    iconName: "back"
                    text: qsTr("Back")
                    onClicked: page.goBack()
                }
                OverlayButton {
                    objectName: "joinUseCamera"
                    visible: page.mode === "code" && page.main.camera.present === true
                    variant: "quiet"
                    iconName: "camera"
                    text: qsTr("Scan with the camera")
                    onClicked: page.mode = "camera"
                }
                OverlayButton {
                    objectName: "joinUseLink"
                    visible: page.mode === "code"
                    variant: "quiet"
                    text: qsTr("Use a link")
                    onClicked: {
                        page.mode = "link"
                        Qt.callLater(() => linkField.field.forceActiveFocus())
                    }
                }
            }
        }
    }
}
